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
        ]
    }
}
