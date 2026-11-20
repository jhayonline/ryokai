//! Access tokens, opaque tokens, password policy and the RBAC table. No database.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use loco_rs::auth::jwt::{JWT, JWTAlgorithm};
use ryokai_web_ui::backend::auth::{
    password,
    rbac::{Capability, can, capabilities_of},
    tokens::{self, ACCESS_TOKEN_TTL_SECONDS},
};
use ryokai_web_ui::backend::models::enums::MemberRole;
use sea_orm::prelude::Uuid;

/// Loco reads the signing secret as base64-encoded key bytes.
const SECRET: &str =
    "cnlva2FpLXRlc3Qtb25seS1zaWduaW5nLWtleS11c2VkLWJ5LXRoZS10ZXN0LXN1aXRlLW5ldmVyLXNoaXAtMDE=";

fn jwt() -> JWT {
    JWT::new(SECRET)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn ids() -> (Uuid, Uuid) {
    (Uuid::new_v4(), Uuid::new_v4())
}

// --- access tokens -----------------------------------------------------------

#[test]
fn an_access_token_round_trips_its_user_and_session() {
    let (user, session) = ids();
    let token = tokens::mint_access(&jwt(), user, session).unwrap();
    let claims = tokens::verify_access(&jwt(), &token).expect("fresh token should verify");
    assert_eq!(claims.user_id, user);
    assert_eq!(claims.session_id, session);
    assert_eq!(
        claims.expires_at - claims.issued_at,
        ACCESS_TOKEN_TTL_SECONDS
    );
}

#[test]
fn a_token_signed_with_another_key_is_refused() {
    let (user, session) = ids();
    let token = tokens::mint_access(
        &JWT::new("YW5vdGhlci1rZXktdGhhdC1pcy1ub3Qtb3Vycw=="),
        user,
        session,
    )
    .unwrap();
    assert!(tokens::verify_access(&jwt(), &token).is_none());
}

#[test]
fn a_tampered_payload_is_refused() {
    let (user, session) = ids();
    let token = tokens::mint_access(&jwt(), user, session).unwrap();
    let mut parts: Vec<String> = token.split('.').map(str::to_owned).collect();
    let mut claims: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(&parts[1]).unwrap()).unwrap();
    claims["pid"] = serde_json::Value::String(Uuid::new_v4().to_string());
    parts[1] = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
    assert!(tokens::verify_access(&jwt(), &parts.join(".")).is_none());
}

#[test]
fn a_tampered_signature_is_refused() {
    let (user, session) = ids();
    let token = tokens::mint_access(&jwt(), user, session).unwrap();
    let (message, _) = token.rsplit_once('.').unwrap();
    let forged = format!("{message}.{}", URL_SAFE_NO_PAD.encode([0u8; 64]));
    assert!(tokens::verify_access(&jwt(), &forged).is_none());
}

#[test]
fn an_unsigned_token_is_refused() {
    let (user, session) = ids();
    let token = tokens::mint_access(&jwt(), user, session).unwrap();
    let claims = token.split('.').nth(1).unwrap();
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT"}"#);
    assert!(tokens::verify_access(&jwt(), &format!("{header}.{claims}.")).is_none());
}

#[test]
fn a_correctly_signed_token_under_another_algorithm_is_refused() {
    let (user, session) = ids();
    let downgraded = JWT::new(SECRET).algorithm(JWTAlgorithm::HS256);
    let token = tokens::mint_access(&downgraded, user, session).unwrap();
    assert!(tokens::verify_access(&jwt(), &token).is_none());
}

#[test]
fn an_expired_token_is_refused() {
    let (user, session) = ids();
    let token = tokens::mint_access(&jwt(), user, session).unwrap();
    let later = now() + ACCESS_TOKEN_TTL_SECONDS + 1;
    assert!(tokens::verify_access_at(&jwt(), &token, later).is_none());
}

#[test]
fn a_token_issued_well_in_the_future_is_refused() {
    let (user, session) = ids();
    let token = tokens::mint_access(&jwt(), user, session).unwrap();
    let earlier = now() - 120;
    assert!(tokens::verify_access_at(&jwt(), &token, earlier).is_none());
}

