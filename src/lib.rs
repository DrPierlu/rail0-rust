//! Rust SDK for the [RAIL0](https://github.com/commercelayer/rail0) stablecoin payment gateway: a
//! typed async client for its REST API, plus the client-side signing of authorizations (EIP-3009)
//! and transactions (EIP-1559).
//!
//! Start from [`Rail0Client`]. The signers check what the gateway prepared before the key touches
//! it: see [`sign_payment`] and [`sign_transaction`].

mod accounts;
mod amounts;
mod analytics;
mod auth;
mod chains;
mod client;
mod crypto;
mod dispute_reasons;
mod disputes;
mod error;
mod events;
mod health;
mod hints;
mod http;
mod path;
mod payment_methods;
mod payments;
mod payout_destinations;
mod payouts;
/// Request bodies, filters and pagination.
pub mod requests;
mod signing;
mod stablecoins;
mod string_enum;
mod tokens;
mod tx_verify;
/// Response types, as the gateway's OpenAPI describes them.
pub mod types;
mod wallets;
mod webhook_signature;
mod webhooks;

pub use accounts::AccountsClient;
pub use amounts::{format_amount, to_base_units};
pub use analytics::*;
pub use auth::*;
pub use chains::{resolve_chain, ChainsClient};
pub use client::Rail0Client;
pub use crypto::{is_address, personal_sign, PrivateKey, Signature};
pub use dispute_reasons::*;
pub use disputes::DisputesClient;
pub use error::{ApiError, Rail0Error, Result};
pub use events::EventsClient;
pub use health::HealthClient;
pub use hints::describe_error;
pub use http::{debug_logger, throttle_delay, ClientOptions, LogEntry, Logger};
pub use payment_methods::PaymentMethodsClient;
pub use payments::PaymentsClient;
pub use payout_destinations::*;
pub use payouts::PayoutsClient;
pub use requests::*;
pub use signing::*;
pub use stablecoins::*;
pub use tokens::TokensClient;
pub use tx_verify::*;
pub use types::*;
pub use wallets::WalletsClient;
pub use webhook_signature::*;
pub use webhooks::WebhooksClient;

/// The README's examples, compiled with the documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
