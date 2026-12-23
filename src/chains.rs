use std::sync::Arc;

use crate::error::{invalid, Result};
use crate::http::HttpClient;
use crate::path::with_query;
use crate::requests::ChainFilters;
use crate::types::Blockchain;

#[derive(Clone)]
pub struct ChainsClient(pub(crate) Arc<HttpClient>);

impl ChainsClient {
    /// The active blockchains.
    pub async fn list(&self, filters: &ChainFilters) -> Result<Vec<Blockchain>> {
        self.0.get(&with_query("/blockchains", filters)?).await
    }
}

/// Picks one chain of `chains.list` by chain id (`"5042002"`) or by slug (`"arc"`, any case).
///
/// Fails when nothing matches, and when a slug matches a testnet and a mainnet.
pub fn resolve_chain<'a>(chains: &'a [Blockchain], reference: &str) -> Result<&'a Blockchain> {
    let raw = reference.trim();
    if raw.is_empty() {
        return invalid("resolve_chain: empty chain reference");
    }
    let by_id = crate::amounts::is_digits(raw);
    let matches: Vec<_> = chains
        .iter()
        .filter(|chain| match by_id {
            true => raw.parse() == Ok(chain.chain_id),
            false => chain.slug.eq_ignore_ascii_case(raw),
        })
        .collect();
    match matches[..] {
        [chain] => Ok(chain),
        [] => {
            let mut slugs: Vec<_> = chains.iter().map(|c| c.slug.as_str()).collect();
            slugs.sort_unstable();
            slugs.dedup();
            let kind = if by_id { "chain id" } else { "slug" };
            invalid(format!(
                "resolve_chain: no chain matches {kind} \"{raw}\". Available slugs: {}",
                slugs.join(", ")
            ))
        }
        _ => {
            let which: Vec<_> = matches
                .iter()
                .map(|c| format!("{} ({})", c.chain_id, c.network_type))
                .collect();
            invalid(format!(
                "resolve_chain: \"{raw}\" is ambiguous, it matches chains {}: \
                 filter the list by network_type or pass the chain id",
                which.join(", ")
            ))
        }
    }
}
