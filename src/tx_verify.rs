//! Checks run on what the gateway asks a key to sign, BEFORE the key touches it.
//!
//! A hostile or misconfigured endpoint could answer a prepare with anything: an `approve` on the
//! token, a capture instead of a void, a larger amount. These checks compare it with what the
//! caller already holds (the payment, the operation, the amount it typed), so they add no request.
//!
//! They fail closed: something that cannot be compared is refused, not skipped. Same checks, order
//! and wording as the rail0 CLI and the TypeScript SDK.

use serde_json::{json, Value};

use crate::amounts::to_base_units;
use crate::crypto::{is_address, keccak256, strip_hex, Uint};
use crate::error::{Rail0Error, Result};
use crate::types::{PaymentDetail, Payout, PayoutDestination, TransactionOperation};

/// The eight RAIL0 entry points, by the gateway's name for the operation.
///
/// Every tuple is RAIL0.sol's `Payment` struct: six static words, encoded inline right after the
/// payment id.
pub const RAIL0_FUNCTION_SIGNATURES: [(&str, &str); 8] = [
    ("authorize", "authorize(bytes32,(address,address,address,uint120,uint48,uint48),uint8,bytes32,bytes32)"),
    ("charge", "charge(bytes32,(address,address,address,uint120,uint48,uint48),uint8,bytes32,bytes32)"),
    ("capture", "capture(bytes32,(address,address,address,uint120,uint48,uint48),uint256)"),
    ("void", "void(bytes32,(address,address,address,uint120,uint48,uint48))"),
    ("release", "release(bytes32,(address,address,address,uint120,uint48,uint48))"),
    ("refund", "refund(bytes32,(address,address,address,uint120,uint48,uint48),uint256,uint8,bytes32,bytes32)"),
    ("dispute", "dispute(bytes32,(address,address,address,uint120,uint48,uint48),bytes32)"),
    ("close_dispute", "closeDispute(bytes32,(address,address,address,uint120,uint48,uint48),bytes32)"),
];

pub const ERC20_TRANSFER_SIGNATURE: &str = "transfer(address,uint256)";

/// A function's 4-byte selector, as 8 lowercase hex digits.
pub fn function_selector(signature: &str) -> String {
    hex::encode(&keccak256(signature.as_bytes())[..4])
}

const SELECTOR: usize = 8; // hex digits
const WORD: usize = 64; // hex digits
/// Word 0 is the payment id and words 1-6 the Payment struct.
const AMOUNT_WORD: usize = 7;

macro_rules! refuse {
    ($($message:tt)*) => {
        return Err(Rail0Error::RefusedToSign(format!($($message)*)))
    };
}

/// A JSON value as text: `null` and an absent field are empty.
fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.trim().to_owned(),
        other => other.to_string(),
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// An integer as JSON carries it: a number, a decimal string or a 0x string. `null` is 0.
///
/// The signer reads its fields with this too, so what is checked is what is signed.
pub(crate) fn quantity(value: &Value) -> Option<Uint> {
    match value {
        Value::Null => Some(Uint::default()),
        Value::Number(number) => {
            // A whole float (`1e9`) counts, as long as it is exact.
            let exact = |f: f64| f.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(&f);
            let whole = number
                .as_u64()
                .or_else(|| number.as_f64().filter(|f| exact(*f)).map(|f| f as u64))?;
            Some(u128::from(whole).into())
        }
        Value::String(text) => {
            let text = text.trim();
            match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                Some(digits) => Uint::from_hex_digits(digits),
                None => Uint::from_decimal(text),
            }
        }
        _ => None,
    }
}

/// The encodings a zero native value arrives in. A whitelist: the unknown is refused.
fn is_zero_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => {
            matches!(text.trim().to_ascii_lowercase().as_str(), "" | "0" | "0x0")
        }
        _ => false,
    }
}

