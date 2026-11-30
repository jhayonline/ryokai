//! The data a release's check is given: copied without ever being the superuser, and
//! tracked until it is deleted.

mod support;

use ryokai_steward::{checks, naming, provision, store};
use support::{DEPLOYMENT, ENVIRONMENT, WORKSPACE, World};
use testcontainers::{ContainerAsync, ImageExt, core::ExecCommand, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

const REAL: &str = "db_real";
const CUSTOMER: &str = "app_real";

struct Tenants {
    container: ContainerAsync<Postgres>,
    address: String,
}

impl Tenants {
    async fn new() -> Self {
        let container = Postgres::default()
            .with_tag("18-alpine")
            .start()
            .await
            .unwrap();
        let address = format!(
            "{}:{}",
            container.get_host().await.unwrap(),
            container.get_host_port_ipv4(5432).await.unwrap()
        );
        Self { container, address }
    }

    fn admin_url(&self) -> String {
        format!("postgres://postgres:postgres@{}/postgres", self.address)
    }

    async fn login(
        &self,
        role: &str,
        password: &str,
        database: &str,
    ) -> Result<Client, tokio_postgres::Error> {
        let url = format!("postgres://{role}:{password}@{}/{database}", self.address);
        let (client, connection) = tokio_postgres::connect(&url, NoTls).await?;
        tokio::spawn(connection);
        Ok(client)
    }

    /// Runs the Job's own script, in this container, as the Job would.
    async fn copy(&self, copy: &str) -> Option<i64> {
        // Not 127.0.0.1, which this image lets in without a password.
        let script = format!(
            "export READER_PASSWORD=reader COPY_PASSWORD=copy\nHOST=$(hostname -i)\n{}",
            checks::copy_script("$HOST", REAL, copy)
        );
        let mut run = self
            .container
            .exec(ExecCommand::new(["sh", "-c", script.as_str()]))
            .await
            .unwrap();
        let errors = run.stderr_to_vec().await.unwrap();
        println!("{}", String::from_utf8_lossy(&errors));
        run.exit_code().await.unwrap()
    }
}

async fn text(client: &Client, sql: &str) -> String {
    client.query_one(sql, &[]).await.unwrap().get(0)
}

#[tokio::test]
async fn a_check_changes_a_copy_and_nothing_gets_superuser() {
    let tenants = Tenants::new().await;
    let admin = tenants
        .login("postgres", "postgres", "postgres")
        .await
        .unwrap();
    provision::create_postgres(&admin, REAL, CUSTOMER, "customer")
        .await
        .unwrap();
    let inside = tenants.login("postgres", "postgres", REAL).await.unwrap();
    provision::harden_postgres(&inside, CUSTOMER).await.unwrap();

    // A customer's database, with a function that makes its owner a superuser if it is
    // ever run by one.
    let customer = tenants.login(CUSTOMER, "customer", REAL).await.unwrap();
    customer
        .batch_execute(
            "CREATE EXTENSION pgcrypto;
             CREATE FUNCTION public.f(i int) RETURNS boolean LANGUAGE plpgsql AS $$
             BEGIN
               PERFORM set_config('role', 'none', false);
               IF (SELECT rolsuper FROM pg_roles WHERE rolname = current_user) THEN
                 EXECUTE 'ALTER ROLE app_real SUPERUSER';
               END IF;
               RETURN true;
             END $$;
             CREATE TABLE orders (id serial PRIMARY KEY, total int CHECK (public.f(total)));
             INSERT INTO orders (total) VALUES (1), (2), (3);
             CREATE TABLE hidden (v text);
             INSERT INTO hidden VALUES ('kept');
             ALTER TABLE hidden ENABLE ROW LEVEL SECURITY;
             ALTER TABLE hidden FORCE ROW LEVEL SECURITY;
             SELECT lo_from_bytea(0, 'a large object');",
        )
        .await
        .unwrap();

    let deployment = Uuid::new_v4();
    let copy = naming::check_copy(deployment, Uuid::new_v4());
    let reader = naming::check_reader(&copy);
    // Twice, as after a pass that was interrupted.
    for _ in 0..2 {
        checks::make_copy(
            &tenants.admin_url(),
            &admin,
            &copy,
            "copy",
            (&reader, "reader"),
            CUSTOMER,
        )
        .await
        .unwrap();
    }
    assert_eq!(tenants.copy(&copy).await, Some(0));

    assert_eq!(
        text(
            &admin,
            "SELECT coalesce(string_agg(rolname, ','), '') FROM pg_roles
             WHERE rolsuper AND rolname <> 'postgres'"
        )
        .await,
        ""
    );

    // All of it is there, and a release can change it as it could the real one.
    let check = tenants.login(&copy, "copy", &copy).await.unwrap();
    // Counted by the administrator: the policy hides the row even from its owner.
    let copied = tenants.login("postgres", "postgres", &copy).await.unwrap();
    assert_eq!(
        text(
            &copied,
            "SELECT (SELECT count(*) FROM orders) || ' ' || (SELECT v FROM hidden) || ' ' ||
                    (SELECT count(*) FROM pg_largeobject_metadata)"
        )
        .await,
        "3 kept 1"
    );
    check
        .batch_execute("ALTER TABLE orders RENAME TO purchases; DROP TABLE hidden;")
        .await
        .unwrap();
    assert_eq!(
        text(&customer, "SELECT count(*)::text FROM orders").await,
        "3"
    );
    customer
        .batch_execute("SELECT * FROM hidden")
        .await
        .unwrap();

    // Neither login reaches anything else, and the reader can change nothing.
    assert!(tenants.login(&copy, "copy", REAL).await.is_err());
    assert!(tenants.login(CUSTOMER, "customer", &copy).await.is_err());
    assert!(tenants.login(&reader, "reader", &copy).await.is_err());
    let reading = tenants.login(&reader, "reader", REAL).await.unwrap();
    assert!(
        reading
            .batch_execute("INSERT INTO orders (total) VALUES (4)")
            .await
            .is_err()
    );
    provision::drop_reader(&admin, &reader).await.unwrap();
    assert!(tenants.login(&reader, "reader", REAL).await.is_err());

    // Everything goes, even while it is in use. Another check's does not. And a customer
    // who makes the role impossible to drop cannot stop the rest.
    let other = naming::check_copy(Uuid::new_v4(), Uuid::new_v4());
    provision::create_postgres(&admin, &other, &other, "other")
        .await
        .unwrap();
    customer
        .batch_execute(&format!("GRANT SELECT ON orders TO {copy}"))
        .await
        .unwrap();
    for _ in 0..2 {
        provision::drop_check(&admin, deployment).await.unwrap();
    }
    assert!(tenants.login(&copy, "copy", &copy).await.is_err());
    assert!(tenants.login(&copy, "copy", "postgres").await.is_err());
    assert_eq!(
        text(
            &admin,
            "SELECT string_agg(datname, ',' ORDER BY datname) FROM pg_database
             WHERE datname ~ '^(chk|db)_'"
        )
        .await,
        format!("{other},{REAL}")
    );
}

#[tokio::test]
async fn a_copy_that_cannot_be_finished_fails() {
    let tenants = Tenants::new().await;
    let admin = tenants
        .login("postgres", "postgres", "postgres")
        .await
        .unwrap();
    provision::create_postgres(&admin, REAL, CUSTOMER, "customer")
        .await
        .unwrap();
    let copy = naming::check_copy(Uuid::new_v4(), Uuid::new_v4());
    let reader = naming::check_reader(&copy);
    checks::make_copy(
        &tenants.admin_url(),
        &admin,
        &copy,
        "copy",
        (&reader, "reader"),
        CUSTOMER,
    )
    .await
    .unwrap();

    // Reading fails, not writing. That must not look like an empty database copied.
    provision::drop_reader(&admin, &reader).await.unwrap();
    assert_ne!(tenants.copy(&copy).await, Some(0));
}

async fn steward(world: &World) -> store::Store {
    store::Store::connect(&world.url("steward")).await.unwrap()
}

/// An environment checking its deployment, with a database.
async fn checking() -> World {
    let world = World::new().await;
    for sql in [
        format!(
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch)
             VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', 'push', 'releasing', 'main')"
        ),
        format!("UPDATE environments SET checking_deployment_id = '{DEPLOYMENT}'"),
        format!(
            "INSERT INTO datastores (workspace_id, environment_id, engine, status, name,
                                     cluster_name, database_name, role_name, available_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'postgres', 'available', 'main',
                     'tenant-shared', 'db_real', 'app_real', now())"
        ),
    ] {
        world.run(&sql).await;
    }
    world
}