#[test]
fn garbage_is_refused_without_panicking() {
    for token in ["", ".", "..", "a.b.c", "not a token", "a.b.c.d"] {
        assert!(tokens::verify_access(&jwt(), token).is_none(), "{token:?}");
    }
}

// --- opaque tokens -----------------------------------------------------------

#[test]
fn opaque_tokens_are_unique_and_hash_stably() {
    let first = tokens::new_opaque();
    let second = tokens::new_opaque();
    assert_ne!(first.token, second.token);
    assert_eq!(URL_SAFE_NO_PAD.decode(&first.token).unwrap().len(), 32);
    assert_eq!(tokens::hash_opaque(&first.token), first.hash);
    assert_ne!(first.hash, second.hash);
}

// --- passwords ---------------------------------------------------------------

#[test]
fn the_password_policy_is_length_only() {
    assert!(password::complaint(&"a".repeat(11)).is_some());
    assert!(password::complaint(&"a".repeat(12)).is_none());
    assert!(password::complaint("correct horse battery").is_none());
    // 12 characters, counted as characters rather than bytes.
    assert!(password::complaint(&"é".repeat(12)).is_none());
    // At most 200 bytes, counted as bytes.
    assert!(password::complaint(&"a".repeat(200)).is_none());
    assert!(password::complaint(&"a".repeat(201)).is_some());
    assert!(password::complaint(&"é".repeat(101)).is_some());
}

#[tokio::test]
async fn a_password_verifies_only_against_its_own_hash() {
    let hash = password::hash("correct horse battery staple".to_owned())
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(password::verify("correct horse battery staple".to_owned(), hash.clone()).await);
    assert!(!password::verify("correct horse battery stapler".to_owned(), hash.clone()).await);
    assert!(!password::verify("anything".to_owned(), "not a hash".to_owned()).await);
}

#[tokio::test]
async fn burning_verification_time_never_succeeds() {
    password::burn_verification_time("whatever was typed".to_owned()).await;
}

// --- RBAC --------------------------------------------------------------------

#[test]
fn roles_are_ordered_least_to_most_privileged() {
    assert!(MemberRole::Observer < MemberRole::Engineer);
    assert!(MemberRole::Engineer < MemberRole::Maintainer);
    assert!(MemberRole::Maintainer < MemberRole::Owner);
}

#[test]
fn every_capability_has_the_documented_minimum_role() {
    use Capability::*;
    use MemberRole::*;
    let table = [
        (WorkspaceView, Observer),
        (MemberView, Observer),
        (ProjectView, Observer),
        (EnvironmentView, Observer),
        (BillingView, Observer),
        (SecretList, Observer),
        (ProjectCreate, Engineer),
        (EnvironmentCreate, Engineer),
        (EnvironmentDeploy, Engineer),
        (SecretRead, Engineer),
        (WorkspaceUpdate, Maintainer),
        (MemberInvite, Maintainer),
        (MemberChangeRole, Maintainer),
        (MemberRemove, Maintainer),
        (ProjectDelete, Maintainer),
        (EnvironmentDelete, Maintainer),
        (SecretWrite, Maintainer),
        (AuditRead, Maintainer),
        (BillingManage, Owner),
        (WorkspaceDelete, Owner),
    ];
    assert_eq!(
        table.len(),
        Capability::ALL.len(),
        "table must cover every capability"
    );
    for (capability, minimum) in table {
        assert_eq!(capability.minimum(), minimum, "{capability:?}");
        for role in [Observer, Engineer, Maintainer, Owner] {
            assert_eq!(
                can(role, capability),
                role >= minimum,
                "{role:?} {capability:?}"
            );
        }
    }
}

#[test]
fn an_observer_holds_no_capability_that_changes_anything() {
    let held = capabilities_of(MemberRole::Observer);
    assert!(
        held.iter()
            .all(|capability| capability.as_str().ends_with(".view")
                || *capability == Capability::SecretList)
    );
    assert!(!held.contains(&Capability::SecretRead));
}

#[test]
fn capabilities_have_stable_dotted_names() {
    assert_eq!(Capability::SecretRead.as_str(), "secret.read");
    assert_eq!(Capability::MemberChangeRole.as_str(), "member.change_role");
    assert_eq!(Capability::WorkspaceDelete.as_str(), "workspace.delete");
}
