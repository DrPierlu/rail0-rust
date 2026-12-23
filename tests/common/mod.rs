#![allow(dead_code)] // each test file uses its own part

use rail0::{ClientOptions, PrivateKey, Rail0Client};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Signatures and messages produced by the TypeScript SDK (v1.15.0) from the same inputs.
pub fn vectors() -> Value {
    serde_json::from_str(include_str!("../fixtures/ts_sdk_vectors.json")).unwrap()
}

pub fn key() -> PrivateKey {
    vectors()["private_key"].as_str().unwrap().parse().unwrap()
}

pub fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

pub fn options(url: &str) -> ClientOptions {
    ClientOptions {
        base_url: url.into(),
        ..Default::default()
    }
}

pub fn client(url: &str) -> Rail0Client {
    Rail0Client::new(options(url))
}

/// Asserts that a call failed with a message containing `text`.
#[track_caller]
pub fn refused<T: std::fmt::Debug>(result: rail0::Result<T>, text: &str) {
    let message = result.unwrap_err().to_string();
    assert!(message.starts_with("refusing to sign: "), "{message}");
    assert!(
        message.contains(text),
        "{message:?} does not contain {text:?}"
    );
}