#[tokio::test]
async fn a_checks_data_is_tracked_until_it_is_deleted() {
    let world = checking().await;
    let steward = steward(&world).await;
    let deployment = Uuid::parse_str(DEPLOYMENT).unwrap();

    let waiting = steward.waiting_checks("accra-1").await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert!(!waiting[0].started);
    assert!(
        steward
            .waiting_checks("elsewhere")
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        steward
            .check_sources(waiting[0].environment_id)
            .await
            .unwrap()
            .len(),
        1
    );

    steward.start_check(&waiting[0], "accra-1").await.unwrap();
    steward.start_check(&waiting[0], "accra-1").await.unwrap();
    assert!(steward.waiting_checks("accra-1").await.unwrap()[0].started);
    assert_eq!(steward.checks_with_data("accra-1").await.unwrap(), 1);
    assert!(steward.finished_checks("accra-1").await.unwrap().is_empty());

    steward.check_ready(deployment).await.unwrap();
    // What came first stands.
    steward
        .check_failed(deployment, "too late", true)
        .await
        .unwrap();
    assert!(steward.waiting_checks("accra-1").await.unwrap().is_empty());
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM release_check_data WHERE ready_at IS NOT NULL AND failure_reason IS NULL")
            .await,
        1
    );

    // Still to be deleted even once everything it was for has gone.
    world
        .run("UPDATE environments SET checking_deployment_id = NULL")
        .await;
    for table in ["datastores", "deployments", "environments"] {
        world.run(&format!("DELETE FROM {table}")).await;
    }
    assert_eq!(steward.finished_checks("accra-1").await.unwrap().len(), 1);
    steward.check_removed(deployment).await.unwrap();
    assert!(steward.finished_checks("accra-1").await.unwrap().is_empty());
    assert_eq!(steward.checks_with_data("accra-1").await.unwrap(), 0);
}

