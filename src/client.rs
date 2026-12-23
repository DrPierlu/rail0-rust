use std::sync::Arc;

use crate::http::{ClientOptions, HttpClient};
use crate::{
    AccountsClient, AnalyticsClient, AuthClient, ChainsClient, DisputesClient, EventsClient,
    HealthClient, PaymentMethodsClient, PaymentsClient, PayoutDestinationsClient, PayoutsClient,
    TokensClient, WalletsClient, WebhooksClient,
};

/// Entry point of the SDK.
///
/// ```no_run
/// # async fn run(key: rail0::PrivateKey) -> rail0::Result<()> {
/// let client = rail0::Rail0Client::new(rail0::ClientOptions {
///     base_url: "https://api.rail0.xyz".into(),
///     ..Default::default()
/// });
/// client.auth.login(&key, "api.rail0.xyz", 1).await?;
/// let payments = client.payments.list(&Default::default()).await?;
/// # Ok(())
/// # }
/// ```
///
/// One client carries one session, and its clones share it: use a client per signed-in wallet.
#[derive(Clone)]
pub struct Rail0Client {
    http: Arc<HttpClient>,
    pub auth: AuthClient,
    pub chains: ChainsClient,
    pub tokens: TokensClient,
    pub payments: PaymentsClient,
    pub disputes: DisputesClient,
    pub accounts: AccountsClient,
    pub wallets: WalletsClient,
    pub payment_methods: PaymentMethodsClient,
    pub webhooks: WebhooksClient,
    pub events: EventsClient,
    pub payout_destinations: PayoutDestinationsClient,
    pub payouts: PayoutsClient,
    pub analytics: AnalyticsClient,
    pub health: HealthClient,
}

impl Rail0Client {
    pub fn new(options: ClientOptions) -> Self {
        let http = Arc::new(HttpClient::new(options));
        Self {
            auth: AuthClient(http.clone()),
            chains: ChainsClient(http.clone()),
            tokens: TokensClient(http.clone()),
            payments: PaymentsClient(http.clone()),
            disputes: DisputesClient(http.clone()),
            accounts: AccountsClient(http.clone()),
            wallets: WalletsClient(http.clone()),
            payment_methods: PaymentMethodsClient(http.clone()),
            webhooks: WebhooksClient(http.clone()),
            events: EventsClient(http.clone()),
            payout_destinations: PayoutDestinationsClient(http.clone()),
            payouts: PayoutsClient(http.clone()),
            analytics: AnalyticsClient(http.clone()),
            health: HealthClient(http.clone()),
            http,
        }
    }

    /// Uses this token from now on, or none. `auth.login` does it for you.
    pub fn set_auth_token(&self, token: Option<&str>) {
        self.http.set_auth_token(token);
    }
}
