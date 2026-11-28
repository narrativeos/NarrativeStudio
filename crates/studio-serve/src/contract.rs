//! The vendored metric contract: the only artifact shared with LangFixer.

use serde_json::Value;

/// The contract JSON vendored from narrative-docs
/// (`architecture/studio-sidecar/metrics.v1.json`). Refresh with
/// `scripts/sync-studio-contract.sh`; never edit this copy in place.
pub const CONTRACT_JSON: &str = include_str!("../contract/metrics.v1.json");

/// Parsed contract. Panics only on a broken vendored file, which the
/// contract-align tests would hit first.
pub fn contract() -> Value {
    serde_json::from_str(CONTRACT_JSON).expect("vendored contract is valid JSON")
}

pub fn contract_version() -> String {
    contract()["contract_version"]
        .as_str()
        .unwrap_or("unknown")
        .to_string()
}
