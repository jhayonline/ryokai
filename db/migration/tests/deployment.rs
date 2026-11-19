mod support;

use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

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
async fn deployment_history_builds_runtime_and_usage_schema() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    apply_through(&database, 20).await;

    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM information_schema.tables WHERE table_schema = 'public' AND table_name = ANY (ARRAY['artifacts', 'runtime_profiles', 'process_specs', 'secret_bundles', 'revisions', 'replicas', 'github_installations', 'deployments', 'deployment_log_lines', 'git_events', 'usage_ticks'])",
        )
        .await,
        11
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_type WHERE typname = ANY (ARRAY['process_type', 'process_size', 'replica_phase', 'deployment_status', 'deployment_trigger', 'builder', 'framework', 'log_stream', 'billable_resource', 'usage_subject'])",
        )
        .await,
        10
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_class WHERE relrowsecurity AND relname = ANY (ARRAY['artifacts', 'runtime_profiles', 'process_specs', 'secret_bundles', 'revisions', 'replicas', 'github_installations', 'deployments', 'deployment_log_lines', 'usage_ticks'])",
        )
        .await,
        10
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_roles WHERE rolname = ANY (ARRAY['ryokai_conductor', 'ryokai_forge', 'ryokai_releaser', 'ryokai_relay', 'ryokai_meter']) AND rolcanlogin AND rolbypassrls AND NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolinherit",
        )
        .await,
        5
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM information_schema.role_table_grants WHERE table_schema = 'public' AND (grantee, table_name, privilege_type) IN (('ryokai_conductor', 'replicas', 'SELECT'), ('ryokai_conductor', 'replicas', 'INSERT'), ('ryokai_conductor', 'replicas', 'UPDATE'), ('ryokai_forge', 'deployments', 'SELECT'), ('ryokai_forge', 'deployments', 'UPDATE'), ('ryokai_releaser', 'revisions', 'INSERT'), ('ryokai_relay', 'deployment_log_lines', 'SELECT'), ('ryokai_meter', 'usage_ticks', 'SELECT'), ('ryokai_meter', 'usage_ticks', 'INSERT'))",
        )
        .await,
        9
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_constraint WHERE conname = ANY (ARRAY['artifacts_project_fk', 'process_specs_profile_fk', 'revisions_environment_fk', 'deployments_environment_fk', 'deployment_log_lines_sequence_key', 'usage_ticks_subject_minute_key', 'deployments_build_window_ordered', 'deployments_build_window_forward'])",
        )
        .await,
        8
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        20
    );
}
