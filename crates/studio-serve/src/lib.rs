//! Studio sidecar: the document-level metrics surface LangFixer may call as an
//! optional enhancement (the nlp sidecar pattern — nothing in NarrativeStudio
//! depends on LangFixer, and nothing in LangFixer may hard-require this crate).
//!
//! This crate defines no new metric. Every number on the wire is a mapping from
//! an existing `studio-analysis` stat onto a metric id in
//! `contract/metrics.v1.json` (vendored from narrative-docs, refreshed by
//! `scripts/sync-studio-contract.sh`; the contract JSON is the single source of
//! truth and the alignment tests on both sides read it).
//!
//! Two rules hold on every path: the sidecar answers with numbers and formula
//! metadata only — verdict wording belongs to the host — and `report_only`
//! metrics never feed a findings path.

pub mod api;
pub mod contract;
pub mod server;
pub mod metrics;
pub mod report;
