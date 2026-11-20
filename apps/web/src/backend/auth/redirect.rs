//! Post-authentication destinations.

/// Where to send someone after signing in, limited to a path on this site.
///
/// `next` comes from the query string, so it is attacker-controlled. Anything that
/// is not a plain absolute path is replaced with `/dashboard`: `//evil.example`
/// (scheme-relative), `/\evil.example` (which some browsers treat the same way),
/// `https://evil.example`, and anything containing control characters.
#[must_use]
pub fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(path)
            if path.starts_with('/')
                && !path.starts_with("//")
                && !path.starts_with("/\\")
                && !path.chars().any(|c| c.is_control() || c == '\\') =>
        {
            path.to_owned()
        }
        _ => "/dashboard".to_owned(),
    }
}

/// Percent-encodes everything outside the URL unreserved set, for placing a path in
/// a query string.
#[must_use]
pub fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}
