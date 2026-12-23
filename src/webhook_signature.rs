//! Verification of the signature the gateway puts on every webhook delivery.
//!
//! A delivery carries `X-Rail0-Topic`, `X-Rail0-Timestamp` (unix seconds) and `X-Rail0-Signature`:
//! the hex HMAC-SHA256 of `"{timestamp}.{body}"` under the webhook's `shared_secret`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use sha2::Sha256;

pub const WEBHOOK_TOPIC_HEADER: &str = "X-Rail0-Topic";
pub const WEBHOOK_TIMESTAMP_HEADER: &str = "X-Rail0-Timestamp";
pub const WEBHOOK_SIGNATURE_HEADER: &str = "X-Rail0-Signature";
/// Only for a while after `webhooks.rotate_secret`: the same digest under the replaced secret.
/// Check it when the main header fails under the secret you deployed.
pub const WEBHOOK_SIGNATURE_PREVIOUS_HEADER: &str = "X-Rail0-Signature-Previous";

/// Accepted clock skew, in either direction. Same as the gateway's.
pub const WEBHOOK_TOLERANCE: Duration = Duration::from_secs(300);

/// Whether a delivery is authentic and fresh. Answer 401 when it is not.
///
/// A stale timestamp fails even with a good digest, otherwise a captured delivery could be
/// replayed forever.
///
/// - `body`: the RAW request body, as received. Verify before parsing: a re-serialized object has
///   another digest.
/// - `signature`: the `X-Rail0-Signature` header.
/// - `timestamp`: the `X-Rail0-Timestamp` header.
/// - `secret`: the webhook's `shared_secret`.
pub fn verify_webhook_signature(
    body: &[u8],
    signature: Option<&str>,
    timestamp: Option<&str>,
    secret: &str,
) -> bool {
    let now = SystemTime::now();
    verify_webhook_signature_at(body, signature, timestamp, secret, WEBHOOK_TOLERANCE, now)
}

/// [`verify_webhook_signature`] with another tolerance or clock.
pub fn verify_webhook_signature_at(
    body: &[u8],
    signature: Option<&str>,
    timestamp: Option<&str>,
    secret: &str,
    tolerance: Duration,
    now: SystemTime,
) -> bool {
    let (Some(signature), Some(timestamp)) = (signature, timestamp) else {
        return false;
    };
    // With a blank secret anyone can compute the digest.
    if secret.is_empty() {
        return false;
    }
    let Ok(seconds) = timestamp.trim().parse::<u64>() else {
        return false;
    };
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    if now.abs_diff(Duration::from_secs(seconds)) > tolerance {
        return false;
    }
    let Ok(given) = hex::decode(signature.trim()) else {
        return false;
    };
    digest(body, timestamp, secret).verify_slice(&given).is_ok() // constant time
}

/// The signature the gateway would send for this timestamp and body. For debugging.
pub fn expected_webhook_signature(body: &[u8], timestamp: &str, secret: &str) -> String {
    hex::encode(digest(body, timestamp, secret).finalize().into_bytes())
}

fn digest(body: &[u8], timestamp: &str, secret: &str) -> Hmac<Sha256> {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    mac
}
