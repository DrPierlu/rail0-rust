mod common;

use common::{client, key, refused, vectors};
use rail0::*;
use serde_json::json;

async fn prepared(server: &mut mockito::Server) {
    let payout = &vectors()["payout"]["payout"];
    server
        .mock("POST", "/payouts/prepare")
        .with_body(payout.to_string())
        .create_async()
        .await;
}

fn request(destination_id: &str, amount: Option<&str>) -> PreparePayoutRequest {
    PreparePayoutRequest {
        destination_id: destination_id.into(),
        amount: amount.map(Into::into),
        ..Default::default()
    }
}

#[tokio::test]
async fn prepare_and_submit() {
    let mut server = mockito::Server::new_async().await;
    prepared(&mut server).await;
    let submit = server
        .mock("POST", "/payouts/po1/submit")
        .match_body(mockito::Matcher::Json(
            json!({"signed_transaction": vectors()["payout"]["raw"]}),
        ))
        .with_status(202)
        .with_body(r#"{"status": "submitted"}"#)
        .create_async()
        .await;
    let checks = PayoutChecks {
        decimals: Some(6),
        ..Default::default()
    };
    let payout = client(&server.url())
        .payouts
        .prepare_and_submit(&request("d1", Some("11")), &key(), &checks)
        .await
        .unwrap();
    assert_eq!(payout.status, PayoutStatus::Submitted);
    submit.assert_async().await;
}

#[tokio::test]
async fn nothing_is_signed_for_another_payout() {
    let mut server = mockito::Server::new_async().await;
    prepared(&mut server).await;
    let submit = server
        .mock("POST", "/payouts/po1/submit")
        .expect(0)
        .create_async()
        .await;
    let payouts = client(&server.url()).payouts;
    let proof = PreparePayoutRequest {
        purpose: Some(PayoutPurpose::Proof),
        ..request("d1", None)
    };
    let capped = PayoutChecks {
        max_amount: Some("1"),
        ..Default::default()
    };
    let exact = PayoutChecks {
        amount: Some("10"),
        decimals: Some(6),
        ..Default::default()
    };
    let none = PayoutChecks::default();
    for (params, checks, message) in [
        (
            request("d2", Some("all")),
            &none,
            "to destination d1, not d2",
        ),
        (proof, &none, "prepared a payout, not a proof"),
        (request("d1", Some("11")), &none, "decimals are unknown"),
        (
            request("d1", Some("all")),
            &capped,
            "more than the 1 allowed",
        ),
        // The checks' own amount counts too.
        (request("d1", Some("11")), &exact, "you asked for 10000000"),
    ] {
        refused(
            payouts.prepare_and_submit(&params, &key(), checks).await,
            message,
        );
    }
    submit.assert_async().await;
}

#[tokio::test]
async fn a_failed_submit_names_the_payout() {
    let mut server = mockito::Server::new_async().await;
    prepared(&mut server).await;
    let route = server.mock("POST", "/payouts/po1/submit");
    route
        .with_status(502)
        .with_body(r#"{"code": "broadcast_failed"}"#)
        .create_async()
        .await;
    let error = client(&server.url())
        .payouts
        .prepare_and_submit(
            &request("d1", Some("all")),
            &key(),
            &PayoutChecks::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), Some("broadcast_failed"));
    assert!(matches!(error, Rail0Error::PayoutSubmit { payout_id, .. } if payout_id == "po1"));
}

#[tokio::test]
async fn a_destination_states_its_label_and_minimum() {
    let destinations = client("http://127.0.0.1:1").payout_destinations;
    let create =
        |label: &str, min_amount: Option<&str>, no_minimum| CreatePayoutDestinationRequest {
            label: label.into(),
            min_amount: min_amount.map(Into::into),
            no_minimum,
            ..Default::default()
        };
    for (params, message) in [
        (create("", None, true), "label required"),
        (create(" ", None, true), "label required"),
        (
            create("a", None, false),
            "state the venue's deposit minimum",
        ),
        (create("a", Some(" "), false), "may not be blank"),
        (create("a", Some("1"), true), "not both"),
    ] {
        let error = destinations.create(&params).await.unwrap_err();
        assert!(
            matches!(&error, Rail0Error::InvalidInput(m) if m.contains(message)),
            "{error}"
        );
    }
}
