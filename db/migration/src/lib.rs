pub mod cli;
pub mod identifiers;
mod m0001_foundations;
mod m0002_tenancy;
mod m0003_wallets;
mod m0004_projects;
mod m0005_audit_log;
mod m0006_credentials;
mod m0007_row_level_security;
mod m0008_workspace_creation_in_scope;
mod m0009_deployment;
mod m0010_conductor_role;
mod m0011_deployments;
mod m0012_forge_role;
mod m0013_git_events;
mod m0014_release;
mod m0015_releaser;
mod m0016_environment_hostname;
mod m0017_relay_role;
mod m0018_usage;
mod m0019_meter_role;
mod m0020_build_timing;
mod m0021_wallet;
mod m0022_treasury_role;
mod m0023_payment_events;
mod m0024_notifications;
mod m0025_postman_role;
mod m0026_bank_channel;
mod m0027_sleep;
mod m0028_warden_role;
mod m0029_sleep_blocker;
mod m0030_reserved_capacity;
mod m0031_one_charge_per_replica_minute;
mod m0032_wake_latency_published;
mod m0033_datastores;
mod m0034_steward_role;
mod m0035_backup_is_recorded_once;
mod m0036_managed_cache;
mod m0037_hostnames;
mod m0038_conductor_hostnames;
mod m0039_preview_environments;
mod m0040_deployments_by_workspace;
mod m0041_site_previews;
mod m0042_secret_bundles_append_only;
mod m0043_hostnames_web_writes;
mod m0044_settle_each_tick;
mod m0045_build_takeovers;
mod m0046_restart_requested;
mod m0047_releaser_returns;
mod m0048_release_checks;
mod m0049_release_check_page;
mod m0050_isolated_release_checks;
mod m0051_test_previous_version;
mod m0052_deployment_failure_kind;
mod m0053_price_alerts;
mod m0054_avatars;
mod migration_support;
pub mod postgres;

use sea_orm_migration::prelude::*;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m0001_foundations::Migration),
            Box::new(m0002_tenancy::Migration),
            Box::new(m0003_wallets::Migration),
            Box::new(m0004_projects::Migration),
            Box::new(m0005_audit_log::Migration),
            Box::new(m0006_credentials::Migration),
            Box::new(m0007_row_level_security::Migration),
            Box::new(m0008_workspace_creation_in_scope::Migration),
            Box::new(m0009_deployment::Migration),
            Box::new(m0010_conductor_role::Migration),
            Box::new(m0011_deployments::Migration),
            Box::new(m0012_forge_role::Migration),
            Box::new(m0013_git_events::Migration),
            Box::new(m0014_release::Migration),
            Box::new(m0015_releaser::Migration),
            Box::new(m0016_environment_hostname::Migration),
            Box::new(m0017_relay_role::Migration),
            Box::new(m0018_usage::Migration),
            Box::new(m0019_meter_role::Migration),
            Box::new(m0020_build_timing::Migration),
            Box::new(m0021_wallet::Migration),
            Box::new(m0022_treasury_role::Migration),
            Box::new(m0023_payment_events::Migration),
            Box::new(m0024_notifications::Migration),
            Box::new(m0025_postman_role::Migration),
            Box::new(m0026_bank_channel::Migration),
            Box::new(m0027_sleep::Migration),
            Box::new(m0028_warden_role::Migration),
            Box::new(m0029_sleep_blocker::Migration),
            Box::new(m0030_reserved_capacity::Migration),
            Box::new(m0031_one_charge_per_replica_minute::Migration),
            Box::new(m0032_wake_latency_published::Migration),
            Box::new(m0033_datastores::Migration),
            Box::new(m0034_steward_role::Migration),
            Box::new(m0035_backup_is_recorded_once::Migration),
            Box::new(m0036_managed_cache::Migration),
            Box::new(m0037_hostnames::Migration),
            Box::new(m0038_conductor_hostnames::Migration),
            Box::new(m0039_preview_environments::Migration),
            Box::new(m0040_deployments_by_workspace::Migration),
            Box::new(m0041_site_previews::Migration),
            Box::new(m0042_secret_bundles_append_only::Migration),
            Box::new(m0043_hostnames_web_writes::Migration),
            Box::new(m0044_settle_each_tick::Migration),
            Box::new(m0045_build_takeovers::Migration),
            Box::new(m0046_restart_requested::Migration),
            Box::new(m0047_releaser_returns::Migration),
            Box::new(m0048_release_checks::Migration),
            Box::new(m0049_release_check_page::Migration),
            Box::new(m0050_isolated_release_checks::Migration),
            Box::new(m0051_test_previous_version::Migration),
            Box::new(m0052_deployment_failure_kind::Migration),
            Box::new(m0053_price_alerts::Migration),
            Box::new(m0054_avatars::Migration),
        ]
    }
}
