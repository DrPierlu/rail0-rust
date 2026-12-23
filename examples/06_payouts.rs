//! Cash out: register a destination, prove it, then pay it.
//!
//! A payout is a token transfer from the merchant's wallet to a deposit address at a venue. The
//! gateway builds it, the SDK checks it is exactly the one asked for, the merchant's key signs it.

use std::time::Duration;

use rail0::*;

// Public Hardhat test key. Never put a real key in the code.
const MERCHANT_KEY: &str = "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d";
const CHAIN_ID: u64 = 5042002; // Arc Testnet
const USDC: &str = "0x3600000000000000000000000000000000000000";
const USDC_DECIMALS: u32 = 6; // from your own records, never from the gateway
const MINIMUM: &str = "11000000"; // the venue's deposit minimum, in base units
const DEPOSIT_ADDRESS: &str = "0x1111111111111111111111111111111111111111"; // issued by the venue

async fn settle(client: &Rail0Client, id: &str) -> Result<Payout> {
    loop {
        let payout = client.payouts.get(id).await?;
        if matches!(
            payout.status,
            PayoutStatus::Confirmed | PayoutStatus::Failed
        ) {
            return Ok(payout);
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

fn ask(question: &str) -> String {
    println!("{question}");
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).expect("no input");
    answer.trim().to_owned()
}

#[tokio::main]
async fn main() -> Result<()> {
    let key: PrivateKey = MERCHANT_KEY.parse()?;
    let merchant = Rail0Client::new(ClientOptions {
        base_url: "https://api.rail0.xyz".into(),
        ..Default::default()
    });
    let session = merchant.auth.login(&key, "api.rail0.xyz", 1).await?;
    let account_id = session
        .account_id
        .expect("this wallet belongs to no account");
    let wallet = merchant.wallets.get(&account_id, &key.address()).await?;

    // 1. Register it, once the merchant has confirmed the details.
    println!("{PAYOUT_DETAILS_CONFIRMATION}");
    println!("{DEPOSIT_ADDRESS}, chain {CHAIN_ID}, USDC, minimum 11 USDC");
    if ask("Confirm? (yes/no)") != "yes" {
        return Ok(());
    }
    let destination = merchant
        .payout_destinations
        .create(&CreatePayoutDestinationRequest {
            wallet_id: wallet.id,
            chain_id: CHAIN_ID,
            token: USDC.into(),
            address: DEPOSIT_ADDRESS.into(),
            label: "Exchange deposit".into(),
            min_amount: Some(MINIMUM.into()),
            confirm_details: true,
            ..Default::default()
        })
        .await?;

    // 2. Prove it. The gateway decides the amount of a proof, so cap it.
    let request = PreparePayoutRequest {
        destination_id: destination.id.clone(),
        purpose: Some(PayoutPurpose::Proof),
        ..Default::default()
    };
    let checks = PayoutChecks {
        destination: Some(&destination),
        max_amount: Some(MINIMUM),
        ..Default::default()
    };
    let payouts = &merchant.payouts;
    let proof = payouts.prepare_and_submit(&request, &key, &checks).await?;
    if settle(&merchant, &proof.id).await?.status != PayoutStatus::Confirmed {
        panic!("the proof failed");
    }
    ask("Press Enter once the VENUE shows the proof as credited.");
    merchant
        .payout_destinations
        .confirm(&destination.id)
        .await?;

    // 3. Pay it.
    let reserves = merchant
        .payout_destinations
        .reserves(&destination.id)
        .await?;
    println!("Available: {}", reserves.available_formatted);
    let request = PreparePayoutRequest {
        destination_id: destination.id.clone(),
        amount: Some("250.00".into()),
        ..Default::default()
    };
    let checks = PayoutChecks {
        destination: Some(&destination),
        decimals: Some(USDC_DECIMALS),
        ..Default::default()
    };
    let id = match payouts.prepare_and_submit(&request, &key, &checks).await {
        Ok(payout) => payout.id,
        // It may be on its way: look at it, never prepare another one blindly.
        Err(Rail0Error::PayoutSubmit { payout_id, .. }) => payout_id,
        Err(err) => return Err(err),
    };
    let settled = settle(&merchant, &id).await?;
    println!(
        "{} {:?} {:?}",
        settled.status, settled.transaction_hash, settled.error_code
    );
    Ok(())
}
