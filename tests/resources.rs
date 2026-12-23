//! Every method calls its own route, with its own body.

mod common;

use std::sync::{Arc, Mutex};

use common::client;
use rail0::*;
use serde_json::{json, Value};

type Seen = Arc<Mutex<Vec<(String, String, Value, Option<String>)>>>;

/// A server that records every request. Its answer is of no use to most calls, which then fail:
/// what matters here is what was sent.
async fn recorder() -> (mockito::ServerGuard, Seen) {
    let mut server = mockito::Server::new_async().await;
    let seen = Seen::default();
    let log = seen.clone();
    for method in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
        let log = log.clone();
        server
            .mock(method, mockito::Matcher::Any)
            .match_request(move |r| {
                let body = r.body().unwrap();
                let key = r
                    .header("idempotency-key")
                    .first()
                    .map(|v| v.to_str().unwrap().into());
                log.lock().unwrap().push((
                    r.method().to_owned(),
                    r.path_and_query().to_owned(),
                    serde_json::from_slice(body).unwrap_or_default(),
                    key,
                ));
                true
            })
            .with_body("null")
            .create_async()
            .await;
    }
    (server, seen)
}

macro_rules! routes {
    ($c:ident, $seen:ident; $($call:expr => $method:literal $route:literal $(, $body:tt)?;)+) => {
        $(
            $seen.lock().unwrap().clear();
            let _ = $call.await;
            let sent = $seen.lock().unwrap().last().cloned().expect(stringify!($call));
            #[allow(unused_mut, unused_assignments)]
            let mut body = Value::Null;
            $(body = json!($body);)?
            assert_eq!((sent.0.as_str(), sent.1.as_str(), sent.2), ($method, $route, body));
        )+
    };
}