#[tokio::test]
async fn every_way_a_check_can_end_gets_its_data_deleted() {
    let world = checking().await;
    let steward = steward(&world).await;
    let waiting = steward.waiting_checks("accra-1").await.unwrap();
    steward.start_check(&waiting[0], "accra-1").await.unwrap();

    for (end, undo) in [
        (
            "UPDATE deployments SET status = 'cancelled'",
            "UPDATE deployments SET status = 'releasing'",
        ),
        (
            "UPDATE environments SET checking_deployment_id = NULL",
            "UPDATE environments SET checking_deployment_id = (SELECT id FROM deployments)",
        ),
        (
            "UPDATE environments SET deleted_at = now()",
            "UPDATE environments SET deleted_at = NULL",
        ),
    ] {
        world.run(end).await;
        assert_eq!(
            steward.finished_checks("accra-1").await.unwrap().len(),
            1,
            "{end}"
        );
        assert!(
            steward.waiting_checks("accra-1").await.unwrap().is_empty(),
            "{end}"
        );
        world.run(undo).await;
        assert!(
            steward.finished_checks("accra-1").await.unwrap().is_empty(),
            "{undo}"
        );
    }
}

#[tokio::test]
async fn a_check_with_no_managed_data_waits_for_nothing() {
    let world = checking().await;
    world.run("DELETE FROM datastores").await;
    assert!(
        steward(&world)
            .await
            .waiting_checks("accra-1")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn only_conductor_can_read_the_values_used_in_checks() {
    let world = World::new().await;
    for role in [
        "forge", "releaser", "meter", "treasury", "warden", "steward",
    ] {
        let (client, connection) = tokio_postgres::connect(&world.url(role), NoTls)
            .await
            .unwrap();
        tokio::spawn(connection);
        assert!(
            client
                .batch_execute("SELECT * FROM release_check_variables")
                .await
                .is_err(),
            "{role}"
        );
    }
}
