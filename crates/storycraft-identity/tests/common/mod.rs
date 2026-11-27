#![allow(dead_code)]

pub mod edits;

use scriptcraft_doc::{BlockId, Script};
use storycraft_fountain_src::SourceDoc;
use storycraft_identity::{Reconciliation, Resolution, SavedMapping};

pub fn parse(src: &str) -> Script {
    SourceDoc::open(src.as_bytes()).expect("utf-8 fixture").script().clone()
}

/// Give every paragraph the id `base + index`.
pub fn stamp_seq(s: &mut Script, base: u128) {
    for (i, p) in s.paras.iter_mut().enumerate() {
        p.id = Some(BlockId(base + i as u128));
    }
}

pub const BASE: u128 = 0x1000;

/// The script of `src` with sequential ids, and what a store would have saved for it.
pub fn saved(src: &str) -> (Script, SavedMapping) {
    let mut s = parse(src);
    stamp_seq(&mut s, BASE);
    let m = SavedMapping::from_script(&s, Vec::new());
    (s, m)
}

pub fn id(i: usize) -> BlockId {
    BlockId(BASE + i as u128)
}

pub fn scene(place: &str, action: &str, lines: &[(&str, &str)]) -> String {
    let mut s = format!("INT. {place} - JOUR\n\n{action}\n\n");
    for (who, what) in lines {
        s.push_str(&format!("{who}\n{what}\n\n"));
    }
    s
}

pub fn assigned(r: &Reconciliation) -> Vec<Option<BlockId>> {
    r.blocks.iter().map(|b| b.id).collect()
}

pub fn is_exact(r: &Reconciliation, j: usize) -> bool {
    matches!(r.blocks[j].resolution, Resolution::Exact)
}

pub fn is_ambiguous(r: &Reconciliation, j: usize) -> bool {
    matches!(r.blocks[j].resolution, Resolution::Ambiguous { .. })
}
