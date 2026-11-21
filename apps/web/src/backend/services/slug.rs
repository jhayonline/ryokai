//! Slugs for workspaces.
//!
//! A slug appears in hostnames, so the rules are DNS's rather than ours: lowercase,
//! alphanumeric and hyphens, no leading or trailing hyphen, 40 characters at most.
//! The database enforces the same shape, so a slug that escapes this module is
//! rejected rather than deployed.

use rand::Rng;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const MAX_LENGTH: usize = 40;
const SUFFIX_LENGTH: usize = 4;
const ATTEMPTS: usize = 6;
const FALLBACK: &str = "workspace";

/// Slugs that would shadow a route or a served asset directory.
///
/// A workspace lives at `/<slug>`, so a workspace called "Dashboard" would sit on
/// top of `/dashboard`. The customer would not get a broken page; they would get
/// somebody else's page and no way to reach their own. Reserved here rather than
/// in a route guard, so the name is never issued.
const RESERVED: [&str; 40] = [
    "about",
    "accept-invitation",
    "account",
    "admin",
    "api",
    "assets",
    "billing",
    "blog",
    "contact",
    "dashboard",
    "docs",
    "fonts",
    "forgot-password",
    "health",
    "help",
    "legal",
    "login",
    "logout",
    "new",
    "pkg",
    "pricing",
    "privacy",
    "public",
    "reset-password",
    "settings",
    "sign-in",
    "sign-out",
    "sign-up",
    "static",
    "status",
    "support",
    "team",
    "terms",
    "usage",
    "vendor",
    "verify-email",
    "workspace",
    "workspaces",
    "deployments",
    "www",
];

#[must_use]
pub fn is_reserved(slug: &str) -> bool {
    RESERVED.contains(&slug)
}

/// Turns a display name into a slug of the database's shape.
#[must_use]
pub fn slugify(input: &str) -> String {
    // Decompose, then drop combining marks: "é" becomes "e" instead of vanishing.
    let mut slug = String::with_capacity(input.len());
    let mut pending_hyphen = false;
    for c in input.nfkd().filter(|c| !is_combining_mark(*c)) {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if pending_hyphen && !slug.is_empty() {
                slug.push('-');
            }
            pending_hyphen = false;
            slug.push(c);
        } else {
            pending_hyphen = true;
        }
    }
    let slug = trim_to(&slug, MAX_LENGTH);
    // An all-emoji or all-script name still needs a usable hostname.
    if slug.is_empty() {
        FALLBACK.to_owned()
    } else {
        slug
    }
}

/// The slugs to try, in order: the plain slug, then randomly suffixed variants.
///
/// Suffixes are random rather than sequential. `acme-2` tells the next person that
/// `acme` exists and belongs to someone else, which is a small information leak and
/// a steady stream of support questions about who has their name. A reserved slug is
/// only ever offered suffixed, so someone can still call their workspace "Docs" and
/// get `docs-7f3a`.
#[must_use]
pub fn candidates(input: &str) -> Vec<String> {
    offered(input, true)
}

/// As [`candidates`], without the reserved list. A project slug never stands alone
/// at the start of a path, so a repository called `docs` can keep its name.
#[must_use]
pub fn project_candidates(input: &str) -> Vec<String> {
    offered(input, false)
}

fn offered(input: &str, avoid_reserved: bool) -> Vec<String> {
    let base = slugify(input);
    let stem = trim_to(&base, MAX_LENGTH - SUFFIX_LENGTH - 1);
    let mut offered = Vec::with_capacity(ATTEMPTS);
    if !(avoid_reserved && is_reserved(&base)) {
        offered.push(base);
    }
    for _ in 1..ATTEMPTS {
        offered.push(format!("{stem}-{}", suffix()));
    }
    offered
}

fn suffix() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    (0..SUFFIX_LENGTH)
        .map(|_| char::from(ALPHABET[rng.random_range(0..ALPHABET.len())]))
        .collect()
}

/// Truncates to `length` bytes (slugs are ASCII) without leaving a hyphen at the cut.
fn trim_to(value: &str, length: usize) -> String {
    value
        .get(..length.min(value.len()))
        .unwrap_or(value)
        .trim_end_matches('-')
        .to_owned()
}
