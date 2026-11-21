//! The GitHub App client, against the in-process fake.

mod support;

use chrono::{Duration, Utc};
use ryokai_web_ui::backend::integrations::github::{Github, GithubError};
use support::fake_github::{FakeGithub, FakeRepository};

async fn client_with(repositories: Vec<FakeRepository>) -> (FakeGithub, Github) {
    let fake = FakeGithub::start().await;
    fake.add_installation("100", "northstar", repositories);
    let github = Github::new(Some(fake.config()));
    (fake, github)
}

#[tokio::test]
async fn a_token_is_minted_once_and_renewed_before_it_expires() {
    let (fake, github) = client_with(vec![]).await;
    let now = Utc::now();

    // The fake only answers when the app JWT verifies against the public key, names
    // the app, and lives no longer than ten minutes.
    let first = github.installation_token_at("100", now).await.unwrap();
    let again = github
        .installation_token_at("100", now + Duration::minutes(50))
        .await
        .unwrap();
    assert_eq!(first, again);
    assert_eq!(fake.mints(), 1);

    let renewed = github
        .installation_token_at("100", now + Duration::minutes(56))
        .await
        .unwrap();
    assert_ne!(first, renewed, "renewed five minutes before the hour is up");
    assert_eq!(fake.mints(), 2);
}

#[tokio::test]
async fn a_missing_installation_is_named_as_such() {
    let (_fake, github) = client_with(vec![]).await;
    assert_eq!(
        github.installation_token("999").await,
        Err(GithubError::InstallationMissing)
    );
    assert_eq!(
        github.installation_token("../app").await,
        Err(GithubError::InstallationMissing),
        "an id that is not a number never reaches GitHub"
    );
}

#[tokio::test]
async fn repositories_are_read_across_every_page() {
    let repositories = (1..=230)
        .map(|n| FakeRepository::new(n, &format!("northstar/repo-{n}")))
        .collect();
    let (fake, github) = client_with(repositories).await;

    let found = github.repositories("100").await.unwrap();
    assert_eq!(found.len(), 230);
    assert_eq!(found[0].id, "1");
    assert_eq!(found[229].full_name, "northstar/repo-230");
    assert_eq!(fake.requests(), 1 + 3, "one mint, three pages of a hundred");
}

#[tokio::test]
async fn a_repository_is_only_visible_through_its_own_installation() {
    let (fake, github) = client_with(vec![FakeRepository::new(7, "northstar/web")]).await;
    fake.add_installation(
        "200",
        "someone-else",
        vec![FakeRepository::new(8, "else/secret")],
    );

    let found = github.repository("100", "7").await.unwrap();
    assert_eq!(found.full_name, "northstar/web");
    assert_eq!(found.default_branch, "main");
    assert_eq!(
        github.repository("100", "8").await,
        Err(GithubError::NotFound)
    );
    assert_eq!(
        github.repository("100", "7/../8").await,
        Err(GithubError::NotFound)
    );
}

#[tokio::test]
async fn branches_and_the_head_commit_are_read() {
    let (_fake, github) = client_with(vec![FakeRepository::new(7, "northstar/web")]).await;

    assert_eq!(
        github.branches("100", "northstar/web").await.unwrap(),
        ["main", "develop"]
    );
    let head = github
        .head_commit("100", "northstar/web", "main")
        .await
        .unwrap();
    assert_eq!(head.sha.len(), 40);
    assert_eq!(head.message, "Head of main", "first line only");
    assert_eq!(
        github.head_commit("100", "northstar/web", "missing").await,
        Err(GithubError::NotFound)
    );
}

#[tokio::test]
async fn a_user_sees_only_the_installations_github_says_they_can() {
    let (fake, github) = client_with(vec![]).await;
    fake.add_installation("200", "someone-else", vec![]);
    fake.add_code("good-code", &["100"]);

    let token = github.exchange_code("good-code").await.unwrap();
    let visible = github.user_installations(&token).await.unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, "100");
    assert_eq!(visible[0].account_login, "northstar");
    assert_eq!(visible[0].account_type, "Organization");

    assert_eq!(
        github.exchange_code("forged").await,
        Err(GithubError::CodeRejected)
    );
}

#[tokio::test]
async fn github_failing_is_unavailable_and_its_detail_stays_out_of_the_error() {
    let (fake, github) = client_with(vec![]).await;
    fake.fail(true);
    let error = github.repositories("100").await.unwrap_err();
    assert_eq!(error, GithubError::Unavailable);
    assert!(!error.to_string().contains("fingerprint"));
}

#[tokio::test]
async fn without_configuration_every_call_says_so() {
    let github = Github::new(None);
    assert!(!github.is_configured());
    assert_eq!(
        github.installation_token("1").await,
        Err(GithubError::NotConfigured)
    );
    assert_eq!(
        github.repositories("1").await,
        Err(GithubError::NotConfigured)
    );
    assert_eq!(
        github.exchange_code("x").await,
        Err(GithubError::NotConfigured)
    );
}
