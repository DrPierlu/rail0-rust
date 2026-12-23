use std::sync::Arc;

use reqwest::Method;
use serde_json::json;

use crate::error::Result;
use crate::http::HttpClient;
use crate::path::path;
use crate::requests::{
    CreateWebhookRequest, EventCallbackFilters, Page, UpdateWebhookRequest, WebhookFilters,
};
use crate::types::{EventCallback, Webhook, WebhookTestResult, WebhookWithSecret};

/// The account's webhooks. Check a delivery with
/// [`verify_webhook_signature`](crate::verify_webhook_signature).
#[derive(Clone)]
pub struct WebhooksClient(pub(crate) Arc<HttpClient>);

impl WebhooksClient {
    pub async fn list(&self, filters: &WebhookFilters) -> Result<Page<Webhook>> {
        self.0.list("/webhooks", filters).await
    }

    /// The `shared_secret` is shown only here and by `rotate_secret`.
    pub async fn create(&self, params: &CreateWebhookRequest) -> Result<WebhookWithSecret> {
        self.0.post("/webhooks", params).await
    }

    pub async fn get(&self, id: &str) -> Result<Webhook> {
        self.0.get(&path("/webhooks/{}", &[id])?).await
    }

    pub async fn update(&self, id: &str, params: &UpdateWebhookRequest) -> Result<Webhook> {
        self.0.patch(&path("/webhooks/{}", &[id])?, params).await
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        let route = path("/webhooks/{}", &[id])?;
        self.0.run(Method::DELETE, &route, None).await
    }

    /// Undoes `disable`. An open circuit stays open: see `reset_circuit`.
    pub async fn enable(&self, id: &str) -> Result<Webhook> {
        let route = path("/webhooks/{}/enable", &[id])?;
        self.0.call(Method::PUT, &route, None, None).await
    }

    pub async fn disable(&self, id: &str) -> Result<Webhook> {
        let route = path("/webhooks/{}/disable", &[id])?;
        self.0.call(Method::PUT, &route, None, None).await
    }

    /// Issues a new secret. For a while deliveries are signed with the old one too, in
    /// `X-Rail0-Signature-Previous`.
    pub async fn rotate_secret(&self, id: &str) -> Result<WebhookWithSecret> {
        let route = path("/webhooks/{}/rotate_secret", &[id])?;
        self.0.call(Method::PUT, &route, None, None).await
    }

    /// Closes the circuit breaker and enables the webhook.
    pub async fn reset_circuit(&self, id: &str) -> Result<Webhook> {
        let route = path("/webhooks/{}/reset_circuit", &[id])?;
        self.0.call(Method::PUT, &route, None, None).await
    }

    /// Sends a test event now. A refusal by your endpoint is not an error: read `delivered`.
    pub async fn test(&self, id: &str) -> Result<WebhookTestResult> {
        let route = path("/webhooks/{}/test", &[id])?;
        self.0.post(&route, &json!({})).await
    }

    /// The delivery attempts.
    pub async fn event_callbacks(
        &self,
        id: &str,
        filters: &EventCallbackFilters,
    ) -> Result<Page<EventCallback>> {
        let route = path("/webhooks/{}/event_callbacks", &[id])?;
        self.0.list(route, filters).await
    }

    /// Queues one recorded delivery again, same payload and same event `id`.
    ///
    /// A disabled webhook or an open circuit drops it silently: call `reset_circuit` first.
    pub async fn redeliver(&self, id: &str, callback_id: &str) -> Result<()> {
        let route = path(
            "/webhooks/{}/event_callbacks/{}/redeliver",
            &[id, callback_id],
        )?;
        self.0.run(Method::POST, &route, Some(json!({}))).await
    }
}
