use std::sync::Arc;

use reqwest::Method;
use serde_json::json;

use crate::error::{invalid, Result};
use crate::http::HttpClient;
use crate::path::path;
use crate::requests::{
    CreatePayoutDestinationRequest, Page, Paging, PayoutDestinationFilters,
    UpdatePayoutDestinationRequest,
};
use crate::types::{PayoutDestination, PayoutEvent, PayoutReserves};

pub const PAYOUT_DETAILS_CONFIRMATION_VERSION: &str = "details_v1";
/// What `confirm_details: true` records. Show it, and send the flag once the merchant agreed.
pub const PAYOUT_DETAILS_CONFIRMATION: &str =
    "I have checked the address, network, token and minimum deposit on the venue's deposit page \
     and confirm they are correct. Funds sent to a wrong address or network, or below the venue's \
     minimum, may be permanently lost and cannot be recovered by rail0.";

/// Refuses locally what the gateway would, so that the SDK never picks for the merchant.
fn check(label: Option<&str>, min_amount: Option<&str>, no_minimum: bool) -> Result<()> {
    let blank = |text: Option<&str>| text.is_some_and(|t| t.trim().is_empty());
    if blank(label) {
        return invalid("label required: name the destination (unique per account)");
    }
    if blank(min_amount) {
        return invalid("min_amount may not be blank: send no_minimum when there is none");
    }
    if min_amount.is_some() && no_minimum {
        return invalid("send either min_amount or no_minimum, not both");
    }
    Ok(())
}

/// The deposit addresses the account cashes out to, each for ONE chain and ONE token.
///
/// `create` it, send it a proof (`payouts.prepare` with [`PayoutPurpose::Proof`]), and `confirm` it
/// once the venue credited the proof. Until then it takes no other payout.
///
/// [`PayoutPurpose::Proof`]: crate::PayoutPurpose::Proof
#[derive(Clone)]
pub struct PayoutDestinationsClient(pub(crate) Arc<HttpClient>);

impl PayoutDestinationsClient {
    pub async fn list(
        &self,
        filters: &PayoutDestinationFilters,
    ) -> Result<Page<PayoutDestination>> {
        self.0.list("/payout_destinations", filters).await
    }

    /// Registers a destination for the session's own wallet. One per token and chain (409).
    pub async fn create(
        &self,
        params: &CreatePayoutDestinationRequest,
    ) -> Result<PayoutDestination> {
        let minimum = params.min_amount.as_deref();
        check(Some(&params.label), minimum, params.no_minimum)?;
        if minimum.is_none() && !params.no_minimum {
            return invalid(
                "state the venue's deposit minimum: min_amount (base units), \
                 or no_minimum when it has none",
            );
        }
        self.0.post("/payout_destinations", params).await
    }

    pub async fn get(&self, id: &str) -> Result<PayoutDestination> {
        self.0.get(&path("/payout_destinations/{}", &[id])?).await
    }

    /// Changes the label, the minimum or `active`.
    ///
    /// A new minimum needs `confirm_details`, and above the proof's amount it takes the
    /// verification away.
    pub async fn update(
        &self,
        id: &str,
        params: &UpdatePayoutDestinationRequest,
    ) -> Result<PayoutDestination> {
        check(
            params.label.as_deref(),
            params.min_amount.as_deref(),
            params.no_minimum,
        )?;
        let route = path("/payout_destinations/{}", &[id])?;
        self.0.patch(&route, params).await
    }

    /// Removes it from the lists. Its payouts and events stay readable.
    pub async fn delete(&self, id: &str) -> Result<PayoutDestination> {
        let route = path("/payout_destinations/{}", &[id])?;
        self.0.call(Method::DELETE, &route, None, None).await
    }

    /// What a payout would keep back in the wallet now, and what is `available`.
    pub async fn reserves(&self, id: &str) -> Result<PayoutReserves> {
        let route = path("/payout_destinations/{}/reserves", &[id])?;
        self.0.get(&route).await
    }

    /// States that the VENUE credited the proof: check there, not on chain.
    pub async fn confirm(&self, id: &str) -> Result<PayoutDestination> {
        let route = path("/payout_destinations/{}/confirm", &[id])?;
        self.0.post(&route, &json!({})).await
    }

    /// The audit trail of the destination and its payouts, newest first.
    pub async fn events(&self, id: &str, paging: &Paging) -> Result<Page<PayoutEvent>> {
        let route = path("/payout_destinations/{}/events", &[id])?;
        self.0.list(route, paging).await
    }
}
