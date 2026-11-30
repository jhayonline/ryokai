mod support;

use ryokai_migration::Migrator;
use sea_orm_migration::{
    MigratorTrait,
    sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement},
};

use support::{apply_through, connect_owner, postgres};

async fn count(database: &DatabaseConnection, query: &str) -> i64 {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            query.to_owned(),
        ))
        .await
        .expect("catalog query should run")
        .expect("catalog count should return a row")
        .try_get("", "count")
        .expect("catalog count should be an integer")
}

#[tokio::test]
async fn final_seven_migrations_complete_platform_schema() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    apply_through(&database, 39).await;

    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.tables WHERE table_schema = 'public' AND table_name = ANY (ARRAY['datastores', 'datastore_backups', 'datastore_restores', 'hostnames'])").await,
        4
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_type WHERE typname = ANY (ARRAY['datastore_engine', 'datastore_status', 'backup_kind', 'verification_status', 'certificate_status'])").await,
        5
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_enum e JOIN pg_type t ON t.oid = e.enumtypid WHERE t.typname = 'billable_resource' AND e.enumlabel = 'managed_cache'").await,
        1
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_indexes WHERE schemaname = 'public' AND indexname = ANY (ARRAY['datastore_backups_once_per_datastore', 'hostnames_one_live_claim', 'hostnames_one_primary_per_environment', 'environments_one_preview_per_pull_request'])").await,
        4
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_policies WHERE schemaname = 'public' AND (tablename, policyname) IN (('datastores', 'datastores_in_scope'), ('datastore_backups', 'datastore_backups_in_scope'), ('datastore_restores', 'datastore_restores_in_scope'), ('hostnames', 'hostnames_in_scope'))").await,
        4
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_roles WHERE rolname = 'ryokai_steward' AND rolcanlogin AND rolbypassrls AND NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolinherit").await,
        1
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.table_privileges WHERE table_schema = 'public' AND (grantee, table_name, privilege_type) IN (('ryokai_steward', 'datastore_backups', 'DELETE'), ('ryokai_conductor', 'hostnames', 'SELECT'), ('ryokai_forge', 'environments', 'INSERT'))").await,
        3
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.column_privileges WHERE table_schema = 'public' AND (grantee, table_name, column_name, privilege_type) IN (('ryokai_steward', 'datastores', 'cluster_name', 'UPDATE'), ('ryokai_conductor', 'hostnames', 'last_checked_at', 'UPDATE'), ('ryokai_forge', 'git_events', 'pull_request_number', 'SELECT'))").await,
        3
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        39
    );
}

#[test]
fn migration_registry_is_exactly_0001_through_0043() {
    let migrations = Migrator::migrations();
    let actual: Vec<&str> = migrations
        .iter()
        .map(|migration| migration.name())
        .collect();
    let expected = [
        "m0001_foundations",
        "m0002_tenancy",
        "m0003_wallets",
        "m0004_projects",
        "m0005_audit_log",
        "m0006_credentials",
        "m0007_row_level_security",
        "m0008_workspace_creation_in_scope",
        "m0009_deployment",
        "m0010_conductor_role",
        "m0011_deployments",
        "m0012_forge_role",
        "m0013_git_events",
        "m0014_release",
        "m0015_releaser",
        "m0016_environment_hostname",
        "m0017_relay_role",
        "m0018_usage",
        "m0019_meter_role",
        "m0020_build_timing",
        "m0021_wallet",
        "m0022_treasury_role",
        "m0023_payment_events",
        "m0024_notifications",
        "m0025_postman_role",
        "m0026_bank_channel",
        "m0027_sleep",
        "m0028_warden_role",
        "m0029_sleep_blocker",
        "m0030_reserved_capacity",
        "m0031_one_charge_per_replica_minute",
        "m0032_wake_latency_published",
        "m0033_datastores",
        "m0034_steward_role",
        "m0035_backup_is_recorded_once",
        "m0036_managed_cache",
        "m0037_hostnames",
        "m0038_conductor_hostnames",
        "m0039_preview_environments",
        "m0040_deployments_by_workspace",
        "m0041_site_previews",
        "m0042_secret_bundles_append_only",
        "m0043_hostnames_web_writes",
        "m0044_settle_each_tick",
        "m0045_build_takeovers",
        "m0046_restart_requested",
        "m0047_releaser_returns",
        "m0048_release_checks",
        "m0049_release_check_page",
        "m0050_isolated_release_checks",
        "m0051_test_previous_version",
        "m0052_deployment_failure_kind",
        "m0053_price_alerts",
        "m0054_avatars",
    ];

    assert_eq!(actual, expected);
}
