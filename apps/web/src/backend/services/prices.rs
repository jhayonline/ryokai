//! What things cost, from the price list the meter charges by. Nothing is priced here.

use ryokai_shared::domain::{BillableResource, RATES};

/// The size every managed database and cache is created with: the column's default.
pub const DATASTORE_SIZE: &str = "nano";

/// What the meter charges for a minute of `resource`, as `(size, micropesewas)`.
fn minutes(resource: BillableResource) -> impl Iterator<Item = (Option<&'static str>, i64)> {
    RATES
        .iter()
        .filter(move |rate| rate.metered && rate.resource == resource)
        .map(|rate| (rate.shape, rate.micropesewas))
}

/// What a new database or cache costs for each minute it is ready, in micropesewas. None
/// when the meter would not charge for it.
#[must_use]
pub fn datastore_minute(engine: &str) -> Option<i64> {
    let resource = match engine {
        "postgres" => BillableResource::ManagedDatabase,
        "valkey" => BillableResource::ManagedCache,
        _ => return None,
    };
    minutes(resource)
        .find(|(size, _)| *size == Some(DATASTORE_SIZE))
        .map(|(_, price)| price)
}

/// What a minute of compute costs at the smallest and the largest size.
#[must_use]
pub fn compute_minute() -> Option<(i64, i64)> {
    let prices = || minutes(BillableResource::ProcessCompute).map(|(_, price)| price);
    prices().min().zip(prices().max())
}

/// What a minute spent building costs.
#[must_use]
pub fn build_minute() -> Option<i64> {
    minutes(BillableResource::BuildMinutes)
        .map(|(_, price)| price)
        .next()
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

    #[test]
    fn compute_and_builds_have_prices() {
        assert!(compute_minute().is_some_and(|(least, most)| 0 < least && least < most));
        assert!(build_minute().is_some_and(|price| price > 0));
    }
}