#[tokio::test]
async fn every_route() {
    let (server, seen) = recorder().await;
    let c = client(&server.url());
    let paging = Paging {
        page: Some(2),
        per_page: None,
    };
    let topics = vec![WebhookTopic::PaymentsCreated, WebhookTopic::PaymentsVoided];
    let payment = CreatePaymentRequest {
        chain_id: 1,
        mode: PaymentMode::Charge,
        amount: "1".into(),
        token: "t".into(),
        payer: "a".into(),
        payee: "b".into(),
        ..Default::default()
    };
    let destination = CreatePayoutDestinationRequest {
        label: "a".into(),
        no_minimum: true,
        ..Default::default()
    };
    let refund = PrepareRequest {
        amount: Some("1".into()),
        reason: Some(RefundReason::Other.to_string()),
        ..Default::default()
    };
    let wallet = CreateWalletRequest {
        address: "0xa".into(),
        ..Default::default()
    };
    let token = AddWalletTokenRequest {
        chain_id: 1,
        token: "t".into(),
        default: Some(true),
    };
    let webhook = CreateWebhookRequest {
        name: "n".into(),
        callback_url: "u".into(),
        topics: topics.clone(),
    };

    routes! { c, seen;
        c.health.get() => "GET" "/health";
        c.auth.get_nonce() => "POST" "/auth/nonces", {};
        c.auth.logout() => "POST" "/auth/logout", {};
        c.auth.revoke("t") => "POST" "/auth/revoke", {"token": "t"};
        c.chains.list(&ChainFilters { symbol: Some("ETH".into()), ..Default::default() }) => "GET" "/blockchains?symbol=ETH";
        c.tokens.list(&TokenFilters { chain_id: Some(1), active: Some(true), symbol: None }) => "GET" "/tokens?active=true&chain_id=1";
        c.disputes.list(&DisputeFilters { status: Some(DisputeStatus::Open), ..Default::default() }) => "GET" "/disputes?status=open";
        c.events.list(&EventFilters { topic: topics.clone(), ..Default::default() }) => "GET" "/events?topic=payments.created,payments.voided";
        c.payment_methods.by_address("0xa") => "GET" "/payment_methods?address=0xa";
        c.payment_methods.by_account("a") => "GET" "/payment_methods?account_id=a";

        c.accounts.get("a") => "GET" "/accounts/a";
        c.accounts.update("a", &UpdateAccountRequest { refund_ttl: Some(None), ..Default::default() }) => "PATCH" "/accounts/a", {"refund_ttl": null};
        c.wallets.list("a", &WalletFilters { token_active: Some(false), ..Default::default() }) => "GET" "/accounts/a/wallets?token_active=false";
        c.wallets.get("a", "w") => "GET" "/accounts/a/wallets/w";
        c.wallets.create("a", &wallet) => "POST" "/accounts/a/wallets", {"address": "0xa", "message": "", "signature": ""};
        c.wallets.update("a", "w", &UpdateWalletRequest { active: Some(true), label: None }) => "PATCH" "/accounts/a/wallets/w", {"active": true};
        c.wallets.delete("a", "w") => "DELETE" "/accounts/a/wallets/w";
        c.wallets.balances("a", "w", &BalanceFilters { chain_id: Some(1), token_symbol: None }) => "GET" "/accounts/a/wallets/w/balances?chain_id=1";
        c.wallets.add_token("a", "w", &token) => "POST" "/accounts/a/wallets/w/tokens", {"chain_id": 1, "token": "t", "default": true};
        c.wallets.remove_token("a", "w", "t") => "DELETE" "/accounts/a/wallets/w/tokens/t";
        c.wallets.enable_token("a", "w", "t") => "PATCH" "/accounts/a/wallets/w/tokens/t/enable";
        c.wallets.disable_token("a", "w", "t") => "PATCH" "/accounts/a/wallets/w/tokens/t/disable";

        c.webhooks.list(&WebhookFilters { active: Some(true), ..Default::default() }) => "GET" "/webhooks?active=true";
        c.webhooks.create(&webhook) => "POST" "/webhooks", {"name": "n", "callback_url": "u", "topics": ["payments.created", "payments.voided"]};
        c.webhooks.get("w") => "GET" "/webhooks/w";
        c.webhooks.update("w", &UpdateWebhookRequest { name: Some("n".into()), ..Default::default() }) => "PATCH" "/webhooks/w", {"name": "n"};
        c.webhooks.delete("w") => "DELETE" "/webhooks/w";
        c.webhooks.enable("w") => "PUT" "/webhooks/w/enable";
        c.webhooks.disable("w") => "PUT" "/webhooks/w/disable";
        c.webhooks.rotate_secret("w") => "PUT" "/webhooks/w/rotate_secret";
        c.webhooks.reset_circuit("w") => "PUT" "/webhooks/w/reset_circuit";
        c.webhooks.test("w") => "POST" "/webhooks/w/test", {};
        c.webhooks.event_callbacks("w", &EventCallbackFilters { status: Some(EventCallbackStatus::Failed), ..Default::default() }) => "GET" "/webhooks/w/event_callbacks?status=failed";
        c.webhooks.redeliver("w", "e") => "POST" "/webhooks/w/event_callbacks/e/redeliver", {};

        c.payments.create(&payment, None) => "POST" "/payments", {"chain_id": 1, "mode": "charge", "amount": "1", "token": "t", "payer": "a", "payee": "b"};
        c.payments.list(&PaymentFilters { status: vec![PaymentStatus::Authorized, PaymentStatus::Expired], after: Some("".into()), ..Default::default() }) => "GET" "/payments?after=&status=authorized,expired";
        c.payments.get("p") => "GET" "/payments/p";
        c.payments.update("p", &UpdatePaymentRequest { description: Some("".into()), ..Default::default() }) => "PATCH" "/payments/p", {"description": ""};
        c.payments.sign("p", "0x") => "PUT" "/payments/p/sign", {"signature": "0x"};
        c.payments.transactions("p", &TransactionFilters { operation: Some(TransactionOperation::Dispute), ..Default::default() }) => "GET" "/payments/p/transactions?operation=dispute";
        c.payments.get_transaction("p", "t") => "GET" "/payments/p/transactions/t";
        c.payments.redrive("p", "t") => "POST" "/payments/p/transactions/t/redrive", {};
        c.payments.disputes("p", &Default::default()) => "GET" "/payments/p/disputes";

        c.payments.prepare("p", "refund", &refund, None) => "POST" "/payments/p/refund/prepare", {"amount": "1", "reason": "other"};
        c.payments.prepare("p", "void", &Default::default(), None) => "POST" "/payments/p/void/prepare";
        c.payments.submit("p", "close_dispute", "0x1") => "POST" "/payments/p/dispute/close", {"signed_transaction": "0x1"};
        c.payments.submit_by_hash("p", TransactionOperation::Charge, "0x2") => "POST" "/payments/p/charge/submitted", {"transaction_hash": "0x2"};
        c.payments.submit_by_hash("p", TransactionOperation::Dispute, "0x2") => "POST" "/payments/p/dispute/submitted", {"transaction_hash": "0x2"};
        c.payments.submit_by_hash("p", TransactionOperation::CloseDispute, "0x2") => "POST" "/payments/p/dispute/close/submitted", {"transaction_hash": "0x2"};
        c.payments.authorize_prepare("p", None) => "POST" "/payments/p/authorize/prepare";
        c.payments.authorize("p", "0x1") => "POST" "/payments/p/authorize", {"signed_transaction": "0x1"};
        c.payments.charge_prepare("p", None) => "POST" "/payments/p/charge/prepare";
        c.payments.charge("p", "0x1") => "POST" "/payments/p/charge", {"signed_transaction": "0x1"};
        c.payments.capture_prepare("p", "1.5", None) => "POST" "/payments/p/capture/prepare", {"amount": "1.5"};
        c.payments.capture("p", "0x1") => "POST" "/payments/p/capture", {"signed_transaction": "0x1"};
        c.payments.void_prepare("p", None) => "POST" "/payments/p/void/prepare";
        c.payments.void("p", "0x1") => "POST" "/payments/p/void", {"signed_transaction": "0x1"};
        c.payments.release_prepare("p", None, None) => "POST" "/payments/p/release/prepare";
        c.payments.release_prepare("p", Some("0xa"), None) => "POST" "/payments/p/release/prepare", {"from": "0xa"};
        c.payments.release("p", "0x1") => "POST" "/payments/p/release", {"signed_transaction": "0x1"};
        c.payments.refund_prepare("p", &refund, None) => "POST" "/payments/p/refund/prepare", {"amount": "1", "reason": "other"};
        c.payments.refund("p", "0x1") => "POST" "/payments/p/refund", {"signed_transaction": "0x1"};
        c.payments.dispute_prepare("p", Some("other"), None) => "POST" "/payments/p/dispute/prepare", {"reason": "other"};
        c.payments.dispute("p", "0x1") => "POST" "/payments/p/dispute", {"signed_transaction": "0x1"};
        c.payments.close_dispute_prepare("p", None, None) => "POST" "/payments/p/dispute/close/prepare";
        c.payments.close_dispute("p", "0x1") => "POST" "/payments/p/dispute/close", {"signed_transaction": "0x1"};

        c.payout_destinations.list(&PayoutDestinationFilters { include_deleted: Some(true), ..Default::default() }) => "GET" "/payout_destinations?include_deleted=true";
        c.payout_destinations.create(&destination) => "POST" "/payout_destinations", {"wallet_id": "", "chain_id": 0, "token": "", "address": "", "label": "a", "confirm_details": false, "no_minimum": true};
        c.payout_destinations.get("d") => "GET" "/payout_destinations/d";
        c.payout_destinations.update("d", &UpdatePayoutDestinationRequest { active: Some(false), ..Default::default() }) => "PATCH" "/payout_destinations/d", {"active": false};
        c.payout_destinations.delete("d") => "DELETE" "/payout_destinations/d";
        c.payout_destinations.reserves("d") => "GET" "/payout_destinations/d/reserves";
        c.payout_destinations.confirm("d") => "POST" "/payout_destinations/d/confirm", {};
        c.payout_destinations.events("d", &paging) => "GET" "/payout_destinations/d/events?page=2";
        c.payouts.list(&PayoutFilters { status: vec![PayoutStatus::Pending, PayoutStatus::Submitted], ..Default::default() }) => "GET" "/payouts?status=pending,submitted";
        c.payouts.get("o") => "GET" "/payouts/o";
        c.payouts.events("o", &paging) => "GET" "/payouts/o/events?page=2";
        c.payouts.prepare(&PreparePayoutRequest { destination_id: "d".into(), purpose: Some(PayoutPurpose::Proof), ..Default::default() }) => "POST" "/payouts/prepare", {"destination_id": "d", "purpose": "proof"};
        c.payouts.submit("o", "0x1") => "POST" "/payouts/o/submit", {"signed_transaction": "0x1"};
        c.payouts.resend("o") => "POST" "/payouts/o/resend", {};
        c.payouts.cancel("o") => "POST" "/payouts/o/cancel", {};
        c.payouts.submit_by_hash("o", "0x2") => "POST" "/payouts/o/submitted", {"transaction_hash": "0x2"};

        c.analytics.summary(&AnalyticsFilters { from: Some("2026-01-01".into()), mode: Some(PaymentMode::Charge), ..Default::default() }) => "GET" "/analytics/summary?from=2026-01-01&mode=charge";
        c.analytics.timeseries(AnalyticsInterval::Week, &Default::default()) => "GET" "/analytics/timeseries?interval=week";
        c.analytics.breakdown(AnalyticsDimension::Token, &Default::default()) => "GET" "/analytics/breakdown?by=token";
    }
}

