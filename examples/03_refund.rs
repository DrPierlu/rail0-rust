//! Refund, all or in part, in two phases: sign an authorization, then the transaction.
//!
//!     cargo run --example 03_refund -- <payment id> <amount>

use rail0::*;

// Public Hardhat test key. Never put a real key in the code.
const MERCHANT_KEY: &str = "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [id, amount] = &args[..] else {
        panic!("usage: 03_refund <payment id> <amount>");
    };
    let key: PrivateKey = MERCHANT_KEY.parse()?;
    let merchant = Rail0Client::new(ClientOptions {
        base_url: "https://api.rail0.xyz".into(),
        ..Default::default()
    });
    merchant.auth.login(&key, "api.rail0.xyz", 1).await?;
    let payment = merchant.payments.get(id).await?;

    // 1. The authorization that lets RAIL0 take the refund from the merchant's wallet.
    let mut params = PrepareRequest {
        amount: Some(amount.clone()),
        ..Default::default()
    };
    let phase1 = merchant.payments.refund_prepare(id, &params, None).await?;
    let signature = sign_refund(&key, &phase1, &payment, amount)?;

    // 2. The transaction. The reason and the note are stored by this call.
    params.signature = Some(signature.to_hex());
    params.reason = Some(RefundReason::Returned.to_string());
    let phase2 = merchant.payments.refund_prepare(id, &params, None).await?;
    let operation = TransactionOperation::Refund;
    let raw = sign_transaction(&key, &phase2, &payment, operation, Some(amount))?;
    println!("{}", merchant.payments.refund(id, &raw).await?.status);
    Ok(())
}
