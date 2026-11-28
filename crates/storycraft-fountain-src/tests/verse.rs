//! Verse: a speech is one paragraph whose lines are hard breaks, and the source patch stays minimal.
mod common;

use common::*;
use scriptcraft_doc::Element;
use storycraft_fountain_src::{PatchFault, SaveOutcome};

const SPEECH: &str = "INT. SALON - NUIT\n\nCLARA\nQuand je vous aurai dit ce que je viens de voir,\nVous comprendrez, Monsieur, l'effroi qui me dévore ;\nLe jardin s'est tu, la nuit tombe sur le soir,\nEt personne, ici-bas, ne m'écoute plus encore.\n\nARMAND\nSoit.\n";

fn speech_index(s: &scriptcraft_doc::Script) -> usize {
    s.paras.iter().position(|p| p.element == Element::Dialogue && p.text.contains('\n')).expect("a multi-line speech")
}

#[test]
fn an_alexandrine_speech_is_one_paragraph_and_the_file_comes_back_byte_identical() {
    for (name, bytes) in variants(SPEECH) {
        let doc = open(&bytes);
        let s = doc.script();
        assert_eq!(s.paras.iter().filter(|p| p.element == Element::Dialogue).count(), 2, "{name}");
        assert_eq!(s.paras[speech_index(s)].text.split('\n').count(), 4, "{name}");
        assert!(matches!(doc.save(s), SaveOutcome::Unchanged), "{name}");
        assert_eq!(doc.original_bytes(), bytes.as_slice(), "{name}");
    }
}

#[test]
fn editing_one_verse_line_changes_only_that_line() {
    let src = "INT. SALON - NUIT\n\nCLARA\n    Vers un, avec   \nVers deux\n\tVers trois  \nVers quatre\n\nARMAND\nSoit.\n";
    for (name, bytes) in variants(src) {
        let doc = open(&bytes);
        let at = speech_index(doc.script());
        let mut new = doc.script().clone();
        new.paras[at].text = new.paras[at].text.replace("Vers deux", "Vers deux, modifié");
        let p = patched(doc.save(&new));
        let out = String::from_utf8(p.bytes.clone()).unwrap();
        let eol = if name.contains("crlf") { "\r\n" } else { "\n" };
        let want = String::from_utf8(bytes.clone()).unwrap().replace("Vers deux", "Vers deux, modifié");
        assert_eq!(out, want, "{name}: only the edited verse line changes, indentation and trailing spaces elsewhere stay");
        assert!(out.contains(&format!("    Vers un, avec   {eol}")), "{name}");
        assert!(p.blocks.iter().all(|b| b.text_range.len() < 40), "{name}: {:?}", p.blocks);
        assert!(p.normalizations.is_empty(), "{name}: {:?}", p.normalizations);
    }
}

#[test]
fn a_tight_patch_that_does_not_verify_is_retried_untightened() {
    let src = "INT. SALON - NUIT\n\nCLARA\n    Vers un, avec   \nVers deux\n\nARMAND\nSoit.\n";
    let doc = open_str(src);
    let at = speech_index(doc.script());
    let mut new = doc.script().clone();
    new.paras[at].text = new.paras[at].text.replace("Vers deux", "Vers deux, modifié");
    let tight = patched(doc.save(&new));
    assert!(String::from_utf8(tight.bytes).unwrap().contains("    Vers un, avec   \n"), "the tight patch keeps the old line");
    let p = patched(doc.save_with_injected_fault(&new, PatchFault::BreakTightPatch));
    let out = String::from_utf8(p.bytes).unwrap();
    assert!(!out.contains("INJECTED PATCH"), "{out}");
    assert_eq!(
        out, "INT. SALON - NUIT\n\nCLARA\nVers un, avec\nVers deux, modifié\n\nARMAND\nSoit.\n",
        "the whole block is rewritten once the retry runs"
    );
}

#[test]
fn adding_a_break_inside_a_speech_patches_and_reads_back() {
    let doc = open_str(SPEECH);
    let at = speech_index(doc.script());
    let mut new = doc.script().clone();
    new.paras[at].text = new.paras[at].text.replace("Monsieur, l'effroi", "Monsieur,\nl'effroi");
    let out = String::from_utf8(patched(doc.save(&new)).bytes).unwrap();
    assert!(out.contains("Vous comprendrez, Monsieur,\nl'effroi qui me dévore ;\nLe jardin"), "{out}");
    assert!(reads_as(out.as_bytes(), &new));
}

#[test]
fn a_pending_line_break_at_the_end_still_patches() {
    let doc = open_str(SPEECH);
    let at = speech_index(doc.script());
    let mut new = doc.script().clone();
    new.paras[at].text.push('\n');
    match doc.save(&new) {
        SaveOutcome::Unchanged => {}
        other => {
            let p = patched(other);
            assert!(String::from_utf8(p.bytes).unwrap().contains("encore.\n\nARMAND"));
        }
    }
    let mut new = doc.script().clone();
    new.paras[at].text = new.paras[at].text.replace("sur le soir,\n", "sur le soir,\n\n");
    assert!(!matches!(doc.save(&new), SaveOutcome::Fallback { .. }), "an empty verse line is dropped, not a fallback");
}

#[test]
fn blanks_a_file_cannot_hold_are_counted_for_the_author() {
    let doc = open_str(SPEECH);
    let at = speech_index(doc.script());
    assert_eq!(storycraft_fountain_src::verse_blanks_dropped(doc.script()), 0, "a parsed script has none");
    let mut new = doc.script().clone();
    new.paras[at].text = format!("\n{}\n\n  indented\n", new.paras[at].text);
    // A leading break, a doubled break, an indented line and a trailing break.
    assert_eq!(storycraft_fountain_src::verse_blanks_dropped(&new), 4);
    new.paras[at].text = "single line  ".into();
    assert_eq!(storycraft_fountain_src::verse_blanks_dropped(&new), 0, "only speeches with hard breaks");
}

#[test]
fn a_verse_line_in_parentheses_is_not_read_as_a_direction() {
    let doc = open_str("INT. A - DAY\n\nBOB\nPremier vers\nSecond vers\n\nNext.\n");
    let at = speech_index(doc.script());
    let mut new = doc.script().clone();
    new.paras[at].text = "Premier vers\n(aparté)".into();
    let out = String::from_utf8(patched(doc.save(&new)).bytes).unwrap();
    let back = scriptcraft_fountain::parse(&out);
    assert_eq!(back.paras[at].text, "Premier vers\n(aparté)");
    assert_eq!(back.paras[at].element, Element::Dialogue);
}
