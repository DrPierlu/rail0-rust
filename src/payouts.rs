use std::sync::Arc;

use serde_json::json;

use crate::crypto::PrivateKey;
use crate::error::{Rail0Error, Result};
use crate::http::HttpClient;
use crate::path::path;
use crate::requests::{Page, Paging, PayoutFilters, PreparePayoutRequest};
use crate::signing::sign_payout_transaction;
use crate::tx_verify::{verify_payout_transaction, PayoutChecks};
use crate::types::{Payout, PayoutEvent, PayoutPurpose};

/// Transfers from the account's wallets to its payout destinations.
///
/// The gateway builds the transfer and the merchant's wallet signs it: use `prepare_and_submit`, or
/// broadcast it from the wallet and report it with `submit_by_hash`. One pending payout per
/// destination: once signed it is resent, never prepared again (409 `payout_already_signed`).
#[derive(Clone)]
pub struct PayoutsClient(pub(crate) Arc<HttpClient>);

impl PayoutsClient {
    /// Newest first.
    pub async fn list(&self, filters: &PayoutFilters) -> Result<Page<Payout>> {
        self.0.list("/payouts", filters).await
    }

    pub async fn get(&self, id: &str) -> Result<Payout> {
        self.0.get(&path("/payouts/{}", &[id])?).await
    }

    /// The audit trail, newest first.
    pub async fn events(&self, id: &str, paging: &Paging) -> Result<Page<PayoutEvent>> {
        let route = path("/payouts/{}/events", &[id])?;
        self.0.list(route, paging).await
    }

    /// Builds the unsigned transfer. Sign it with
    /// [`sign_payout_transaction`](crate::sign_payout_transaction).
    pub async fn prepare(&self, params: &PreparePayoutRequest) -> Result<Payout> {
        self.0.post("/payouts/prepare", params).await
    }

    /// Hands over the signed transfer. After a 502 it is stored but not sent: `resend`.
    pub async fn submit(&self, id: &str, signed_transaction: &str) -> Result<Payout> {
        let route = path("/payouts/{}/submit", &[id])?;
        let body = json!({"signed_transaction": signed_transaction});
        self.0.post(&route, &body).await
    }

    /// Broadcasts the stored transfer again. Same bytes, so it cannot pay twice.
    pub async fn resend(&self, id: &str) -> Result<Payout> {
        let route = path("/payouts/{}/resend", &[id])?;
        self.0.post(&route, &json!({})).await
    }

    /// Cancels a pending payout that is not signed yet.
    pub async fn cancel(&self, id: &str) -> Result<Payout> {
        let route = path("/payouts/{}/cancel", &[id])?;
        self.0.post(&route, &json!({})).await
    }

    /// Reports a transfer the wallet broadcast itself.
    pub async fn submit_by_hash(&self, id: &str, transaction_hash: &str) -> Result<Payout> {
        let route = path("/payouts/{}/submitted", &[id])?;
        let body = json!({"transaction_hash": transaction_hash});
        self.0.post(&route, &body).await
    }

    /// Checks, signs and submits a prepared payout.
    ///
    /// `checks` is what the transfer is held to, before the key touches it.
    pub async fn sign_and_submit(
        &self,
        payout: &Payout,
        key: &PrivateKey,
        checks: &PayoutChecks<'_>,
    ) -> Result<Payout> {
        let signed = sign_payout_transaction(key, payout, checks)?;
        self.submit(&payout.id, &signed)
            .await
            .map_err(|err| Rail0Error::PayoutSubmit {
                payout_id: payout.id.clone(),
                source: Box::new(err),
            })
    }

    /// Prepares, checks, signs and submits a payout.
    ///
    /// It is held to `params` (the destination, the purpose and a decimal `amount`, which needs
    /// `checks.decimals` from your own records) and to `checks`. For `"all"` or a proof the gateway
    /// decides the amount: cap it with `checks.max_amount`. Pass `checks.destination` to check the
    /// chain, the token and the address too.
    ///
    /// Fails with [`Rail0Error::PayoutSubmit`] when the submit does: the transfer may be on its
    /// way, so look at that payout before sending another one.
    pub async fn prepare_and_submit(
        &self,
        params: &PreparePayoutRequest,
        key: &PrivateKey,
        checks: &PayoutChecks<'_>,
    ) -> Result<Payout> {
        let payout = self.prepare(params).await?;
        if payout.destination_id != params.destination_id {
            return Err(Rail0Error::RefusedToSign(format!(
                "the gateway prepared a payout to destination {}, not {}",
                payout.destination_id, params.destination_id
            )));
        }
        let purpose = params.purpose.as_ref().unwrap_or(&PayoutPurpose::Payout);
        if payout.purpose != *purpose {
            return Err(Rail0Error::RefusedToSign(format!(
                "the gateway prepared a {}, not a {purpose}",
                payout.purpose
            )));
        }
        let asked = PayoutChecks {
            amount: params.amount.as_deref(),
            ..*checks
        };
        verify_payout_transaction(&payout, &asked, Some(&key.address()))?;
        self.sign_and_submit(&payout, key, checks).await
    }
}
