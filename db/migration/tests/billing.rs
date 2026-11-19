mod support;

use sea_orm_migration::sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

use support::{apply_through, connect_owner, postgres};

async fn count(database: &DatabaseConnection, query: &str) -> i64 {
    database
        .query_one(Statement::from_string(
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
async fn billing_and_sleep_history_preserves_money_and_usage_guards() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    apply_through(&database, 32).await;

    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.tables WHERE table_schema = 'public' AND table_name = ANY (ARRAY['top_ups', 'ledger_entries', 'budget_rules', 'payment_events', 'notifications', 'sleep_windows', 'wake_latency_stats'])").await,
        7
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_type WHERE typname = ANY (ARRAY['ledger_kind', 'topup_status', 'payment_channel', 'budget_action', 'notification_channel', 'wake_trigger', 'sleep_blocker'])").await,
        7
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_enum e JOIN pg_type t ON t.oid = e.enumtypid WHERE t.typname = 'payment_channel' AND e.enumlabel = 'bank_transfer'").await,
        1
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_indexes WHERE schemaname = 'public' AND indexname = ANY (ARRAY['ledger_entries_usage_window_key', 'ledger_entries_topup_key', 'sleep_windows_one_open_per_environment', 'usage_ticks_one_charge_per_replica_minute'])").await,
        4
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM pg_roles WHERE rolname = ANY (ARRAY['ryokai_treasury', 'ryokai_postman', 'ryokai_warden']) AND rolcanlogin AND rolbypassrls AND NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolinherit").await,
        3
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.column_privileges WHERE table_schema = 'public' AND (grantee, table_name, column_name, privilege_type) IN (('ryokai_app', 'wallets', 'low_balance_threshold_pesewas', 'UPDATE'), ('ryokai_treasury', 'wallets', 'balance_pesewas', 'UPDATE'), ('ryokai_postman', 'notifications', 'sent_at', 'UPDATE'), ('ryokai_warden', 'environments', 'sleep_blocker', 'UPDATE'), ('ryokai_warden', 'process_specs', 'reserved', 'SELECT'), ('ryokai_meter', 'process_specs', 'reserved', 'SELECT'))").await,
        6
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        32
    );
}
