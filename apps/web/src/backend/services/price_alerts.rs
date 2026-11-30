//! People who asked, on the landing page, to be told when a price changes. The web tier
//! can only add them, so nothing here can read one back.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};

use super::accounts::{email_is_plausible, normalise_email};

/// The longest an address or a name may be, as `price_alerts` has it.
const EMAIL: usize = 254;
const NAME: usize = 100;

/// The address to add, or `None` if it cannot be one.
#[must_use]
pub fn address(email: &str) -> Option<String> {
    let email = normalise_email(email);
    (email.chars().count() <= EMAIL && email_is_plausible(&email)).then_some(email)
}

/// Adds an address from [`address`]. One that is already there is left as it was, and
/// the answer is the same, so it does not say who has asked.
///
/// # Errors
///
/// Returns the database error if it cannot be added.
pub async fn add(db: &DatabaseConnection, email: &str, name: &str) -> Result<(), DbErr> {
    let name: String = name.trim().chars().take(NAME).collect();
    // No conflict target: naming one needs permission to read the column.
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO price_alerts (email, name) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        [email.into(), name.into()],
    ))
    .await?;
    Ok(())
}
