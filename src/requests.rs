use serde::Serialize;
use serde_json::{Map, Value};

use crate::types::{
    CircuitState, DisputeStatus, EmailNotificationTopic, EventCallbackStatus, PaymentMode,
    PaymentStatus, PayoutDestinationStatus, PayoutPurpose, PayoutStatus, TransactionOperation,
    TransactionStatus, WebhookTopic,
};

fn is_false(value: &bool) -> bool {
    !value
}

// ── Request bodies ───────────────────────────────────────────────────

/// Body of `payments.create`. Everything up to `payee` is required.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CreatePaymentRequest {
    pub chain_id: u64,
    pub mode: PaymentMode,
    /// Human decimal, e.g. `"10.50"`: the gateway converts it to base units.
    pub amount: String,
    /// Token address.
    pub token: String,
    pub payer: String,
    pub payee: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    /// The payment's id in the merchant's own system, at most 128 characters. Not unique.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The system the reference comes from: a lowercase slug. Needs a reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_origin: Option<String>,
}

/// Body of `payments.update`: at least one field. `Some("")` clears it. Off-chain only: no money
/// moves.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UpdatePaymentRequest {
    /// At most 255 characters. Either party.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// At most 2000 characters. The payee's own: the payer never sees it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merchant_note: Option<String>,
    /// Payee only. Clearing it clears its origin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_origin: Option<String>,
}

/// Body of a prepare.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PrepareRequest {
    /// Human decimal. Capture and refund.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    /// Refund, phase 2: see [`sign_refund`](crate::sign_refund).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Release: who will send it, the payer or the payee. By default, the caller.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Refund: a [`RefundReason`](crate::RefundReason), stored by phase 2, so send it there.
    /// Dispute: a code of the dispute-reason dictionary, or its bytes32.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Refund, phase 2: at most 255 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Body of `accounts.update`: at least one field.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UpdateAccountRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// `false`: the account's own transactions tip the chain's minimum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority_tip: Option<bool>,
    /// Capture window of NEW payments, in seconds. `Some(None)`: back to the gateway default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorization_ttl: Option<Option<u64>>,
    /// Refund and dispute window of NEW payments, in seconds. `Some(None)`: the gateway default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refund_ttl: Option<Option<u64>>,
    /// The topics emailed. An empty list: no mail. `Some(None)`: the default set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_notifications: Option<Option<Vec<EmailNotificationTopic>>>,
}

/// Body of `wallets.create`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CreateWalletRequest {
    pub address: String,
    /// The signed EIP-4361 message: see `auth.prove_address`.
    pub message: String,
    pub signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UpdateWalletRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

/// Body of `wallets.add_token`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AddWalletTokenRequest {
    pub chain_id: u64,
    /// Token address.
    pub token: String,
    /// At most one default per wallet: setting it clears the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CreateWebhookRequest {
    pub name: String,
    pub callback_url: String,
    /// Two webhooks with the same `callback_url` may not share a topic (409).
    pub topics: Vec<WebhookTopic>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UpdateWebhookRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub callback_url: Option<String>,
    /// REPLACES the set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topics: Option<Vec<WebhookTopic>>,
}

/// A deposit address at a venue, for ONE chain and ONE token.
///
/// State the venue's minimum: exactly one of `min_amount` and `no_minimum`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CreatePayoutDestinationRequest {
    /// The wallet (uuid or address) that pays it. Must be the session's own.
    pub wallet_id: String,
    pub chain_id: u64,
    /// Token address.
    pub token: String,
    pub address: String,
    /// Unique in the account, case-insensitive.
    pub label: String,
    /// The merchant's statement of
    /// [`PAYOUT_DETAILS_CONFIRMATION`](crate::PAYOUT_DETAILS_CONFIRMATION). Never set it for them.
    pub confirm_details: bool,
    /// The venue's minimum deposit, in base units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_amount: Option<String>,
    /// The merchant states that the venue has no minimum.
    #[serde(skip_serializing_if = "is_false")]
    pub no_minimum: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UpdatePayoutDestinationRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    /// In base units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_amount: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub no_minimum: bool,
    /// Required, and true, with a change of `min_amount` or `no_minimum`.
    #[serde(skip_serializing_if = "is_false")]
    pub confirm_details: bool,
}

/// Body of `payouts.prepare`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PreparePayoutRequest {
    pub destination_id: String,
    /// `Proof`: the small transfer that verifies a destination. Default: `Payout`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<PayoutPurpose>,
    /// Human decimal, or `"all"`: the balance minus the reserves. Not with a proof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    /// Default true. `false` moves the money kept for refunds too: a refund may then fail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_refund_reserve: Option<bool>,
    /// Default true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_gas_reserve: Option<bool>,
}

