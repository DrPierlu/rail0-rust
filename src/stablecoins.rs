/// One stablecoin on one chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StablecoinInfo {
    pub symbol: &'static str,
    /// Checksummed contract address.
    pub address: &'static str,
    pub decimals: u32,
    /// Supports transferWithAuthorization (EIP-3009). Required by RAIL0.
    pub eip3009: bool,
    /// Supports permit (EIP-2612). Not used by RAIL0.
    pub eip2612: bool,
    /// A bridge-wrapped variant, which may support neither extension.
    pub bridged: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainStablecoins {
    /// e.g. `"base"` or `"arc-testnet"`.
    pub name: &'static str,
    pub chain_id: u64,
    pub tokens: &'static [StablecoinInfo],
}

/// Stablecoin addresses and capabilities by chain.
///
/// A convenience table, not the gateway's catalogue: `client.tokens.list` says what a payment can
/// use. Testnet lists are the tokens the RAIL0 deployment there accepts.
pub const STABLECOINS: &[ChainStablecoins] = &[
    ChainStablecoins {
        name: "ethereum",
        chain_id: 1,
        tokens: &[
            token(
                "USDC",
                "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48",
                6,
                true,
                false,
                false,
            ),
            token(
                "EURC",
                "0x1aBaEA1f7C830bD89Acc67eC4af516284b1bC33c",
                6,
                true,
                false,
                false,
            ),
            token(
                "PYUSD",
                "0x6c3ea9036406852006290770BEdFcAbA0e23A0e8",
                6,
                true,
                false,
                false,
            ),
            token(
                "USDT",
                "0xdAC17F958D2ee523a2206206994597C13D831ec7",
                6,
                false,
                false,
                false,
            ),
            token(
                "DAI",
                "0x6B175474E89094C44Da98b954EedeAC495271d0F",
                18,
                false,
                true,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "base",
        chain_id: 8453,
        tokens: &[
            token(
                "USDC",
                "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913",
                6,
                true,
                false,
                false,
            ),
            token(
                "EURC",
                "0x60a3E35Cc302bFA44Cb288Bc5a4F316Fdb1adb42",
                6,
                true,
                false,
                false,
            ),
            token(
                "USDbC",
                "0xd9aAEc86B65D86f6A7B5B1b0c42FFA531710b6CA",
                6,
                false,
                false,
                true,
            ),
        ],
    },
    ChainStablecoins {
        name: "polygon",
        chain_id: 137,
        tokens: &[
            token(
                "USDC",
                "0x3c499c542cEF5E3811e1192ce70d8cC03d5c3359",
                6,
                true,
                false,
                false,
            ),
            token(
                "USDC.e",
                "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174",
                6,
                true,
                false,
                true,
            ),
            token(
                "USDT",
                "0xc2132D05D31c914a87C6611C10748AEb04B58e8F",
                6,
                false,
                false,
                false,
            ),
            token(
                "DAI",
                "0x8f3Cf7ad23Cd3CaDbD9735AFf958023239c6A063",
                18,
                false,
                false,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "arbitrumOne",
        chain_id: 42161,
        tokens: &[
            token(
                "USDC",
                "0xaf88d065e77c8cC2239327C5EDb3A432268e5831",
                6,
                true,
                false,
                false,
            ),
            token(
                "USDC.e",
                "0xFF970A61A04b1cA14834A43f5dE4533eBDDB5CC8",
                6,
                false,
                false,
                true,
            ),
            token(
                "USDT",
                "0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9",
                6,
                false,
                false,
                false,
            ),
            token(
                "DAI",
                "0xDA10009cBd5D07dd0CeCc66161FC93D7c9000da1",
                18,
                false,
                true,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "optimism",
        chain_id: 10,
        tokens: &[
            token(
                "USDC",
                "0x0b2C639c533813f4Aa9D7837CAf62653d097Ff85",
                6,
                true,
                false,
                false,
            ),
            token(
                "USDC.e",
                "0x7F5c764cBc14f9669B88837ca1490cCa17c31607",
                6,
                false,
                false,
                true,
            ),
            token(
                "USDT",
                "0x94b008aA00579c1307B0EF2c499aD98a8ce58e58",
                6,
                false,
                false,
                false,
            ),
            token(
                "DAI",
                "0xDA10009cBd5D07dd0CeCc66161FC93D7c9000da1",
                18,
                false,
                true,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "avalanche",
        chain_id: 43114,
        tokens: &[
            token(
                "USDC",
                "0xB97EF9Ef8734C71904D8002F8b6Bc66Dd9c48a6E",
                6,
                true,
                false,
                false,
            ),
            token(
                "USDC.e",
                "0xA7D7079b0FEaD91F3e65f86E8915Cb59c1a4C664",
                6,
                false,
                false,
                true,
            ),
            token(
                "USDT",
                "0x9702230A8Ea53601f5cD2dc00fDBc13d4dF4A8c7",
                6,
                false,
                false,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "celo",
        chain_id: 42220,
        tokens: &[
            token(
                "USDC",
                "0xcebA9300f2b948710d2De3250b7Ad3e4aFb0e50a",
                6,
                true,
                false,
                false,
            ),
            token(
                "cUSD",
                "0x765DE816845861e75A25fCA122bb6898B8B1282a",
                18,
                true,
                false,
                false,
            ),
            token(
                "cEUR",
                "0xD8763CBa276a3738E6DE85b4b3bF5FDed6D6cA73",
                18,
                true,
                false,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "arc-testnet",
        chain_id: 5042002,
        tokens: &[
            token(
                "USDC",
                "0x3600000000000000000000000000000000000000",
                6,
                true,
                true,
                false,
            ),
            token(
                "EURC",
                "0x89B50855Aa3bE2F677cD6303Cec089B5F319D72a",
                6,
                true,
                true,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "celo-sepolia",
        chain_id: 11142220,
        tokens: &[
            token(
                "USDC",
                "0x01C5C0122039549AD1493B8220cABEdD739BC44E",
                6,
                true,
                true,
                false,
            ),
            token(
                "USD₮",
                "0xd077A400968890Eacc75cdc901F0356c943e4fDb",
                6,
                true,
                true,
                false,
            ),
        ],
    },
    ChainStablecoins {
        name: "ethereum-sepolia",
        chain_id: 11155111,
        tokens: &[
            token(
                "USDC",
                "0x1c7D4B196Cb0C7B01d743Fbc6116a902379C7238",
                6,
                true,
                true,
                false,
            ),
            token(
                "PYUSD",
                "0xCaC524BcA292aaade2DF8A05cC58F0a65B1B3bB9",
                6,
                true,
                true,
                false,
            ),
        ],
    },
];

const fn token(
    symbol: &'static str,
    address: &'static str,
    decimals: u32,
    eip3009: bool,
    eip2612: bool,
    bridged: bool,
) -> StablecoinInfo {
    StablecoinInfo {
        symbol,
        address,
        decimals,
        eip3009,
        eip2612,
        bridged,
    }
}

/// The entry of a chain, by its name in [`STABLECOINS`].
pub fn chain_info(chain: &str) -> Option<&'static ChainStablecoins> {
    STABLECOINS.iter().find(|c| c.name == chain)
}

/// The chain's tokens that support EIP-3009. Empty for an unknown chain.
pub fn eip3009_tokens(chain: &str) -> Vec<StablecoinInfo> {
    tokens_with(chain, |t| t.eip3009)
}

/// The chain's tokens that support EIP-2612. Empty for an unknown chain.
pub fn eip2612_tokens(chain: &str) -> Vec<StablecoinInfo> {
    tokens_with(chain, |t| t.eip2612)
}

fn tokens_with(chain: &str, keep: impl Fn(&StablecoinInfo) -> bool) -> Vec<StablecoinInfo> {
    let tokens = chain_info(chain).map_or(&[][..], |c| c.tokens);
    tokens.iter().copied().filter(keep).collect()
}
