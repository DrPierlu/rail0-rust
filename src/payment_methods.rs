use std::sync::Arc;

use serde_json::json;

use crate::error::Result;
use crate::http::HttpClient;
use crate::path::with_query;
use crate::types::PaymentMethodWallet;

/// What a merchant accepts, as a buyer sees it. No session needed.
///
/// Both calls return active wallets, each with its active `tokens`. Pay by the wallet's `address`
/// (the `payee`) and the token's `chain_id` and `address`.
#[derive(Clone)]
pub struct PaymentMethodsClient(pub(crate) Arc<HttpClient>);

impl PaymentMethodsClient {
    /// All the wallets of an account.
    pub async fn by_account(&self, account_id: &str) -> Result<Vec<PaymentMethodWallet>> {
        let route = with_query("/payment_methods", &json!({"account_id": account_id}))?;
        self.0.get(&route).await
    }

    /// One wallet.
    pub async fn by_address(&self, address: &str) -> Result<Vec<PaymentMethodWallet>> {
        let route = with_query("/payment_methods", &json!({"address": address}))?;
        self.0.get(&route).await
    }
}
