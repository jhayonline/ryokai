//! What things cost, from the price list the meter charges by. Nothing is priced here.

use ryokai_shared::domain::{BillableResource, RATES};

/// The size every managed database and cache is created with: the column's default.
pub const DATASTORE_SIZE: &str = "nano";

/// What a new database or cache costs for each minute it is ready, in micropesewas. None
/// when the meter would not charge for it.
#[must_use]
pub fn datastore_minute(engine: &str) -> Option<i64> {
    let resource = match engine {
        "postgres" => BillableResource::ManagedDatabase,
        "valkey" => BillableResource::ManagedCache,
        _ => return None,
    };
    RATES
        .iter()
        .find(|rate| {
            rate.metered && rate.resource == resource && rate.shape == Some(DATASTORE_SIZE)
        })
        .map(|rate| rate.micropesewas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_of_datastore_have_a_price_and_nothing_else_does() {
        assert!(datastore_minute("postgres").is_some_and(|price| price > 0));
        assert!(datastore_minute("valkey").is_some_and(|price| price > 0));
        assert_eq!(datastore_minute("mysql"), None);
    }
}
