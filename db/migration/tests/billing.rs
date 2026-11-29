mod support;

use sea_orm_migration::sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement,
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

async fn execute(database: &DatabaseConnection, query: &str) -> Result<(), DbErr> {
    database
        .execute_raw(Statement::from_string(
            DbBackend::Postgres,
            query.to_owned(),
        ))
        .await
        .map(|_| ())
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

    execute(
        &database,
        "INSERT INTO workspaces (id, name, slug) VALUES ('10000000-0000-0000-0000-000000000001', 'Billing guard', 'billing-guard')",
    )
    .await
    .expect("workspace fixture should insert");
    execute(
        &database,
        "INSERT INTO wallets (id, workspace_id) VALUES ('20000000-0000-0000-0000-000000000001', '10000000-0000-0000-0000-000000000001')",
    )
    .await
    .expect("wallet fixture should insert");
    execute(
        &database,
        "INSERT INTO ledger_entries (id, workspace_id, wallet_id, kind, amount_pesewas, balance_after_pesewas, period_start, period_end) VALUES ('30000000-0000-0000-0000-000000000001', '10000000-0000-0000-0000-000000000001', '20000000-0000-0000-0000-000000000001', 'usage_debit', -1, -1, '2026-11-19 10:00:00+00', '2026-11-19 10:01:00+00')",
    )
    .await
    .expect("first settlement should insert");
    let duplicate_settlement = execute(
        &database,
        "INSERT INTO ledger_entries (id, workspace_id, wallet_id, kind, amount_pesewas, balance_after_pesewas, period_start, period_end) VALUES ('30000000-0000-0000-0000-000000000002', '10000000-0000-0000-0000-000000000001', '20000000-0000-0000-0000-000000000001', 'usage_debit', -1, -2, '2026-11-19 10:00:00+00', '2026-11-19 10:01:00+00')",
    )
    .await
    .expect_err("the same wallet window must not settle twice")
    .to_string();
    assert!(
        duplicate_settlement.contains("ledger_entries_usage_window_key"),
        "{duplicate_settlement}"
    );

    execute(
        &database,
        "INSERT INTO usage_ticks (id, workspace_id, subject_kind, subject_id, resource, minute_start, quantity, unit, rate_micropesewas, amount_micropesewas) VALUES ('40000000-0000-0000-0000-000000000001', '10000000-0000-0000-0000-000000000001', 'replica', '50000000-0000-0000-0000-000000000001', 'process_compute', '2026-11-19 10:00:00+00', 1, 'minute', 1, 1)",
    )
    .await
    .expect("first replica minute should insert");
    let duplicate_replica_minute = execute(
        &database,
        "INSERT INTO usage_ticks (id, workspace_id, subject_kind, subject_id, resource, minute_start, quantity, unit, rate_micropesewas, amount_micropesewas) VALUES ('40000000-0000-0000-0000-000000000002', '10000000-0000-0000-0000-000000000001', 'replica', '50000000-0000-0000-0000-000000000001', 'reserved_capacity', '2026-11-19 10:00:00+00', 1, 'minute', 1, 1)",
    )
    .await
    .expect_err("one replica minute must not be charged under two resources")
    .to_string();
    assert!(
        duplicate_replica_minute.contains("usage_ticks_one_charge_per_replica_minute"),
        "{duplicate_replica_minute}"
    );
}

#[tokio::test]
async fn ticks_already_behind_the_cursor_are_not_charged_again() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    apply_through(&database, 43).await;

    for statement in [
        "INSERT INTO workspaces (id, name, slug) VALUES ('10000000-0000-0000-0000-000000000001', 'Settled', 'settled'), ('10000000-0000-0000-0000-000000000002', 'New', 'new')",
        "INSERT INTO wallets (workspace_id, usage_settled_through) VALUES ('10000000-0000-0000-0000-000000000001', '2026-11-19 10:01:00+00'), ('10000000-0000-0000-0000-000000000002', NULL)",
        "INSERT INTO usage_ticks (workspace_id, subject_kind, subject_id, resource, minute_start, quantity, unit, rate_micropesewas, amount_micropesewas)
         SELECT w.id, 'replica', w.id, 'process_compute', m, 1, 'minute', 1, 1
         FROM workspaces w, generate_series('2026-11-19 10:00:00+00'::timestamptz, '2026-11-19 10:02:00+00', interval '1 minute') AS m",
    ] {
        execute(&database, statement)
            .await
            .expect("fixture should insert");
    }

    apply_through(&database, 1).await;

    // Through the cursor, and only there; a wallet never settled has all of it to come.
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM usage_ticks WHERE settled_at IS NOT NULL AND workspace_id = '10000000-0000-0000-0000-000000000001' AND minute_start <= '2026-11-19 10:01:00+00'").await,
        2
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM usage_ticks WHERE settled_at IS NULL"
        )
        .await,
        4
    );

    // The treasury may mark a tick settled, and change nothing else about it.
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.column_privileges WHERE table_schema = 'public' AND table_name = 'usage_ticks' AND privilege_type = 'UPDATE' AND grantee = 'ryokai_treasury' AND column_name = 'settled_at'").await,
        1
    );
    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.column_privileges WHERE table_schema = 'public' AND table_name = 'usage_ticks' AND privilege_type = 'UPDATE' AND grantee IN ('ryokai_treasury', 'ryokai_app', 'ryokai_meter')").await,
        1
    );
}

#[tokio::test]
async fn the_release_step_may_record_a_return_and_not_a_build() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    apply_through(&database, 47).await;

    let may = |columns: &str| {
        format!(
            "SELECT count(*)::bigint AS count FROM unnest(ARRAY[{columns}]) AS c
             WHERE has_column_privilege('ryokai_releaser', 'deployments', c, 'INSERT')"
        )
    };
    assert_eq!(
        count(
            &database,
            &may("'workspace_id', 'environment_id', 'trigger', 'status', 'source_branch', 'source_message', 'framework', 'artifact_id', 'runtime_profile_id', 'revision_id', 'started_at'")
        )
        .await,
        11
    );
    assert_eq!(
        count(
            &database,
            &may("'id', 'source_commit', 'builder', 'job_name', 'queued_at', 'build_started_at', 'build_finished_at', 'takeovers', 'finished_at', 'failure_reason'")
        )
        .await,
        0
    );
}
