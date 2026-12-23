//! Escrow flow: create, sign, authorize, capture.
//!
//! Each party acts from its own session: the buyer creates and signs the payment, the merchant
//! authorizes it (funds to escrow) and captures it (escrow to merchant). Instead of a capture, the
//! merchant can void it; once the authorization has expired, either party can release it.

use std::time::Duration;

use rail0::*;

const BASE_URL: &str = "https://api.rail0.xyz";
const DOMAIN: &str = "api.rail0.xyz";
const AMOUNT: &str = "50.00";

// Public Hardhat test keys. Never put a real key in the code.
const BUYER_KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";
const MERCHANT_KEY: &str = "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d";

fn client() -> Rail0Client {
    Rail0Client::new(ClientOptions {
        base_url: BASE_URL.into(),
        ..Default::default()
    })
}

/// Waits until no transaction of the payment is on its way.
async fn settle(client: &Rail0Client, id: &str) -> Result<PaymentDetail> {
    loop {
        let payment = client.payments.get(id).await?;
        if !payment.in_flight {
            return Ok(payment);
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let (buyer_key, merchant_key): (PrivateKey, PrivateKey) =
        (BUYER_KEY.parse()?, MERCHANT_KEY.parse()?);
    let (buyer, merchant) = (client(), client());
    buyer.auth.login(&buyer_key, DOMAIN, 1).await?;
    merchant.auth.login(&merchant_key, DOMAIN, 1).await?;

    // 1. The buyer creates the payment and signs its authorization.
    let request = CreatePaymentRequest {
        chain_id: 5042002, // Arc Testnet
        mode: PaymentMode::Authorize,
        amount: AMOUNT.into(),
        token: "0x3600000000000000000000000000000000000000".into(), // USDC
        payer: buyer_key.address(),
        payee: merchant_key.address(),
        ..Default::default()
    };
    let created = buyer.payments.create(&request, None).await?;
    let id = &created.rail0_id;
    let signature = sign_payment(&buyer_key, &created, Some(AMOUNT))?;
    buyer.payments.sign(id, &signature.to_hex()).await?;

    // 2. The merchant authorizes. The payment is what the transaction is checked against.
    let payment = merchant.payments.get(id).await?;
    let prepared = merchant.payments.authorize_prepare(id, None).await?;
    let operation = TransactionOperation::Authorize;
    let raw = sign_transaction(&merchant_key, &prepared, &payment, operation, None)?;
    merchant.payments.authorize(id, &raw).await?;
    settle(&merchant, id).await?;

    // 3. The merchant captures, once the goods are on their way.
    let prepared = merchant.payments.capture_prepare(id, AMOUNT, None).await?;
    let operation = TransactionOperation::Capture;
    let raw = sign_transaction(&merchant_key, &prepared, &payment, operation, Some(AMOUNT))?;
    merchant.payments.capture(id, &raw).await?;

    println!("{}", settle(&merchant, id).await?.status);
    Ok(())
}
