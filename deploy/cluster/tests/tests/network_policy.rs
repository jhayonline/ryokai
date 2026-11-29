//! The cluster enforces network policies, which is what keeps one customer's pods from
//! another's.
//!
//! k3s's own network accepts a NetworkPolicy and enforces nothing, so everything looks
//! right and the traffic still flows. So this shows first that two namespaces can talk,
//! or the rest would pass on a cluster where nothing can, and then that a policy stops
//! them.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{apply, kubectl, read, until};
use uuid::Uuid;

#[tokio::test]
async fn a_network_policy_is_enforced_and_not_merely_accepted() {
    let image = std::env::var("RYOKAI_TEST_IMAGE").expect("RYOKAI_TEST_IMAGE");
    let run = &Uuid::new_v4().to_string()[..8];
    let (client, server) = (
        format!("netpol-client-{run}"),
        format!("netpol-server-{run}"),
    );
    apply(&format!(
        r#"
apiVersion: v1
kind: Namespace
metadata: {{ name: {client} }}
---
apiVersion: v1
kind: Namespace
metadata: {{ name: {server} }}
---
apiVersion: v1
kind: Pod
metadata: {{ name: app, namespace: {client} }}
spec: {{ containers: [{{ name: app, image: "{image}", env: [{{ name: PORT, value: "8080" }}] }}] }}
---
apiVersion: v1
kind: Pod
metadata: {{ name: app, namespace: {server} }}
spec: {{ containers: [{{ name: app, image: "{image}", env: [{{ name: PORT, value: "8080" }}] }}] }}
"#
    ))
    .await;
    for namespace in [&client, &server] {
        let ready = kubectl(&[
            "-n",
            namespace,
            "wait",
            "--for=condition=Ready",
            "pod/app",
            "--timeout=180s",
        ])
        .await;
        assert!(ready.status.success(), "{ready:?}");
    }

    // By address, so that what is tested is the connection and not DNS.
    let address = read(&[
        "-n",
        &server,
        "get",
        "pod",
        "app",
        "-o",
        "jsonpath={.status.podIP}",
    ])
    .await;
    let fetch = format!(
        "import urllib.request as u; print(u.urlopen('http://{address}:8080/', timeout=4).status)"
    );
    let connects = || async {
        read(&["-n", &client, "exec", "app", "--", "python3", "-c", &fetch]).await == "200"
    };
    until("the namespaces to reach each other", 60, connects).await;

    let policy = |name: &str, ingress: &str| {
        format!(
            r#"
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata: {{ name: {name}, namespace: {server} }}
spec:
  podSelector: {{}}
  policyTypes: [Ingress]
  ingress: {ingress}
"#
        )
    };
    apply(&policy("deny", "[]")).await;
    // Programmed a moment after it is accepted.
    until("the policy to stop them", 60, || async {
        !connects().await
    })
    .await;

    // And it was that policy: allowing the one namespace back lets it through.
    apply(&policy(
        "allow",
        &format!(
            "[{{ from: [{{ namespaceSelector: {{ matchLabels: {{ kubernetes.io/metadata.name: {client} }} }} }}] }}]"
        ),
    ))
    .await;
    until("the allowed namespace to get through", 60, connects).await;

    kubectl(&["delete", "namespace", &client, &server, "--wait=false"]).await;
}
