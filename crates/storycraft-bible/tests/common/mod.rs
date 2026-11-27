#![allow(dead_code)]

use std::path::Path;

use scriptcraft_doc::{BlockId, Element, Para, Script};
use storycraft_bible::{Bible, Character, EntityRef, Fact, SceneRef};
use storycraft_project::{IdentityRows, OpenOptions, Project, SaveOptions, SaveRequest, SidePatch};

pub const DOC: &str = "ep1";

pub fn new_project(dir: &Path) -> Project {
    let mut p = Project::create(dir, "proj-1", "Test").unwrap();
    p.register_document(DOC, "scripts/ep1.fountain").unwrap();
    p
}

/// Save `patches` as the next revision of the document, the way an action followed by Ctrl+S does.
pub fn save(p: &mut Project, patches: Vec<SidePatch>) {
    let rev = p.doc_state(DOC).unwrap().revision;
    let req = SaveRequest::new(b"INT. CAFE - JOUR\n".to_vec(), IdentityRows::default()).with_patches(patches);
    p.save(DOC, rev, &req, &SaveOptions::default()).unwrap();
}

/// A later session: close, open, recover, load.
pub fn reopen(dir: &Path) -> (Project, Bible) {
    let mut p = Project::open(dir, &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    let bible = Bible::load(&p).unwrap();
    (p, bible)
}

/// The undo of an action: the inverse patches, played backwards (ADR-004 decision 1).
pub fn undo(patches: &[SidePatch]) -> Vec<SidePatch> {
    patches.iter().rev().map(SidePatch::inverse).collect()
}

/// Run an action's patches against both the store and the in-memory copy.
pub fn commit(p: &mut Project, bible: &mut Bible, patches: Vec<SidePatch>) {
    bible.apply(&patches).unwrap();
    save(p, patches);
}

pub fn character(id: &str, name: &str) -> Character {
    Character::new(id, name)
}

pub fn fact(id: &str, subject: &str, predicate: &str, value: &str) -> Fact {
    Fact::new(id, EntityRef::character(subject), predicate, value)
}

pub fn script(lines: &[(Element, &str)]) -> Script {
    let paras = lines.iter().map(|(e, t)| Para::new(*e, *t)).collect();
    let mut s = Script::from_paras(paras).unwrap();
    for i in 0..s.paras.len() {
        if s.paras[i].element == Element::SceneHeading {
            s.set_block_id(i, Some(BlockId(0x1000 + i as u128)));
        }
    }
    s
}

pub fn scene_id(para: usize) -> SceneRef {
    SceneRef(BlockId(0x1000 + para as u128).to_string())
}

/// Two scenes: Clara and Marc in the first, Clara alone (off screen) in the second.
pub fn cafe_script() -> Script {
    script(&[
        (Element::SceneHeading, "INT. CAFE - JOUR"),
        (Element::Action, "Clara pose sa tasse. Une rose sur la table. Marc-Antoine observe. CLARA sourit."),
        (Element::Character, "CLARA"),
        (Element::Dialogue, "Tu viens, Marc ?"),
        (Element::Character, "MARC"),
        (Element::Dialogue, "Clara, attends."),
        (Element::SceneHeading, "EXT. RUE - NUIT"),
        (Element::Action, "Marc suit Clara."),
        (Element::Character, "CLARA (V.O.)"),
        (Element::Dialogue, "Je pars."),
    ])
}

/// A bible holding Clara and Marc, saved.
pub fn clara_and_marc(p: &mut Project) -> Bible {
    let mut bible = Bible::empty();
    for c in [character("c-clara", "Clara"), character("c-marc", "Marc")] {
        let patches = bible.create_character(c).unwrap();
        commit(p, &mut bible, patches);
    }
    bible
}
