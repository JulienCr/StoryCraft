//! Minimal stand-in for the identified document of ADR-001 / ADR-003: blocks with opaque ids and a revision.

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub block_id: String,
    pub scene_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    pub document_id: String,
    pub revision: u64,
    pub blocks: Vec<Block>,
}

impl Doc {
    pub fn block(&self, block_id: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.block_id == block_id)
    }

    pub fn block_mut(&mut self, block_id: &str) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|b| b.block_id == block_id)
    }
}

/// Lowercase hex SHA-256 of a text, the hash recorded as `expected_text_hash` (AI-030).
pub fn text_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
