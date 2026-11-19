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
async fn first_eight_migrations_build_the_tenant_boundary() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    apply_through(&database, 8).await;

    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM information_schema.tables WHERE table_schema = 'public' AND table_name = ANY (ARRAY['workspaces', 'users', 'members', 'wallets', 'projects', 'git_sources', 'environments', 'audit_log_entries', 'user_credentials', 'sessions', 'refresh_tokens', 'email_verification_tokens', 'password_reset_tokens'])",
        )
        .await,
        13
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_type WHERE typname = ANY (ARRAY['workspace_status', 'member_role', 'session_revocation_reason'])",
        )
        .await,
        3
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_proc WHERE proname = ANY (ARRAY['set_updated_at', 'current_workspace_id', 'current_user_id'])",
        )
        .await,
        3
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_trigger WHERE NOT tgisinternal AND tgname = ANY (ARRAY['workspaces_set_updated_at', 'users_set_updated_at', 'members_set_updated_at', 'wallets_set_updated_at', 'projects_set_updated_at', 'git_sources_set_updated_at', 'environments_set_updated_at', 'user_credentials_set_updated_at'])",
        )
        .await,
        8
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_class WHERE relrowsecurity AND relname = ANY (ARRAY['workspaces', 'members', 'wallets', 'projects', 'git_sources', 'environments', 'audit_log_entries'])",
        )
        .await,
        7
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_policies WHERE schemaname = 'public' AND policyname = ANY (ARRAY['workspaces_in_scope', 'workspaces_own_membership', 'members_in_scope', 'members_own', 'wallets_in_scope', 'projects_in_scope', 'git_sources_in_scope', 'environments_in_scope', 'audit_log_entries_in_scope'])",
        )
        .await,
        9
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM pg_policies WHERE schemaname = 'public' AND policyname = 'workspaces_create_when_unscoped'",
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        8
    );
}
