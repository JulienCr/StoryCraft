//! StoryCraft AI core (ADR-005): the narrow `AiProvider` contract, the bounded context pack, the validation of
//! an untrusted model answer into anchored proposals, and the gateway (ceiling, consent, budget, audit).
//!
//! No network and no dependency on the engine. Adapters live behind features; `claude-cli` spawns the user's
//! own CLI and is absent from distributed builds.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod audit;
pub mod budget;
#[cfg(feature = "claude-cli")]
pub mod claude_cli;
pub mod consent;
pub mod diff;
pub mod doc;
pub mod gateway;
pub mod pack;
pub mod prompt;
pub mod proposal;
pub mod provider;
pub mod settings;
pub mod sim;
pub mod wire;
