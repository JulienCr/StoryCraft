//! Spike for ADR-005: the `AiProvider` contract, the output-to-proposal validation pipeline, the gateway
//! (local-only, consent, budget, audit) and a `claude -p` adapter exercised against a fake CLI.
//!
//! Not production code, and no network: the only process it spawns is `fake-claude`.

pub mod claude_cli;
pub mod diff;
pub mod doc;
pub mod gateway;
pub mod pack;
pub mod prompt;
pub mod proposal;
pub mod provider;
pub mod sim;
pub mod wire;
