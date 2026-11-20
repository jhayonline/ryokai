//! Workspace slugs. Ported from the retired TypeScript suite.

use ryokai_web_ui::backend::services::slug::{candidates, is_reserved, slugify};

fn satisfies_database_shape(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 40
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
}

#[test]
fn lowercases_and_hyphenates() {
    assert_eq!(slugify("Ama's Studio"), "ama-s-studio");
    assert_eq!(slugify("  Kofi   &   Co.  "), "kofi-co");
}

#[test]
fn strips_accents_rather_than_dropping_the_letter() {
    assert_eq!(slugify("Café Déjà"), "cafe-deja");
}

#[test]
fn never_starts_or_ends_with_a_hyphen() {
    assert_eq!(slugify("--edge--"), "edge");
    assert_eq!(slugify("!!!"), "workspace");
}

#[test]
fn falls_back_for_a_name_with_nothing_slugifiable_in_it() {
    assert_eq!(slugify("🎧🎧🎧"), "workspace");
    assert_eq!(slugify("日本語"), "workspace");
}

#[test]
fn stays_inside_the_length_the_database_accepts() {
    let slug = slugify(&"a".repeat(120));
    assert!(satisfies_database_shape(&slug), "{slug}");
    let cut_at_hyphen = slugify(&format!("{}-{}", "a".repeat(39), "b".repeat(10)));
    assert!(satisfies_database_shape(&cut_at_hyphen), "{cut_at_hyphen}");
}

#[test]
fn offers_the_plain_slug_first() {
    assert_eq!(candidates("ama-studio")[0], "ama-studio");
}

#[test]
fn suffixes_the_rest_without_revealing_who_holds_the_name() {
    let offered = candidates("ama-studio");
    assert_eq!(offered.len(), 6);
    for candidate in &offered[1..] {
        let suffix = candidate
            .strip_prefix("ama-studio-")
            .expect("suffixed candidate should keep the base");
        assert_eq!(suffix.len(), 4, "{candidate}");
        assert!(
            suffix
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
    }
    assert!(!offered.contains(&"ama-studio-2".to_owned()));
}

#[test]
fn every_candidate_satisfies_the_database_constraint() {
    for candidate in candidates(&"x".repeat(60)) {
        assert!(satisfies_database_shape(&candidate), "{candidate}");
    }
}

#[test]
fn never_offers_a_reserved_name_bare() {
    let offered = candidates("Dashboard");
    assert!(!offered.contains(&"dashboard".to_owned()));
    assert_eq!(offered.len(), 5);
    assert!(offered[0].starts_with("dashboard-"));
}

#[test]
fn knows_which_names_are_reserved() {
    for reserved in [
        "api",
        "settings",
        "dashboard",
        "sign-in",
        "pkg",
        "fonts",
        "vendor",
        "accept-invitation",
    ] {
        assert!(is_reserved(reserved), "{reserved}");
    }
    assert!(!is_reserved("ama-studio"));
}
