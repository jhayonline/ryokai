//! A migrated database with one workspace, and a login for each worker's role.

// Each test file uses only part of this.
#![allow(dead_code)]

use chrono::{DateTime, Duration, DurationRound as _, Utc};
use sea_orm_migration::{
    MigratorTrait,
    sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement},
};
use testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;
use uuid::Uuid;

pub const WORKSPACE: &str = "00000000-0000-0000-0000-00000000000a";
pub const WALLET: &str = "00000000-0000-0000-0000-00000000000b";
pub const PROJECT: &str = "00000000-0000-0000-0000-000000000100";
pub const ENVIRONMENT: &str = "00000000-0000-0000-0000-000000000200";
pub const DEPLOYMENT: &str = "00000000-0000-0000-0000-000000000400";

/// One pesewa.
pub const PESEWA: i64 = 1_000_000;

pub struct World {
    _container: ContainerAsync<Postgres>,
    pub owner: DatabaseConnection,
    address: String,
}

impl World {
    pub async fn new() -> Self {
        let container = Postgres::default()
            .with_tag("18-alpine")
            .start()
            .await
            .unwrap();
        let host = container.get_host().await.unwrap();
        let port = container.get_host_port_ipv4(5432).await.unwrap();
        let address = format!("{host}:{port}");
        let admin = Database::connect(format!("postgres://postgres:postgres@{address}/postgres"))
            .await
            .unwrap();
        admin
            .execute_raw(Statement::from_string(
                DbBackend::Postgres,
                "CREATE DATABASE ryokai".to_owned(),
            ))
            .await
            .unwrap();
        let owner = Database::connect(format!("postgres://postgres:postgres@{address}/ryokai"))
            .await
            .unwrap();
        ryokai_migration::Migrator::up(&owner, None).await.unwrap();

        let world = Self {
            _container: container,
            owner,
            address,
        };
        for role in [
            "conductor",
            "forge",
            "meter",
            "releaser",
            "steward",
            "treasury",
            "warden",
        ] {
            world
                .run(&format!("ALTER ROLE ryokai_{role} PASSWORD 'test'"))
                .await;
        }
        for statement in [
            format!("INSERT INTO workspaces (id, name, slug) VALUES ('{WORKSPACE}', 'Mine', 'mine')"),
            format!("INSERT INTO wallets (id, workspace_id) VALUES ('{WALLET}', '{WORKSPACE}')"),
            format!("INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{PROJECT}', '{WORKSPACE}', 'web', 'web')"),
            format!(
                "INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{ENVIRONMENT}', '{PROJECT}', '{WORKSPACE}', 'production', 'production', 'main', '', 'accra-1')"
            ),
        ] {
            world.run(&statement).await;
        }
        world
    }

    pub fn url(&self, role: &str) -> String {
        format!("postgres://ryokai_{role}:test@{}/ryokai", self.address)
    }

    pub async fn treasury(&self) -> ryokai_treasury::store::Store {
        ryokai_treasury::store::Store::connect(&self.url("treasury"))
            .await
            .unwrap()
    }

    pub async fn run(&self, sql: &str) {
        self.owner
            .execute_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
    }

    /// The one number a query selects, as `n`.
    pub async fn number(&self, sql: &str) -> i64 {
        self.owner
            .query_one_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
            .unwrap()
            .try_get("", "n")
            .unwrap()
    }

    pub async fn tick(&self, minute: DateTime<Utc>, amount: i64) {
        self.run(&format!(
            "INSERT INTO usage_ticks (workspace_id, subject_kind, subject_id, resource, minute_start, quantity, unit, rate_micropesewas, amount_micropesewas)
             VALUES ('{WORKSPACE}', 'replica', gen_random_uuid(), 'process_compute', '{}', 1, 'minute', {amount}, {amount})",
            minute.to_rfc3339()
        ))
        .await;
    }

    /// Moves the balance the way everything must: with a ledger entry.
    pub async fn adjust(&self, pesewas: i64) {
        self.run(&format!(
            "WITH moved AS (
                 UPDATE wallets SET balance_pesewas = balance_pesewas + {pesewas}
                 WHERE id = '{WALLET}' RETURNING balance_pesewas
             )
             INSERT INTO ledger_entries (workspace_id, wallet_id, kind, amount_pesewas, balance_after_pesewas, reason)
             SELECT '{WORKSPACE}', '{WALLET}', 'adjustment', {pesewas}, balance_pesewas, 'test' FROM moved"
        ))
        .await;
    }

    pub async fn balance(&self) -> i64 {
        self.number("SELECT balance_pesewas AS n FROM wallets")
            .await
    }

    pub async fn suspended(&self) -> (i64, i64) {
        (
            self.number("SELECT count(*) AS n FROM environments WHERE status = 'suspended'")
                .await,
            self.number("SELECT count(*) AS n FROM wallets WHERE suspended_at IS NOT NULL")
                .await,
        )
    }

    pub async fn notified(&self) -> i64 {
        self.number("SELECT count(*) AS n FROM notifications WHERE kind = 'wallet.exhausted'")
            .await
    }

    pub async fn building(&self, started: &str) {
        self.run(&format!(
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, started_at, build_started_at)
             VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', 'push', 'building', 'main', {started}, {started})"
        ))
        .await;
    }

    /// How long the recorded build window is, in seconds.
    pub async fn window(&self) -> i64 {
        self.number(
            "SELECT extract(epoch FROM build_finished_at - build_started_at)::bigint AS n FROM deployments",
        )
        .await
    }
}

pub fn id(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap()
}

pub fn minute(ago: i64) -> DateTime<Utc> {
    Utc::now().duration_trunc(Duration::minutes(1)).unwrap() - Duration::minutes(ago)
}
