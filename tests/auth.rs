mod common;

use common::{client, key, vectors};
use rail0::*;
use serde_json::{json, Value};

#[test]
fn message_matches_the_typescript_sdk() {
    let v = vectors();
    let build = |statement| {
        build_siwe_message(&SiweMessage {
            domain: "api.rail0.xyz",
            address: v["address"].as_str().unwrap(),
            uri: "http://api.rail0.xyz",
            chain_id: 1,
            nonce: "abc12345",
            statement,
            issued_at: Some("2026-01-01T00:00:00Z"),
        })
    };
    assert_eq!(build(""), v["siwe"]["plain"]);
    assert_eq!(build(LOGIN_STATEMENT), v["siwe"]["login"]);
}

async fn nonces(server: &mut mockito::Server) {
    let body = json!({"nonce": "abc12345", "expires_at": "2026-01-01T00:05:00Z"});
    server
        .mock("POST", "/auth/nonces")
        .with_body(body.to_string())
        .create_async()
        .await;
}

/// Whether a request carries a proof signed by the test key, with these lines in its message.
fn proves(request: &mockito::Request, lines: &[&str]) -> bool {
    let body: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
    let message = body["message"].as_str().unwrap();
    let sent: Vec<_> = message.split('\n').collect();
    lines.iter().all(|line| sent.contains(line))
        && body["signature"] == personal_sign(&key(), message).unwrap()
}

#[tokio::test]
async fn login_installs_the_token() {
    let mut server = mockito::Server::new_async().await;
    nonces(&mut server).await;
    let session = json!({"token": "jwt", "address": "0x", "account_id": null, "expires_at": "x"});
    let auth = server
        .mock("POST", "/auth")
        .match_request(|request| {
            proves(
                request,
                &[
                    // The host alone in the domain, the port only in the URI.
                    "localhost wants you to sign in with your Ethereum account:",
                    LOGIN_STATEMENT,
                    "URI: http://localhost:3000",
                    "Chain ID: 84532",
                ],
            )
        })
        .with_body(session.to_string())
        .create_async()
        .await;
    let next = server
        .mock("GET", "/tokens")
        .match_header("authorization", "Bearer jwt")
        .with_body("[]")
        .create_async()
        .await;

    let c = client(&server.url());
    let session = c.auth.login(&key(), "localhost:3000", 84532).await.unwrap();
    assert_eq!(session.account_id, None);
    c.tokens.list(&Default::default()).await.unwrap();
    auth.assert_async().await;
    next.assert_async().await;
}

#[tokio::test]
async fn a_failed_verify_keeps_the_current_token() {
    let mut server = mockito::Server::new_async().await;
    let route = server
        .mock("POST", "/auth")
        .match_header("authorization", "Bearer old")
        .with_status(401)
        .with_body(r#"{"code": "invalid_nonce"}"#)
        .expect(2)
        .create_async()
        .await;
    let c = client(&server.url());
    c.set_auth_token(Some("old"));
    for _ in 0..2 {
        let error = c.auth.verify("m", "s").await.unwrap_err();
        assert_eq!(error.code(), Some("invalid_nonce"));
    }
    route.assert_async().await;
}

#[tokio::test]
async fn other_proofs_have_their_own_statement() {
    let mut server = mockito::Server::new_async().await;
    nonces(&mut server).await;
    let route = server
        .mock("POST", "/auth/revoke_all")
        .match_request(|request| proves(request, &[REVOKE_ALL_STATEMENT]))
        .with_body(r#"{"revoked_all": true, "cutoff_at": "x"}"#)
        .create_async()
        .await;
    let c = client(&server.url());
    let proof = c
        .auth
        .prove_address(&key(), "api.rail0.xyz", 1)
        .await
        .unwrap();
    assert!(proof.message.contains(WALLET_LINK_STATEMENT));
    assert!(
        c.auth
            .revoke_all(&key(), "api.rail0.xyz", 1)
            .await
            .unwrap()
            .revoked_all
    );
    route.assert_async().await;
}
