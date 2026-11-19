use ryokai_migration::Migrator;
use sea_orm_migration::{
    MigratorTrait,
    sea_orm::{Database, DatabaseConnection},
};
use testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

pub struct TestDatabase {
    container: ContainerAsync<Postgres>,
}

pub async fn postgres() -> TestDatabase {
    let container = Postgres::default()
        .with_tag("18-alpine")
        .start()
        .await
        .expect("PostgreSQL 18 test container should start");
    TestDatabase { container }
}

pub async fn connect_owner(database: &TestDatabase) -> DatabaseConnection {
    let host = database
        .container
        .get_host()
        .await
        .expect("container host should resolve");
    let port = database
        .container
        .get_host_port_ipv4(5432)
        .await
        .expect("PostgreSQL port should be mapped");
    Database::connect(format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .expect("owner connection should succeed")
}

pub async fn apply_through(database: &DatabaseConnection, count: u32) {
    Migrator::up(database, Some(count))
        .await
        .expect("migrations should apply");
}
