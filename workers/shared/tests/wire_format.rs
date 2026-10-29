//! Proves the generated Rust types speak exactly the JSON the TypeScript side
//! expects. These assertions are the contract between the two languages: if the
//! generator's conventions ever change, this is where it surfaces, rather than in a
//! billing path weeks later.

// A test fixture that fails to parse is a broken test, which is exactly what a panic
// should report. The workspace forbids these in library code, not here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use chrono::{DateTime, Utc};
use ryokai_shared::domain::{
    Environment, EnvironmentKind, EnvironmentStatus, MemberRole, Wallet, Workspace, WorkspaceStatus,
};
use serde_json::{Value, json};
use uuid::Uuid;

fn ts(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .expect("valid rfc3339 in test fixture")
        .with_timezone(&Utc)
}

fn id(raw: &str) -> Uuid {
    Uuid::parse_str(raw).expect("valid uuid in test fixture")
}

#[test]
fn struct_fields_serialise_as_camel_case() {
    let workspace = Workspace {
        id: id("11111111-1111-4111-8111-111111111111"),
        name: "Kwame's Studio".to_owned(),
        slug: "kwame-studio".to_owned(),
        status: WorkspaceStatus::Active,
        created_at: ts("2026-10-27T09:00:00Z"),
        updated_at: ts("2026-10-27T09:00:00Z"),
        deleted_at: None,
    };

    let encoded: Value = serde_json::to_value(&workspace).expect("serialises");

    assert!(
        encoded.get("createdAt").is_some(),
        "snake_case leaked onto the wire"
    );
    assert!(encoded.get("created_at").is_none());
    assert_eq!(
        encoded["deletedAt"],
        Value::Null,
        "absent optionals are null, not missing"
    );
    assert_eq!(encoded["createdAt"], json!("2026-10-27T09:00:00Z"));
}

#[test]
fn enums_serialise_as_the_values_postgres_stores() {
    assert_eq!(
        serde_json::to_value(WorkspaceStatus::Suspended).unwrap(),
        json!("suspended")
    );
    assert_eq!(
        serde_json::to_value(MemberRole::Maintainer).unwrap(),
        json!("maintainer")
    );
    assert_eq!(
        serde_json::to_value(EnvironmentKind::Preview).unwrap(),
        json!("preview")
    );
    assert_eq!(
        serde_json::to_value(EnvironmentStatus::Sleeping).unwrap(),
        json!("sleeping")
    );

    assert_eq!(MemberRole::Observer.as_str(), "observer");
    assert_eq!(MemberRole::Owner.to_string(), "owner");
}

#[test]
fn money_crosses_the_wire_as_a_string() {
    let wallet = Wallet {
        id: id("22222222-2222-4222-8222-222222222222"),
        workspace_id: id("11111111-1111-4111-8111-111111111111"),
        currency: "GHS".to_owned(),
        balance_pesewas: 4_250,
        low_balance_threshold_pesewas: 1_000,
        unsettled_micropesewas: 666_800,
        usage_settled_through: None,
        balance_reconciled_at: None,
        low_balance_notified_at: None,
        suspended_at: None,
        created_at: ts("2026-10-27T09:00:00Z"),
        updated_at: ts("2026-10-27T09:00:00Z"),
    };

    let encoded: Value = serde_json::to_value(&wallet).expect("serialises");

    assert_eq!(
        encoded["balancePesewas"],
        json!("4250"),
        "money must not be a JSON number"
    );
    assert_eq!(encoded["lowBalanceThresholdPesewas"], json!("1000"));
    assert_eq!(encoded["balanceReconciledAt"], Value::Null);

    // The sub-pesewa carry crosses as a string too. It is the one figure on a wallet
    // that is not in pesewas, and a reader that took it for one would be out by a
    // factor of a million.
    assert_eq!(encoded["unsettledMicropesewas"], json!("666800"));
}

#[test]
fn money_round_trips_through_a_typescript_shaped_payload() {
    let from_api = json!({
        "id": "22222222-2222-4222-8222-222222222222",
        "workspaceId": "11111111-1111-4111-8111-111111111111",
        "currency": "GHS",
        "balancePesewas": "-1250",
        "lowBalanceThresholdPesewas": "500",
        "unsettledMicropesewas": "0",
        "usageSettledThrough": null,
        "balanceReconciledAt": "2026-10-27T10:30:00Z",
        "lowBalanceNotifiedAt": null,
        "suspendedAt": null,
        "createdAt": "2026-10-27T09:00:00Z",
        "updatedAt": "2026-10-27T10:30:00Z"
    });

    let wallet: Wallet = serde_json::from_value(from_api).expect("deserialises");

    assert_eq!(
        wallet.balance_pesewas, -1250,
        "a negative balance must survive the round trip"
    );
    assert_eq!(wallet.low_balance_threshold_pesewas, 500);
    assert!(wallet.balance_reconciled_at.is_some());
}

#[test]
fn large_amounts_keep_full_precision() {
    // Beyond 2^53: a JSON number would silently lose the low bits here.
    let wallet = Wallet {
        id: id("22222222-2222-4222-8222-222222222222"),
        workspace_id: id("11111111-1111-4111-8111-111111111111"),
        currency: "GHS".to_owned(),
        balance_pesewas: 9_007_199_254_740_993,
        low_balance_threshold_pesewas: 0,
        unsettled_micropesewas: 0,
        usage_settled_through: None,
        balance_reconciled_at: None,
        low_balance_notified_at: None,
        suspended_at: None,
        created_at: ts("2026-10-27T09:00:00Z"),
        updated_at: ts("2026-10-27T09:00:00Z"),
    };

    let encoded = serde_json::to_string(&wallet).expect("serialises");
    let decoded: Wallet = serde_json::from_str(&encoded).expect("deserialises");

    assert_eq!(decoded.balance_pesewas, 9_007_199_254_740_993);
}

#[test]
fn entities_know_their_table() {
    assert_eq!(Workspace::TABLE, "workspaces");
    assert_eq!(Environment::TABLE, "environments");
}
