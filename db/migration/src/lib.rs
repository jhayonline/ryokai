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
        ]
    }
}