#[tokio::test]
async fn idempotency_keys() {
    let (server, seen) = recorder().await;
    let p = client(&server.url()).payments;
    let key = Some("k");
    let _ = p.create(&Default::default(), key).await;
    let _ = p.prepare("p", "void", &Default::default(), key).await;
    let _ = p.authorize_prepare("p", key).await;
    let _ = p.charge_prepare("p", key).await;
    let _ = p.capture_prepare("p", "1", key).await;
    let _ = p.void_prepare("p", key).await;
    let _ = p.refund_prepare("p", &Default::default(), key).await;
    let _ = p.release_prepare("p", None, key).await;
    let _ = p.dispute_prepare("p", None, key).await;
    let _ = p.close_dispute_prepare("p", None, key).await;
    let _ = p.void_prepare("p", None).await;
    let seen = seen.lock().unwrap();
    let keys: Vec<_> = seen.iter().map(|request| request.3.as_deref()).collect();
    assert_eq!(keys, [&[key; 10][..], &[None]].concat());
}

#[tokio::test]
async fn an_empty_id_never_becomes_the_list_route() {
    let (server, seen) = recorder().await;
    let p = client(&server.url()).payments;
    let empty = p.get("").await.unwrap_err();
    let dots = p.submit("p", "..", "0x").await.unwrap_err();
    assert!(matches!(empty, Rail0Error::InvalidInput(_)));
    assert!(matches!(dots, Rail0Error::InvalidInput(_)));
    assert!(seen.lock().unwrap().is_empty());
}
