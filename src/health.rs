use std::sync::Arc;

use crate::error::Result;
use crate::http::HttpClient;
use crate::types::Health;

#[derive(Clone)]
pub struct HealthClient(pub(crate) Arc<HttpClient>);

impl HealthClient {
    /// Whether the gateway is up, and its database, chain and contract counts.
    pub async fn get(&self) -> Result<Health> {
        self.0.get("/health").await
    }
}
