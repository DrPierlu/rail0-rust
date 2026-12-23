//! Merchant analytics. The gateway's OpenAPI leaves these answers untyped: the types are here.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::http::HttpClient;
use crate::path::with_query;
use crate::types::{PaymentMode, PaymentStatus};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalyticsInterval {
    #[default]
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalyticsDimension {
    Token,
    Chain,
    Mode,
    Status,
    Operation,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AnalyticsFilters {
    pub mode: Option<PaymentMode>,
    pub status: Option<PaymentStatus>,
    /// Token address. With `chain_id`, it scopes the volume to one token.
    pub token: Option<String>,
    pub chain_id: Option<u64>,
    /// Payments created at or after this ISO-8601 time.
    pub from: Option<String>,
    /// Payments created at or before this ISO-8601 time.
    pub to: Option<String>,
    /// One of the account's own wallets.
    pub payee: Option<String>,
}

/// Volume of one token on one chain, in base units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsVolume {
    pub chain_id: Option<u64>,
    pub chain_name: Option<String>,
    pub token: String,
    pub symbol: Option<String>,
    pub decimals: Option<u32>,
    pub orders: u64,
    /// Authorized or charged.
    pub gross: String,
    /// Held by the payee, net of refunds.
    pub settled: String,
    /// Neither captured nor returned yet.
    pub escrowed: String,
    pub captured: String,
    pub refunded: String,
}

/// Gas the merchant's transactions cost on ONE chain, in its native token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsGas {
    /// The payment status or the operation, in `gas_by_status` and `gas_by_operation`.
    pub key: Option<String>,
    pub chain_id: Option<u64>,
    pub chain_name: Option<String>,
    pub symbol: Option<String>,
    pub decimals: Option<u32>,
    pub orders: Option<u64>,
    pub spent: String,
    /// Burned by transactions that reverted.
    pub wasted: String,
    pub confirmed: u64,
    pub failed: u64,
    pub confirmation_secs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsFailure {
    pub code: String,
    pub transactions: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsSummary {
    pub orders: u64,
    pub disputed: u64,
    pub refund_rate: f64,
    pub dispute_rate: f64,
    /// Per TRANSACTION, not per payment.
    pub failed_rate: f64,
    pub by_status: BTreeMap<String, u64>,
    pub failures: Vec<AnalyticsFailure>,
    pub volume: Vec<AnalyticsVolume>,
    pub gas: Vec<AnalyticsGas>,
    pub gas_by_status: Vec<AnalyticsGas>,
    pub gas_by_operation: Vec<AnalyticsGas>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsBucket {
    pub bucket: String,
    pub orders: u64,
    /// Only when one token on one chain is filtered.
    pub volume: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsRow {
    /// A string, or a number for a chain.
    pub key: serde_json::Value,
    pub orders: u64,
    pub token: Option<String>,
    pub chain_id: Option<u64>,
    pub decimals: Option<u32>,
    pub volume: Option<String>,
    /// `Operation` rows only: how many times it ran.
    pub transactions: Option<u64>,
}

#[derive(Serialize)]
struct Query<'a> {
    #[serde(flatten)]
    filters: &'a AnalyticsFilters,
    interval: Option<AnalyticsInterval>,
    by: Option<AnalyticsDimension>,
}

/// The account's own sales, as payee. An account-less session is refused (403).
#[derive(Clone)]
pub struct AnalyticsClient(pub(crate) Arc<HttpClient>);

impl AnalyticsClient {
    /// Counts, rates, volume per token and gas per chain.
    pub async fn summary(&self, filters: &AnalyticsFilters) -> Result<AnalyticsSummary> {
        self.0
            .get(&with_query("/analytics/summary", filters)?)
            .await
    }

    /// Payments per time bucket, oldest first.
    pub async fn timeseries(
        &self,
        interval: AnalyticsInterval,
        filters: &AnalyticsFilters,
    ) -> Result<Vec<AnalyticsBucket>> {
        let query = Query {
            filters,
            interval: Some(interval),
            by: None,
        };
        self.0
            .get(&with_query("/analytics/timeseries", &query)?)
            .await
    }

    /// Payments per value of a dimension.
    pub async fn breakdown(
        &self,
        by: AnalyticsDimension,
        filters: &AnalyticsFilters,
    ) -> Result<Vec<AnalyticsRow>> {
        let query = Query {
            filters,
            interval: None,
            by: Some(by),
        };
        self.0
            .get(&with_query("/analytics/breakdown", &query)?)
            .await
    }
}
