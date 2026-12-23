# rail0

Rust SDK for the [RAIL0](https://github.com/commercelayer/rail0) stablecoin payment gateway: a typed async client for its REST API, plus the client-side signing of authorizations (EIP-3009) and transactions (EIP-1559). It follows the [TypeScript SDK](https://github.com/commercelayer/rail0-ts), with Rust names.

It runs on [tokio](https://tokio.rs).

## Installation

The crate is not on crates.io yet:

```toml
[dependencies]
rail0 = { git = "https://github.com/DrPierlu/rail0-rust" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Quick start

Every `/payments` route needs a session, and each party acts from its own: the **buyer** creates and signs the payment, the **merchant** authorizes and captures it. So a flow has two clients.

```rust,no_run
use rail0::*;

fn client() -> Rail0Client {
    Rail0Client::new(ClientOptions {
        base_url: "https://api.rail0.xyz".into(),
        ..Default::default()
    })
}

async fn pay(buyer_key: PrivateKey, merchant_key: PrivateKey) -> Result<()> {
    let (buyer, merchant) = (client(), client());
    buyer.auth.login(&buyer_key, "api.rail0.xyz", 1).await?;
    merchant.auth.login(&merchant_key, "api.rail0.xyz", 1).await?;

    // 1. The buyer creates the payment and signs it.
    let request = CreatePaymentRequest {
        chain_id: 5042002,
        mode: PaymentMode::Authorize,
        amount: "50.00".into(),
        token: "0x3600000000000000000000000000000000000000".into(),
        payer: buyer_key.address(),
        payee: merchant_key.address(),
        ..Default::default()
    };
    let created = buyer.payments.create(&request, None).await?;
    let id = &created.rail0_id;
    let signature = sign_payment(&buyer_key, &created, Some("50.00"))?;
    buyer.payments.sign(id, &signature.to_hex()).await?;

    // 2. The merchant authorizes: prepare, sign, submit.
    let payment = merchant.payments.get(id).await?;
    let prepared = merchant.payments.authorize_prepare(id, None).await?;
    let operation = TransactionOperation::Authorize;
    let raw = sign_transaction(&merchant_key, &prepared, &payment, operation, None)?;
    merchant.payments.authorize(id, &raw).await?;

    // 3. Once it is confirmed, the merchant captures, all or in part.
    let prepared = merchant.payments.capture_prepare(id, "50.00", None).await?;
    let operation = TransactionOperation::Capture;
    let raw = sign_transaction(&merchant_key, &prepared, &payment, operation, Some("50.00"))?;
    merchant.payments.capture(id, &raw).await?;
    Ok(())
}
```

A `PrivateKey` is parsed from hex: `"0x…".parse::<PrivateKey>()?`.

Runnable programs are in [`examples/`](examples): authorize and capture, charge, refund, dispute, webhooks, payouts.

## Payment lifecycle

Every on-chain operation is a **prepare** (returns an `unsigned_transaction`) and a **submit** (answers at once: poll `payments.get` until `in_flight` is false).

| Operation | Who | What it does |
| --- | --- | --- |
| `authorize` | merchant | Moves the funds to escrow |
| `charge` | merchant | Takes the payment in one step, without escrow (mode `charge`) |
| `capture` | merchant | Moves escrowed funds to the merchant, all or in part |
| `void` | merchant | Returns the escrow to the buyer, only before any capture |
| `release` | either | Returns what was not captured to the buyer, after the authorization expired |
| `refund` | merchant | Returns captured or charged funds, all or in part |
| `dispute`, `close_dispute` | buyer | Opens and closes a dispute. It moves no money |

A **refund** has two prepares: the first returns a `signing_payload`, the second takes its signature and returns the transaction ([example](examples/03_refund.rs)).

A wallet that broadcasts by itself (MetaMask) reports the hash instead of submitting: `submit_by_hash`.

An id is the payment's uuid or its `rail0_id`. The last argument of a create and of a prepare is an idempotency key: pass one when you may repeat the call. Without it, a prepare repeated after the first transaction was sent opens a second one.

## Amounts

You **send** human decimals (`"50.00"`) and **read** base units (`"50000000"`). Filters and `min_amount` are in base units too.

```rust
use rail0::{format_amount, to_base_units};

assert_eq!(to_base_units("1.50", 6).unwrap(), "1500000");
assert_eq!(format_amount("1500000", 6), "1.5");
```

`to_base_units` refuses more decimals than the token has. Payments carry their token's `decimals`.

## Signing

| Function | Signs |
| --- | --- |
| `sign_payment(key, payment, amount)` | The buyer's authorization, from `payments.create` |
| `sign_refund(key, prepared, payment, amount)` | The merchant's authorization, from the first `refund_prepare` |
| `sign_transaction(key, prepared, payment, operation, amount)` | The transaction of any prepare |
| `sign_payout_transaction(key, payout, checks)` | The transfer of a payout |
| `sign_signing_payload(key, payload, payment, amount)` | Any `signing_payload` |
| `sign_transfer_with_authorization`, `sign_receive_with_authorization` | An EIP-3009 message of your own, unchecked |

**What the gateway prepares is checked before your key signs it.** A compromised or misconfigured endpoint could otherwise have it sign anything: an authorization for the whole balance, a capture instead of a void. The signers compare chain, sender, recipient, function, payment id and amount with the payment you hold and the amount you typed, and return `Rail0Error::RefusedToSign` on the first difference, or when something cannot be compared. They add no request.

- `amount` is required for a capture and a refund. Pass it to `sign_payment` too.
- The recipient is compared with the payment's `rail0_contract`, which comes from the same gateway: pin the contract address yourself if you need more.
- For a key that is not local (a KMS, a browser wallet), run the checks alone: `verify_signing_payload`, `verify_unsigned_transaction`, `verify_payout_transaction`.

## Client

| Option | Default | |
| --- | --- | --- |
| `base_url` | | The gateway's URL |
| `headers` | none | Sent with every request |
| `timeout` | 30 s | For each attempt, its body included |
| `max_retries` | 0 | Extra attempts for READS, after a network error |
| `retry_delay` | 200 ms | Doubles each time |
| `retry_on_429` | false | Wait and repeat a rate-limited request |
| `retry_after_cap` | 60 s | The longest `Retry-After` to honor |
| `logger` | none | Called once per attempt |
| `client` | | Your own `reqwest::Client` |

**A write is never repeated after a network error.** It may have been carried out although no answer came back: read the payment or the payout before sending it again. A success whose body is lost is an error too.

`retry_on_429` covers writes too, because the gateway refuses those requests before running them. It is off by default since the wait holds the caller.

`debug_logger()` prints one line per attempt. A logger of your own receives the **bodies** as well, tokens and signed transactions included: leave them out of any log you keep.

### Sessions

`auth.login(key, domain, chain_id)` signs in and installs the token on the client. The chain is 1, or one the gateway has active. With a wallet elsewhere, build the text with `build_siwe_message` and pass its signature to `auth.verify`, which installs the token too. Use a client per signed-in wallet: its clones share the session.

`auth.logout()` ends the client's session, `auth.revoke(token)` any token you hold, `auth.revoke_all(key, domain, chain_id)` every session of a wallet.

### Errors

```rust,no_run
use rail0::*;

async fn capture(client: &Rail0Client, id: &str) {
    match client.payments.capture_prepare(id, "50.00", None).await {
        Ok(prepared) => println!("{:?}", prepared.unsigned_transaction),
        Err(Rail0Error::Api(err)) => {
            println!("{} {}", err.status, err.code); // branch on the code
            println!("{:?}", err.detail); // a sentence for the user
            println!("{:?}", err.hint()); // what to do next, when the SDK knows it
            println!("{:?}", err.retry_after); // on a 429
        }
        Err(err) => println!("{err}"), // network, refused to sign, invalid input
    }
}
```

`err.code()` works on any `Rail0Error`, and is `None` when the gateway did not answer.

Enums keep a value added by a later gateway in `Unrecognized`, instead of failing the whole answer.

### Lists

A list returns a `Page`: `data`, and `meta` with `page`, `per_page`, `total` and `total_pages`. Payments and payouts can also be read by cursor, which stays fast on a large collection:

```rust,no_run
use rail0::*;

async fn open_payments(client: &Rail0Client) -> Result<()> {
    let mut filters = PaymentFilters {
        status: vec![PaymentStatus::Authorized, PaymentStatus::PartiallyCaptured],
        after: Some(String::new()),
        ..Default::default()
    };
    while filters.after.is_some() {
        let page = client.payments.list(&filters).await?;
        for payment in page.data {
            println!("{} {}", payment.rail0_id, payment.status);
        }
        filters.after = page.meta.next_cursor;
    }
    Ok(())
}
```

`chains`, `tokens`, `payment_methods` and `analytics` return their answer as it is.

## Resources

| | |
| --- | --- |
| `client.auth` | `login`, `verify`, `get_nonce`, `prove_address`, `logout`, `revoke`, `revoke_all` |
| `client.payments` | `create`, `list`, `get`, `update`, `sign`, `transactions`, `get_transaction`, `redrive`, `disputes`, the prepare and submit of each operation, and the generic `prepare`, `submit`, `submit_by_hash` |
| `client.disputes` | `list` |
| `client.payment_methods` | `by_account`, `by_address`: what a merchant accepts. No session needed |
| `client.accounts` | `get`, `update` |
| `client.wallets` | `list`, `get`, `create`, `update`, `delete`, `balances`, `add_token`, `remove_token`, `enable_token`, `disable_token` |
| `client.webhooks` | `list`, `create`, `get`, `update`, `delete`, `enable`, `disable`, `rotate_secret`, `reset_circuit`, `test`, `event_callbacks`, `redeliver` |
| `client.events` | `list`: the same events, to poll |
| `client.payout_destinations` | `list`, `create`, `get`, `update`, `delete`, `reserves`, `confirm`, `events` |
| `client.payouts` | `list`, `get`, `events`, `prepare`, `submit`, `resend`, `cancel`, `submit_by_hash`, `sign_and_submit`, `prepare_and_submit` |
| `client.analytics` | `summary`, `timeseries`, `breakdown` |
| `client.chains`, `client.tokens` | `list` |
| `client.health` | `get` |

`resolve_chain(&chains, "arc")` picks one of `chains.list` by slug or id.

### Webhooks

```rust
use rail0::verify_webhook_signature;

/// `body` is the bytes received, before any parsing.
fn authentic(body: &[u8], signature: Option<&str>, timestamp: Option<&str>, secret: &str) -> bool {
    // The headers X-Rail0-Signature and X-Rail0-Timestamp, and the webhook's shared_secret.
    verify_webhook_signature(body, signature, timestamp, secret)
}
```

Answer 401 when it is false. After `rotate_secret`, deliveries also carry `X-Rail0-Signature-Previous`, signed with the old secret for a while ([example](examples/05_webhooks.rs)).

### Payouts

```rust,no_run
use rail0::*;

async fn cash_out(client: &Rail0Client, key: &PrivateKey, to: &PayoutDestination) -> Result<Payout> {
    let request = PreparePayoutRequest {
        destination_id: to.id.clone(),
        amount: Some("250.00".into()),
        ..Default::default()
    };
    let checks = PayoutChecks {
        destination: Some(to),
        decimals: Some(6), // from your own records
        ..Default::default()
    };
    match client.payouts.prepare_and_submit(&request, key, &checks).await {
        // Signed: it may be on its way.
        Err(Rail0Error::PayoutSubmit { payout_id, .. }) => client.payouts.get(&payout_id).await,
        other => other,
    }
}
```

Preparing another payout after a `PayoutSubmit` error can pay twice. A destination must be confirmed with a proof transfer first ([example](examples/06_payouts.rs)).

### Dispute reasons

`DISPUTE_OPEN_REASONS` and `DISPUTE_CLOSE_REASONS` list the codes to send. `lookup_dispute_reason(value, DisputeSide::Open)` turns a code or its on-chain bytes32 into its description.

### Stablecoins

`STABLECOINS`, `chain_info`, `eip3009_tokens` and `eip2612_tokens` are a static table of addresses. What the gateway accepts is `client.tokens.list`, filtered by `active`.

## Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

`src/types.rs` and `src/dispute_reasons.rs` are generated from the gateway's OpenAPI: see [`gen/`](gen/README.md).

`tests/fixtures/ts_sdk_vectors.json` holds signatures made by the TypeScript SDK: the tests check that this one produces the same bytes.

## Releasing

A release is an approved pull request: merging it is what publishes. The flow is the one of the other rail0 SDKs.

1. Change pull requests target `release/milestone`, a branch cut from `main`, and are merged into it by the developer. One pull request, `release/milestone` into `main`, carries the release. It is merged with a merge commit, and `release/milestone` is never deleted.
2. Write a summary at the top of that pull request: what the release brings and what does not change. Then run `bin/release-prepare` on `release/milestone`, clean and pushed. It computes the version from the titles merged since the last tag (a breaking change is a major, `feat` a minor, anything else a patch), bumps `Cargo.toml` and `Cargo.lock`, and writes the title and the release notes. `bin/release-prepare minor` or `X.Y.Z` sets the version by hand, and `--dry-run` writes nothing.
3. Ask for the review **after** that commit: the approval must be on the final commit, from someone who neither opened the pull request nor wrote any of its changes.
4. On merge, [`release.yml`](.github/workflows/release.yml) checks the approval, runs the CI on the release commit, publishes to crates.io through Trusted Publishing (no API token exists), then creates the tag `vX.Y.Z`, the GitHub release and the Slack message.

The `New release version` check stays red on a pull request into `main` until it carries a new version. A merge that does not change the version releases nothing. If a run stops halfway, Actions → release → Run workflow, on `main`, resumes it: what is already published or tagged is skipped.

**The first release** needs one step by hand, because crates.io accepts a trusted publisher only for a crate that already exists. Its version must be greater than 0.1.0, which was never published. After the merge the workflow stops at the credentials step, with nothing tagged. An owner then runs `cargo publish --locked` on the release commit, sets the trusted publisher, and resumes the workflow, which adds the tag and the GitHub release.

One-time settings (repository admins):

- environment `release`, deployment limited to `main`;
- on crates.io, after the first release, the trusted publisher of `rail0`: owner `DrPierlu`, repository `rail0-rust`, workflow `release.yml`, environment `release`;
- a tag ruleset on `v*`: block updates and deletions, restrict creation to GitHub Actions and admins;
- branch protection on `main`: a required review and the `ci` checks;
- the secret `PIPELINE_SLACK_CHANNEL_WEBHOOK_URL`. Without it the release goes through and no message is posted.

## License

MIT
