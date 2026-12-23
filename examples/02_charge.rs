//! One-step payment: the buyer signs, the merchant charges. No escrow.

use rail0::*;

const DOMAIN: &str = "api.rail0.xyz";
const AMOUNT: &str = "25.00";

// Public Hardhat test keys. Never put a real key in the code.
const BUYER_KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";
const MERCHANT_KEY: &str = "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d";

fn client() -> Rail0Client {
    Rail0Client::new(ClientOptions {
        base_url: format!("https://{DOMAIN}"),
        ..Default::default()
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let (buyer_key, merchant_key): (PrivateKey, PrivateKey) =
        (BUYER_KEY.parse()?, MERCHANT_KEY.parse()?);
    let (buyer, merchant) = (client(), client());
    buyer.auth.login(&buyer_key, DOMAIN, 1).await?;
    merchant.auth.login(&merchant_key, DOMAIN, 1).await?;

    let request = CreatePaymentRequest {
        chain_id: 5042002, // Arc Testnet
        mode: PaymentMode::Charge,
        amount: AMOUNT.into(),
        token: "0x3600000000000000000000000000000000000000".into(), // USDC
        payer: buyer_key.address(),
        payee: merchant_key.address(),
        ..Default::default()
    };
    // Repeating the call with the same key returns the same payment.
    let created = buyer.payments.create(&request, Some("cart-1042")).await?;
    let id = &created.rail0_id;
    let signature = sign_payment(&buyer_key, &created, Some(AMOUNT))?;
    buyer.payments.sign(id, &signature.to_hex()).await?;

    let payment = merchant.payments.get(id).await?;
    let prepared = merchant.payments.charge_prepare(id, None).await?;
    let operation = TransactionOperation::Charge;
    let raw = sign_transaction(&merchant_key, &prepared, &payment, operation, None)?;
    println!("{}", merchant.payments.charge(id, &raw).await?.status);
    Ok(())
}
