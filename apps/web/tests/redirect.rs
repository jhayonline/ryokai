//! Post-authentication destinations must stay on this site.

use ryokai_web_ui::backend::auth::redirect::safe_next;

#[test]
fn plain_paths_are_kept() {
    assert_eq!(
        safe_next(Some("/ama-studio/usage?tab=1")),
        "/ama-studio/usage?tab=1"
    );
    assert_eq!(safe_next(Some("/")), "/");
}

#[test]
fn anything_that_could_leave_the_site_becomes_the_dashboard() {
    for hostile in [
        "//evil.example",
        "/\\evil.example",
        "https://evil.example",
        "evil.example",
        "javascript:alert(1)",
        "/ok\r\nLocation: https://evil.example",
        "/a\\b",
        "",
    ] {
        assert_eq!(safe_next(Some(hostile)), "/dashboard", "{hostile:?}");
    }
    assert_eq!(safe_next(None), "/dashboard");
}
