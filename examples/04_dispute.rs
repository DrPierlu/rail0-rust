//! The buyer opens a dispute, then closes it. A dispute is a signal: it moves no money.
//!
//!     cargo run --example 04_dispute -- <payment id> open|close

use rail0::*;

// Public Hardhat test key. Never put a real key in the code.
const BUYER_KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [id, action] = &args[..] else {
        panic!("usage: 04_dispute <payment id> open|close");
    };
    let key: PrivateKey = BUYER_KEY.parse()?;
    let buyer = Rail0Client::new(ClientOptions {
        base_url: "https://api.rail0.xyz".into(),
        ..Default::default()
    });
    buyer.auth.login(&key, "api.rail0.xyz", 1).await?;
    let payments = &buyer.payments;
    let payment = payments.get(id).await?;

    if action == "open" {
        let codes: Vec<_> = DISPUTE_OPEN_REASONS.iter().map(|r| r.code).collect();
        println!("Reasons: {}", codes.join(", "));
        let reason = Some("not_received");
        let prepared = payments.dispute_prepare(id, reason, None).await?;
        let operation = TransactionOperation::Dispute;
        let raw = sign_transaction(&key, &prepared, &payment, operation, None)?;
        payments.dispute(id, &raw).await?;
    } else {
        let reason = Some("item_received");
        let prepared = payments.close_dispute_prepare(id, reason, None).await?;
        let operation = TransactionOperation::CloseDispute;
        let raw = sign_transaction(&key, &prepared, &payment, operation, None)?;
        payments.close_dispute(id, &raw).await?;
    }

    for dispute in payments.disputes(id, &Default::default()).await?.data {
        println!("{} {:?}", dispute.status, dispute.reason_code);
    }
    Ok(())
}
