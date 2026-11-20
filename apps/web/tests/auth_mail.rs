//! Verification and reset mail, delivered through Loco's stub transport.

mod support;

use std::sync::{Arc, Mutex};

use ryokai_web_ui::backend::mailers::auth::{self, AuthMail, AuthMailKind};

/// Collects everything written through `tracing` while a test runs.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

const TOKEN: &str = "an-opaque-token-value-for-tests";

fn mail(kind: AuthMailKind, name: &str) -> AuthMail {
    AuthMail {
        kind,
        to: "ama@example.com".to_owned(),
        name: name.to_owned(),
        token: TOKEN.to_owned(),
    }
}

/// Lettre's stub keeps raw messages: quoted-printable bodies wrap at 76 columns with
/// a trailing `=`, so unwrap them before searching.
fn unwrapped(message: &str) -> String {
    message.replace("=\r\n", "").replace("=3D", "=")
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_verification_mail_carries_a_link_with_its_token() {
    let app = support::TestApp::boot().await;
    auth::send(app.ctx(), mail(AuthMailKind::Verification, "Ama"))
        .await
        .unwrap();

    let deliveries = app.ctx().mailer.as_ref().unwrap().deliveries();
    assert_eq!(deliveries.count, 1);
    let message = unwrapped(&deliveries.messages[0]);
    assert!(message.contains("To: ama@example.com"), "{message}");
    assert!(message.contains("Confirm your email"), "{message}");
    assert!(
        message.contains(&format!("http://localhost/verify-email?token={TOKEN}")),
        "{message}"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_reset_mail_links_to_the_reset_page() {
    let app = support::TestApp::boot().await;
    auth::send(app.ctx(), mail(AuthMailKind::PasswordReset, "Ama"))
        .await
        .unwrap();

    let message = unwrapped(&app.ctx().mailer.as_ref().unwrap().deliveries().messages[0]);
    assert!(message.contains("Reset your password"), "{message}");
    assert!(
        message.contains(&format!("http://localhost/reset-password?token={TOKEN}")),
        "{message}"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_name_cannot_inject_markup_into_the_html_part() {
    let app = support::TestApp::boot().await;
    auth::send(
        app.ctx(),
        mail(
            AuthMailKind::Verification,
            "<a href=\"https://evil.example\">Ama</a>",
        ),
    )
    .await
    .unwrap();

    let message = unwrapped(&app.ctx().mailer.as_ref().unwrap().deliveries().messages[0]);
    // The plain-text part shows the name verbatim, which is harmless. Only the HTML
    // part is interpreted by a mail client.
    let html = message
        .split("Content-Type: text/html")
        .nth(1)
        .expect("the message should have an HTML part");
    assert!(
        !html.contains("<a href=\"https://evil.example\">"),
        "{html}"
    );
    assert!(html.contains("&lt;a href="), "{html}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn sending_never_writes_the_token_to_the_log() {
    let app = support::TestApp::boot().await;
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    auth::send(app.ctx(), mail(AuthMailKind::PasswordReset, "Ama"))
        .await
        .unwrap();

    assert_eq!(app.ctx().mailer.as_ref().unwrap().deliveries().count, 1);
    assert!(!captured.text().contains(TOKEN), "{}", captured.text());
}

#[test]
fn links_are_built_from_the_public_origin_without_doubling_slashes() {
    assert_eq!(
        auth::link("https://ryokai.app/", AuthMailKind::Verification, "abc"),
        "https://ryokai.app/verify-email?token=abc"
    );
    assert_eq!(
        auth::link("http://localhost:3001", AuthMailKind::PasswordReset, "abc"),
        "http://localhost:3001/reset-password?token=abc"
    );
}
