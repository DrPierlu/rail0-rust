use std::sync::Arc;

use crate::error::Result;
use crate::http::HttpClient;
use crate::requests::{DisputeFilters, Page};
use crate::types::Dispute;

/// Every dispute of the caller's payments. One payment's own: `payments.disputes`.
#[derive(Clone)]
pub struct DisputesClient(pub(crate) Arc<HttpClient>);

impl DisputesClient {
    /// Open and closed disputes, each with its `payment` embedded.
    pub async fn list(&self, filters: &DisputeFilters) -> Result<Page<Dispute>> {
        self.0.list("/disputes", filters).await
    }
}
