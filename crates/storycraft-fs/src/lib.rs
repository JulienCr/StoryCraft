//! Durable file primitives for StoryCraft.
//!
//! [`atomic_write`] replaces a file so that a crash leaves the old or the new bytes, never a mix
//! (ADR-003 section 10.3). [`PristineStore`] keeps the original of a Fountain file before a lossy
//! save, outside any backup rotation (ADR-002 section 7.3).

mod durable;
mod pristine;

#[cfg(feature = "fault-injection")]
pub use durable::fault;
pub use durable::{Stage, WriteError, atomic_write, atomic_write_with, replace, sha256_hex, sync_dir};
pub use pristine::{Kept, PristineEntry, PristineStore};