// ── List filters ─────────────────────────────────────────────────────

/// Filters of `payments.list`. Amounts are in base units, times ISO-8601.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PaymentFilters {
    /// Several match any of them.
    pub status: Vec<PaymentStatus>,
    pub mode: Option<PaymentMode>,
    pub payer: Option<String>,
    pub payee: Option<String>,
    pub token: Option<String>,
    pub chain_id: Option<u64>,
    pub disputed: Option<bool>,
    pub min_amount: Option<String>,
    pub max_amount: Option<String>,
    pub created_from: Option<String>,
    pub created_to: Option<String>,
    pub rail0_id: Option<String>,
    pub reference: Option<String>,
    pub reference_origin: Option<String>,
    pub operation: Option<TransactionOperation>,
    /// `"mine"` or `"all"`. `"all"`, `account_id`, `has_error` and `expiring_within` are for
    /// operators.
    pub scope: Option<String>,
    pub account_id: Option<String>,
    pub has_error: Option<bool>,
    /// Seconds.
    pub expiring_within: Option<u64>,
    /// Cursor paging: `Some("")` to start, then the page's `next_cursor`. Not with `page` (422
    /// `invalid_cursor`).
    pub after: Option<String>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `payments.transactions`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TransactionFilters {
    pub operation: Option<TransactionOperation>,
    /// Several match any of them.
    pub status: Vec<TransactionStatus>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `disputes.list` and `payments.disputes`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DisputeFilters {
    pub status: Option<DisputeStatus>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `wallets.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WalletFilters {
    pub chain_id: Option<u64>,
    pub token_symbol: Option<String>,
    pub active: Option<bool>,
    /// Filters the nested tokens, not the wallets.
    pub default: Option<bool>,
    /// Filters the nested tokens, not the wallets.
    pub token_active: Option<bool>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `wallets.balances`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BalanceFilters {
    pub chain_id: Option<u64>,
    pub token_symbol: Option<String>,
}

/// Filters of `webhooks.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WebhookFilters {
    /// The webhooks that INCLUDE it.
    pub topic: Option<WebhookTopic>,
    pub active: Option<bool>,
    pub circuit_state: Option<CircuitState>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `webhooks.event_callbacks`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EventCallbackFilters {
    pub status: Option<EventCallbackStatus>,
    pub topic: Option<WebhookTopic>,
    pub payment_id: Option<String>,
    pub response_code: Option<String>,
    /// ISO-8601, as `until`.
    pub since: Option<String>,
    pub until: Option<String>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `events.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EventFilters {
    /// The id of the last event handled.
    pub after: Option<String>,
    /// ISO-8601. For a first call that does not want the backlog.
    pub since: Option<String>,
    /// Several match any of them.
    pub topic: Vec<WebhookTopic>,
    pub per_page: Option<u64>,
}

/// Filters of `payout_destinations.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PayoutDestinationFilters {
    pub wallet_id: Option<String>,
    pub status: Option<PayoutDestinationStatus>,
    pub include_deleted: Option<bool>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `payouts.list`. Pages by number or by cursor, as [`PaymentFilters`].
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PayoutFilters {
    pub destination_id: Option<String>,
    pub wallet_id: Option<String>,
    /// Several match any of them.
    pub status: Vec<PayoutStatus>,
    pub purpose: Option<PayoutPurpose>,
    pub created_from: Option<String>,
    pub created_to: Option<String>,
    pub after: Option<String>,
    pub sort: Option<String>,
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Page number and size, for the lists without filters.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Paging {
    pub page: Option<u64>,
    pub per_page: Option<u64>,
}

/// Filters of `chains.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ChainFilters {
    /// `"testnet"` or `"mainnet"`.
    pub network_type: Option<String>,
    pub symbol: Option<String>,
}

/// Filters of `tokens.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TokenFilters {
    pub chain_id: Option<u64>,
    pub symbol: Option<String>,
    /// `Some(true)`: only what a new payment can use.
    pub active: Option<bool>,
}

// ── Pagination ───────────────────────────────────────────────────────

/// One page of a list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub meta: PageMeta,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageMeta {
    pub page: u64,
    pub per_page: u64,
    /// Items in the collection. On a cursor page, only the items of the page.
    pub total: u64,
    pub total_pages: u64,
    pub links: PageLinks,
    /// Cursor paging: pass it back as `after`. `None` on the last page.
    pub next_cursor: Option<String>,
}

/// Relative to the requested URL. All `None` on an empty collection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageLinks {
    pub first: Option<String>,
    pub prev: Option<String>,
    pub next: Option<String>,
    pub last: Option<String>,
}
