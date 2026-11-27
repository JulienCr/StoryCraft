//! A stand-in for the ADR-001 registry: it follows the script, it is never rolled back by undo.
//!
//! Block ids ride in `Para::bookmark`, as in the ADR-001 probe. Tombstones and the event journal
//! only grow; the live set is read from the script.

use std::collections::BTreeMap;

use scriptcraft_doc::Script;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Deleted(String),
    Revived(String),
    /// A tombstoned id came back with other text: nothing is attached.
    Conflict(String),
}

#[derive(Clone, Debug, Default)]
pub struct Registry {
    tombstones: BTreeMap<String, String>,
    pub events: Vec<Event>,
}

fn fingerprint(text: &str) -> String {
    let hex: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    format!("v1:{hex}")
}

fn blocks(s: &Script) -> BTreeMap<String, String> {
    s.paras.iter().filter_map(|p| Some((p.bookmark.clone()?, fingerprint(&p.text)))).collect()
}

impl Registry {
    /// Compare two script states: vanished ids get a tombstone, tombstoned ids that reappear with
    /// the same fingerprint are revived. Used after commands and after every undo or redo.
    pub fn follow(&mut self, old: &Script, new: &Script) {
        let (before, after) = (blocks(old), blocks(new));
        for (id, fp) in &before {
            if !after.contains_key(id) {
                self.tombstones.insert(id.clone(), fp.clone());
                self.events.push(Event::Deleted(id.clone()));
            }
        }
        for (id, fp) in &after {
            let Some(last) = self.tombstones.get(id) else { continue };
            if last == fp {
                self.tombstones.remove(id);
                self.events.push(Event::Revived(id.clone()));
            } else {
                self.events.push(Event::Conflict(id.clone()));
            }
        }
    }

    pub fn is_tombstoned(&self, id: &str) -> bool {
        self.tombstones.contains_key(id)
    }

    /// No id is both live in `s` and tombstoned.
    pub fn consistent_with(&self, s: &Script) -> bool {
        blocks(s).keys().all(|id| !self.tombstones.contains_key(id))
    }
}
