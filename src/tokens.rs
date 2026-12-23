use std::sync::Arc;

use crate::error::Result;
use crate::http::HttpClient;
use crate::path::with_query;
use crate::requests::TokenFilters;
use crate::types::Token;

#[derive(Clone)]
pub struct TokensClient(pub(crate) Arc<HttpClient>);

impl TokensClient {
    /// The gateway's tokens, RETIRED ones included: old payments still refer to them.
    ///
    /// Filter by `active` to offer only what a new payment can use.
    pub async fn list(&self, filters: &TokenFilters) -> Result<Vec<Token>> {
        self.0.get(&with_query("/tokens", filters)?).await
    }
}
