use std::sync::Arc;

use crate::error::Result;
use crate::http::HttpClient;
use crate::requests::{EventFilters, Page};
use crate::types::Event;

/// The account's events as a feed to POLL, whether or not a webhook subscribes to them.
#[derive(Clone)]
pub struct EventsClient(pub(crate) Arc<HttpClient>);

impl EventsClient {
    /// A page of events, OLDEST FIRST, starting right after the event `after`.
    ///
    /// Keep the `id` of the last event handled and pass it as `after`. While the page has a
    /// `next_cursor`, more are waiting. Events are kept 30 days, and carry the same `id` as their
    /// webhook deliveries.
    pub async fn list(&self, filters: &EventFilters) -> Result<Page<Event>> {
        self.0.list("/events", filters).await
    }
}