/// `closeDispute`, `close dispute` and `close-dispute` are all `close_dispute`.
fn canonical_operation(operation: &str) -> String {
    let mut out = String::new();
    for c in operation.trim().chars() {
        if c.is_whitespace() || c == '-' {
            if !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        let after_word = out.ends_with(|p: char| p.is_ascii_lowercase() || p.is_ascii_digit());
        if c.is_ascii_uppercase() && after_word {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn parse(unsigned: &str) -> Result<Value> {
    match serde_json::from_str(unsigned) {
        Ok(tx @ Value::Object(_)) => Ok(tx),
        Ok(_) => refuse!("the unsigned transaction is not an object"),
        Err(err) => refuse!("the gateway's unsigned transaction is not valid JSON: {err}"),
    }
}

fn describe(selector: &str) -> String {
    RAIL0_FUNCTION_SIGNATURES
        .iter()
        .find(|(_, signature)| function_selector(signature) == selector)
        .and_then(|(_, signature)| signature.split('(').next())
        .map_or_else(
            || format!("selector 0x{selector}"),
            |name| format!("{name}()"),
        )
}

fn chain_is(got: &Value, want: u64) -> bool {
    !got.is_null() && quantity(got) == Some(u128::from(want).into())
}

fn check_sender(tx: &Value, signer: Option<&str>) -> Result<()> {
    let from = text(&tx["from"]);
    match signer {
        Some(signer) if !from.is_empty() && !same(&from, signer) => {
            refuse!("transaction is prepared from {from} but the signing key is {signer}")
        }
        _ => Ok(()),
    }
}

/// `to` must be an address: without one the key would sign a contract creation.
fn check_recipient(tx: &Value) -> Result<String> {
    let to = text(&tx["to"]);
    if to.is_empty() {
        refuse!(
            "transaction has no recipient (`to` is missing or empty), which deploys a contract"
        );
    }
    if !is_address(&to) {
        refuse!("transaction recipient {to} is not an address");
    }
    Ok(to)
}

/// The calldata as bare lowercase hex. Only hex goes further, so it can be cut anywhere.
fn calldata(tx: &Value) -> Result<String> {
    let data = strip_hex(tx["data"].as_str().unwrap_or_default());
    if hex::decode(&data).is_err() {
        refuse!("the calldata is not hex");
    }
    Ok(data)
}

fn uint(word: &str) -> Uint {
    Uint::from_hex_digits(word).unwrap_or_default() // always a whole word of checked hex
}

/// Checks a prepared RAIL0 transaction and returns it parsed. [`sign_transaction`] runs it for
/// you: call it alone for a key that is not local (a KMS, a browser wallet).
///
/// In order: no native value; the payment's chain; `from` is the signer; `to` is the payment's
/// RAIL0 contract; the function is the one of `operation` and, for a capture or a refund, moves
/// exactly `amount`; the call acts on this payment.
///
/// - `unsigned`: the `unsigned_transaction` of a prepare.
/// - `payment`: the payment's record, from `create` or `get`.
/// - `amount`: the human decimal passed to the prepare. Required for a capture and a refund.
/// - `signer`: the signing key's address.
///
/// [`sign_transaction`]: crate::sign_transaction
pub fn verify_unsigned_transaction(
    unsigned: Option<&str>,
    payment: &PaymentDetail,
    operation: impl Into<TransactionOperation>,
    amount: Option<&str>,
    signer: Option<&str>,
) -> Result<Value> {
    let Some(unsigned) = unsigned else {
        refuse!("there is no unsigned transaction (phase 1 of a refund, or already signed)");
    };
    let tx = parse(unsigned)?;

    if !is_zero_value(&tx["value"]) {
        refuse!(
            "transaction attaches native currency (value={}); every RAIL0 operation is value-0",
            text(&tx["value"])
        );
    }
    if payment.chain_id == 0 {
        refuse!("cannot check the transaction's chain without the payment's chain_id");
    }
    if !chain_is(&tx["chain_id"], payment.chain_id) {
        refuse!(
            "transaction targets chain {} but this payment is on chain {}",
            text(&tx["chain_id"]),
            payment.chain_id
        );
    }
    check_sender(&tx, signer)?;

    let to = check_recipient(&tx)?;
    let contract = &payment.rail0_contract;
    if contract.is_empty() {
        refuse!(
            "cannot check the transaction's recipient without the payment's rail0_contract \
             (fetch the payment with get() first)"
        );
    }
    if !same(&to, contract) {
        refuse!("transaction is addressed to {to} but this payment's RAIL0 contract is {contract}");
    }

    let data = calldata(&tx)?;
    // The operation before the payment id, so that a swapped operation is named as such.
    let operation = canonical_operation(operation.into().as_str());
    check_call(&data, &operation, amount, payment.decimals)?;
    check_payment_id(&data, &payment.rail0_id)?;
    Ok(tx)
}

/// The function is the operation's, and its amount the caller's own.
///
/// The payment id alone does not say which operation runs: every RAIL0 function takes it first, so
/// a void prepare could be answered with a capture.
fn check_call(
    data: &str,
    operation: &str,
    amount: Option<&str>,
    decimals: Option<u32>,
) -> Result<()> {
    let known = RAIL0_FUNCTION_SIGNATURES
        .iter()
        .find(|(name, _)| *name == operation);
    let Some((_, signature)) = known else {
        refuse!("no known RAIL0 function for operation \"{operation}\"");
    };
    let expected = match (operation, amount) {
        ("capture" | "refund", None | Some("")) => {
            refuse!("cannot check the {operation} amount without the amount you asked for")
        }
        ("capture" | "refund", Some(amount)) => Some(scale(
            amount,
            decimals,
            &format!(
                "the payment's token decimals are unknown, so the {operation} amount cannot be \
                 checked (fetch the payment with get() first)"
            ),
        )?),
        _ => None,
    };
    let length = data.len();
    let Some(got) = data.get(..SELECTOR) else {
        refuse!("calldata is {length} hex chars, too short to carry a function selector");
    };
    if got != function_selector(signature) {
        refuse!(
            "the call is {} but you asked to {operation} ({signature})",
            describe(got)
        );
    }
    let Some(expected) = expected else {
        return Ok(());
    };
    let start = SELECTOR + AMOUNT_WORD * WORD;
    let Some(word) = data.get(start..start + WORD) else {
        refuse!("calldata is {length} hex chars, too short to carry the {operation} amount");
    };
    let moved = uint(word);
    if moved != expected {
        refuse!("the call would {operation} {moved} base units but you asked for {expected}");
    }
    Ok(())
}

fn scale(amount: &str, decimals: Option<u32>, unknown: &str) -> Result<Uint> {
    let Some(decimals) = decimals else {
        refuse!("{unknown}");
    };
    let units = match to_base_units(amount, decimals) {
        Ok(units) => units,
        Err(Rail0Error::InvalidInput(why)) => refuse!("amount \"{amount}\": {why}"),
        Err(err) => return Err(err),
    };
    match Uint::from_decimal(&units) {
        Some(units) => Ok(units),
        None => refuse!("amount \"{amount}\" is too large"),
    }
}

/// Skipped only when the record has no usable id to compare with.
fn check_payment_id(data: &str, rail0_id: &str) -> Result<()> {
    let want = strip_hex(rail0_id);
    if want.len() != WORD {
        return Ok(());
    }
    let Some(got) = data.get(SELECTOR..SELECTOR + WORD) else {
        refuse!(
            "calldata is {} hex chars, too short to carry a paymentId",
            data.len()
        );
    };
    if got != want {
        refuse!("the call acts on payment 0x{got} but you asked for 0x{want}");
    }
    Ok(())
}

/// Checks an EIP-3009 authorization. [`sign_payment`] and [`sign_refund`] run it for you.
///
/// The more dangerous of the two artifacts: the TOKEN honors an authorization on its own, for its
/// whole `value`. In order: the typed data is exactly the EIP-3009 one; `from` is the signer; the
/// chain, the token and the recipient (the RAIL0 contract) are the payment's; the value is exactly
/// the expected one. The validity window is not checked.
///
/// - `payload`: the `signing_payload` of `create`, or of phase 1 of `refund_prepare`.
/// - `payment`: the payment's record, from `create` or `get`.
/// - `amount`: the human decimal that was asked for. When omitted, the payment's own stored amount
///   is expected: pass it for a refund, which may be a part of it.
/// - `signer`: the signing key's address.
///
/// [`sign_payment`]: crate::sign_payment
/// [`sign_refund`]: crate::sign_refund
pub fn verify_signing_payload(
    payload: Option<&Value>,
    payment: &PaymentDetail,
    amount: Option<&str>,
    signer: Option<&str>,
) -> Result<()> {
    let Some(payload) = payload.filter(|p| p.is_object()) else {
        refuse!(
            "there is no signing payload to check \
             (already signed, or the gateway could not build one)"
        );
    };
    let (domain, message) = (&payload["domain"], &payload["message"]);
    if !domain.is_object() || !message.is_object() {
        refuse!("the signing payload has no domain or message");
    }
    check_typed_data(payload)?;

    let from = text(&message["from"]);
    if let Some(signer) = signer {
        if !same(&from, signer) {
            refuse!("the authorization is from {from} but the signing key is {signer}");
        }
    }
    if payment.chain_id == 0 {
        refuse!("cannot check the authorization's chain without the payment's chain_id");
    }
    if !chain_is(&domain["chainId"], payment.chain_id) {
        refuse!(
            "the authorization is scoped to chain {} but this payment is on chain {}",
            text(&domain["chainId"]),
            payment.chain_id
        );
    }
    let (token, asked_token) = (text(&domain["verifyingContract"]), &payment.token);
    if asked_token.is_empty() {
        refuse!("cannot check the authorization's token without the payment's token");
    }
    if !same(&token, asked_token) {
        refuse!(
            "the authorization is against token {token} but this payment's token is {asked_token}"
        );
    }
    let (to, contract) = (text(&message["to"]), &payment.rail0_contract);
    if contract.is_empty() {
        refuse!(
            "cannot check the authorization's recipient without the payment's rail0_contract \
             (fetch the payment with get() first)"
        );
    }
    if !same(&to, contract) {
        refuse!("the authorization pays {to} but this payment's RAIL0 contract is {contract}");
    }

    let want = match amount {
        Some(amount) => scale(
            amount,
            payment.decimals,
            "the payment's token decimals are unknown, so the authorization's amount cannot be \
             checked (fetch the payment with get() first)",
        )?,
        None => match Uint::from_decimal(&payment.amount) {
            Some(want) => want,
            None => refuse!(
                "cannot check the authorization's amount: pass the amount you asked for, \
                 or a payment carrying its base-unit amount"
            ),
        },
    };
    let value = text(&message["value"]);
    if Uint::from_decimal(&value) != Some(want) {
        refuse!("the authorization is for {value} base units but you asked for {want}");
    }
    Ok(())
}

/// A wallet hashes whatever `types` says, so it must be the EIP-3009 struct and no more.
fn check_typed_data(payload: &Value) -> Result<()> {
    let primary = match payload["primaryType"].as_str() {
        Some(name @ ("TransferWithAuthorization" | "ReceiveWithAuthorization")) => name,
        _ => refuse!(
            "the authorization's primaryType {} is not an EIP-3009 authorization type \
             (TransferWithAuthorization or ReceiveWithAuthorization)",
            payload["primaryType"]
        ),
    };
    let Some(types) = payload["types"].as_object() else {
        refuse!("the signing payload has no types");
    };
    if let Some(name) = types.keys().find(|n| *n != primary && *n != "EIP712Domain") {
        refuse!(
            "the signing payload's types define {name:?}, \
             which an EIP-3009 authorization does not use"
        );
    }
    let fields = json!([
        {"name": "from", "type": "address"},
        {"name": "to", "type": "address"},
        {"name": "value", "type": "uint256"},
        {"name": "validAfter", "type": "uint256"},
        {"name": "validBefore", "type": "uint256"},
        {"name": "nonce", "type": "bytes32"},
    ]);
    if types.get(primary) != Some(&fields) {
        refuse!("types.{primary} is not exactly the EIP-3009 struct");
    }
    let domain = json!([
        {"name": "name", "type": "string"},
        {"name": "version", "type": "string"},
        {"name": "chainId", "type": "uint256"},
        {"name": "verifyingContract", "type": "address"},
    ]);
    if types.get("EIP712Domain").is_some_and(|d| *d != domain) {
        refuse!("types.EIP712Domain is not exactly the token's domain");
    }
    Ok(())
}

/// What a payout is held to before it is signed. Everything is optional: pass what you know.
#[derive(Debug, Clone, Copy, Default)]
pub struct PayoutChecks<'a> {
    /// The destination that was picked, from `payout_destinations.get`.
    pub destination: Option<&'a PayoutDestination>,
    /// The human decimal passed to the prepare. `"all"` is decided by the gateway and not checked:
    /// use `max_amount`.
    pub amount: Option<&'a str>,
    /// The token's decimals, from your own records. Required with a decimal `amount`: a scale the
    /// gateway reports would let it inflate the amount.
    pub decimals: Option<u32>,
    /// The most that may move, in base units.
    pub max_amount: Option<&'a str>,
}

/// Checks a prepared payout and returns its transaction parsed. [`sign_payout_transaction`] runs
/// it for you.
///
/// A payout is a plain ERC-20 `transfer`: whoever controls its calldata controls where the money
/// goes. The transaction must be exactly `transfer(payout.address, payout.amount)` on the payout's
/// token and chain, and the payout must match `checks`.
///
/// [`sign_payout_transaction`]: crate::sign_payout_transaction
pub fn verify_payout_transaction(
    payout: &Payout,
    checks: &PayoutChecks<'_>,
    signer: Option<&str>,
) -> Result<Value> {
    let Some(unsigned) = &payout.unsigned_transaction else {
        refuse!("the payout has no unsigned transaction (already signed, or not pending)");
    };
    let tx = parse(unsigned)?;

    let (chain_id, token, recipient) = (payout.chain_id, &payout.token, &payout.address);
    if chain_id == 0 {
        refuse!("cannot check the transfer's chain without the payout's chain_id");
    }
    if !is_address(token) {
        refuse!("the payout's token {token:?} is not an address");
    }
    if !is_address(recipient) {
        refuse!("the payout's destination address {recipient:?} is not an address");
    }
    let Some(moved) = Uint::from_decimal(&payout.amount) else {
        refuse!("the payout's amount {:?} is not base units", payout.amount);
    };

    if let Some(destination) = checks.destination {
        check_destination(payout, destination)?;
    }
    match checks.amount {
        Some(amount) if !amount.trim().eq_ignore_ascii_case("all") => {
            let want = scale(
                amount,
                checks.decimals,
                "the token's decimals are unknown, so the payout amount cannot be checked",
            )?;
            if want != moved {
                refuse!("the payout moves {moved} base units but you asked for {want}");
            }
        }
        _ => {}
    }
    if let Some(max) = checks.max_amount {
        let Some(ceiling) = Uint::from_decimal(max) else {
            refuse!("max_amount \"{max}\" is not base units");
        };
        if moved > ceiling {
            refuse!("the payout moves {moved} base units, more than the {ceiling} allowed");
        }
    }

    if !is_zero_value(&tx["value"]) {
        refuse!(
            "transaction attaches native currency (value={}); a token transfer is value-0",
            text(&tx["value"])
        );
    }
    if !chain_is(&tx["chain_id"], chain_id) {
        refuse!(
            "transaction targets chain {} but this payout is on chain {chain_id}",
            text(&tx["chain_id"])
        );
    }
    check_sender(&tx, signer)?;
    let to = check_recipient(&tx)?;
    if !same(&to, token) {
        refuse!("transaction is addressed to {to} but this payout's token is {token}");
    }
    check_transfer(&calldata(&tx)?, recipient, moved)?;
    Ok(tx)
}

fn check_destination(payout: &Payout, destination: &PayoutDestination) -> Result<()> {
    if payout.destination_id != destination.id {
        refuse!(
            "the payout is for destination {}, not {}",
            payout.destination_id,
            destination.id
        );
    }
    if payout.chain_id != destination.chain_id {
        refuse!(
            "the payout is on chain {} but the destination is on chain {}",
            payout.chain_id,
            destination.chain_id
        );
    }
    if !same(&payout.token, &destination.token) {
        refuse!(
            "the payout moves token {} but the destination takes {}",
            payout.token,
            destination.token
        );
    }
    if !same(&payout.address, &destination.address) {
        refuse!(
            "the payout pays {} but the destination's address is {}",
            payout.address,
            destination.address
        );
    }
    Ok(())
}

/// The calldata is `transfer(recipient, amount)` and nothing after it.
fn check_transfer(data: &str, recipient: &str, amount: Uint) -> Result<()> {
    const LENGTH: usize = SELECTOR + 2 * WORD;
    let length = data.len();
    let Some(got) = data.get(..SELECTOR) else {
        refuse!("the transaction carries no function call");
    };
    if got != function_selector(ERC20_TRANSFER_SIGNATURE) {
        refuse!(
            "the call is {}, not {ERC20_TRANSFER_SIGNATURE}",
            describe(got)
        );
    }
    if length < LENGTH {
        refuse!("calldata is {length} hex chars, too short for a transfer");
    }
    if length > LENGTH {
        refuse!(
            "calldata carries {} hex chars after the transfer's arguments",
            length - LENGTH
        );
    }
    let (to, value) = data[SELECTOR..].split_at(WORD);
    let (padding, address) = to.split_at(WORD - 40);
    if padding.bytes().any(|b| b != b'0') {
        refuse!("the transfer's recipient word 0x{to} is not a left-padded address");
    }
    if address != strip_hex(recipient) {
        refuse!("the transfer pays 0x{address} but the payout's destination is {recipient}");
    }
    let value = uint(value);
    if value != amount {
        refuse!("the transfer moves {value} base units but the payout is for {amount}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors() {
        let all: Vec<_> = RAIL0_FUNCTION_SIGNATURES
            .iter()
            .map(|(_, signature)| function_selector(signature))
            .collect();
        assert_eq!(
            all,
            [
                "c36c951c", "1eddc5e5", "11bf1806", "69438554", "955b0ee2", "e8ed339d", "eebaa720",
                "6e6923ab"
            ]
        );
        assert_eq!(function_selector(ERC20_TRANSFER_SIGNATURE), "a9059cbb");
    }

    #[test]
    fn quantities() {
        for (value, want) in [
            (json!(null), Some(0)),
            (json!(7), Some(7)),
            (json!(1e9), Some(1_000_000_000)),
            (json!(" 12 "), Some(12)),
            (json!("0xFf"), Some(255)),
            (json!(-1), None),
            (json!(1.5), None),
            (json!(1e30), None),
            (json!(true), None),
            (json!(""), None),
            (json!("0x"), None),
            (json!("1e3"), None),
        ] {
            assert_eq!(quantity(&value), want.map(Uint::from), "{value}");
        }
    }

    #[test]
    fn operation_names() {
        for name in [
            "close_dispute",
            "closeDispute",
            "close dispute",
            " close-dispute ",
        ] {
            assert_eq!(canonical_operation(name), "close_dispute");
        }
    }
}
