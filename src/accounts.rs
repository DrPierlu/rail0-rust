use std::sync::Arc;

use crate::error::Result;
use crate::http::HttpClient;
use crate::path::path;
use crate::requests::UpdateAccountRequest;
use crate::types::Account;

/// The merchant's own account. Another account's id is 403 `not_your_account`.
#[derive(Clone)]
pub struct AccountsClient(pub(crate) Arc<HttpClient>);

impl AccountsClient {
    pub async fn get(&self, account_id: &str) -> Result<Account> {
        self.0.get(&path("/accounts/{}", &[account_id])?).await
    }

    /// Changes at least one field. A name or an email already in use is a 409.
    pub async fn update(&self, account_id: &str, params: &UpdateAccountRequest) -> Result<Account> {
        let route = path("/accounts/{}", &[account_id])?;
        self.0.patch(&route, params).await
    }
}
