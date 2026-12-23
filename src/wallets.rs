use std::sync::Arc;

use reqwest::Method;

use crate::error::Result;
use crate::http::HttpClient;
use crate::path::{path, with_query};
use crate::requests::{
    AddWalletTokenRequest, BalanceFilters, CreateWalletRequest, Page, UpdateWalletRequest,
    WalletFilters,
};
use crate::types::{Wallet, WalletBalances, WalletTokenHolding, WalletWithTokens};

/// An account's wallets, and the tokens each accepts.
///
/// Reads cover the whole account. A session writes only to the wallet it signed in with (403
/// `not_your_wallet`).
///
/// `token_id` is the TOKEN's id, as in [`WalletTokenHolding`], not the holding's.
#[derive(Clone)]
pub struct WalletsClient(pub(crate) Arc<HttpClient>);

impl WalletsClient {
    pub async fn list(
        &self,
        account_id: &str,
        filters: &WalletFilters,
    ) -> Result<Page<WalletWithTokens>> {
        let route = path("/accounts/{}/wallets", &[account_id])?;
        self.0.list(route, filters).await
    }

    pub async fn get(&self, account_id: &str, id_or_address: &str) -> Result<Wallet> {
        let route = path("/accounts/{}/wallets/{}", &[account_id, id_or_address])?;
        self.0.get(&route).await
    }

    /// Adds a wallet, with a proof from `auth.prove_address`.
    ///
    /// CURRENTLY UNAVAILABLE: the gateway answers 403 `wallet_add_unavailable` to everyone.
    pub async fn create(&self, account_id: &str, params: &CreateWalletRequest) -> Result<Wallet> {
        let route = path("/accounts/{}/wallets", &[account_id])?;
        self.0.post(&route, params).await
    }

    /// Changes the label or `active`.
    ///
    /// The only active wallet cannot be switched off (422 `last_active_wallet`). A deactivated
    /// wallet's own session may switch it back on, unless an operator switched it off (403
    /// `wallet_deactivated_by_operator`).
    pub async fn update(
        &self,
        account_id: &str,
        id: &str,
        params: &UpdateWalletRequest,
    ) -> Result<Wallet> {
        let route = path("/accounts/{}/wallets/{}", &[account_id, id])?;
        self.0.patch(&route, params).await
    }

    /// Deactivates a wallet, as `update` with `active: false`.
    pub async fn delete(&self, account_id: &str, id: &str) -> Result<()> {
        let route = path("/accounts/{}/wallets/{}", &[account_id, id])?;
        self.0.run(Method::DELETE, &route, None).await
    }

    /// The live on-chain balances.
    pub async fn balances(
        &self,
        account_id: &str,
        id: &str,
        filters: &BalanceFilters,
    ) -> Result<WalletBalances> {
        let route = path("/accounts/{}/wallets/{}/balances", &[account_id, id])?;
        self.0.get(&with_query(route, filters)?).await
    }

    /// Accepts a token. A disabled one is switched back on. Without any token a wallet cannot be
    /// paid (422 `unsupported_payment_method`).
    pub async fn add_token(
        &self,
        account_id: &str,
        id: &str,
        params: &AddWalletTokenRequest,
    ) -> Result<WalletTokenHolding> {
        let route = path("/accounts/{}/wallets/{}/tokens", &[account_id, id])?;
        self.0.post(&route, params).await
    }

    /// Stops accepting a token. The default one goes last (422 `default_payment_method`).
    pub async fn remove_token(&self, account_id: &str, id: &str, token_id: &str) -> Result<()> {
        let route = path(
            "/accounts/{}/wallets/{}/tokens/{}",
            &[account_id, id, token_id],
        )?;
        self.0.run(Method::DELETE, &route, None).await
    }

    /// Switches an EXISTING token back on. 404 when there is none: use `add_token`.
    pub async fn enable_token(
        &self,
        account_id: &str,
        id: &str,
        token_id: &str,
    ) -> Result<WalletTokenHolding> {
        let route = path(
            "/accounts/{}/wallets/{}/tokens/{}/enable",
            &[account_id, id, token_id],
        )?;
        self.0.call(Method::PATCH, &route, None, None).await
    }

    /// As `remove_token`, returning the holding.
    pub async fn disable_token(
        &self,
        account_id: &str,
        id: &str,
        token_id: &str,
    ) -> Result<WalletTokenHolding> {
        let route = path(
            "/accounts/{}/wallets/{}/tokens/{}/disable",
            &[account_id, id, token_id],
        )?;
        self.0.call(Method::PATCH, &route, None, None).await
    }
}
