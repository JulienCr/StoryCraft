#![allow(dead_code)]

use scriptcraft_doc::{Element, Para, Script};
use serde_json::{Value, json};
use storycraft_undo_spike::{Patch, ProjectDb, StorySession, StoryState};

pub fn block(element: Element, id: &str, text: &str) -> Para {
    let mut p = Para::new(element, text);
    p.bookmark = Some(id.to_string());
    p
}

/// Two scenes; "Clara" appears in cues, action and dialogue.
pub fn script() -> Script {
    Script::from_paras(vec![
        block(Element::SceneHeading, "h1", "INT. CAVE - NIGHT"),
        block(Element::Action, "a1", "Clara enters. Marc waits."),
        block(Element::Character, "c1", "CLARA"),
        block(Element::Dialogue, "d1", "Is anyone here?"),
        block(Element::Character, "c2", "MARC"),
        block(Element::Dialogue, "d2", "Clara, wait."),
        block(Element::SceneHeading, "h2", "EXT. ROOF - DAY"),
        block(Element::Action, "a2", "Clara and Marc stand."),
    ])
    .expect("fixture script")
}

fn note(block: &str, start: usize, end: usize, quote: &str) -> Value {
    json!({"block": block, "start": start, "end": end, "quote": quote, "status": "resolved"})
}

/// Seed rows: two characters, four notes, two scene cards.
pub fn seed(state: &StoryState) -> Vec<Patch> {
    vec![
        state.patch("characters", "clara", Some(json!({"name": "Clara", "aliases": ["Clarou"]}))),
        state.patch("characters", "marc", Some(json!({"name": "Marc", "aliases": []}))),
        state.patch("notes", "n1", Some(note("a1", 0, 5, "Clara"))),
        state.patch("notes", "n2", Some(note("a1", 14, 18, "Marc"))),
        state.patch("notes", "n3", Some(note("d2", 0, 5, "Clara"))),
        state.patch("notes", "n4", Some(note("a1", 2, 8, "ara en"))),
        state.patch("cards", "h1", Some(json!({"synopsis": "Clara finds the cave"}))),
        state.patch("cards", "h2", Some(json!({"synopsis": "The roof"}))),
    ]
}

/// A session over a database that already holds the seed rows.
pub fn project() -> (StorySession, ProjectDb) {
    let s = script();
    let mut db = ProjectDb::create(&storycraft_undo_spike::script_text(&s));
    db.seed(&seed(&StoryState::default()));
    let sess = StorySession::new(s, db.load_state(), db.revision());
    (sess, db)
}

pub fn view(s: &Script) -> Vec<(String, String)> {
    s.paras.iter().map(|p| (format!("{:?}", p.element), p.text.clone())).collect()
}

pub fn text_of(s: &Script, id: &str) -> String {
    s.paras.iter().find(|p| p.bookmark.as_deref() == Some(id)).map(|p| p.text.clone()).unwrap_or_default()
}

/// Type one character at the end of the last paragraph, as the keyboard does.
pub fn type_char(s: &mut StorySession, c: &str) {
    s.edit("Type Text", true, |sc| {
        let end = sc.end();
        sc.insert_text(end, c).map(|_| ()).map_err(|e| e.to_string())
    })
    .expect("type");
}
