//! What "the same script" means for a Fountain file: equality on everything Fountain can express.

use scriptcraft_doc::{Para, Script};

/// A paragraph `write` leaves out: no text, no synopsis and no outline point to carry.
pub(crate) fn droppable(p: &Para) -> bool {
    p.text.trim().is_empty() && p.summary.is_empty() && p.structure.is_empty()
}

/// The paragraphs that can reach a file, in order.
pub(crate) fn effective(s: &Script) -> Vec<&Para> {
    s.paras.iter().filter(|p| !droppable(p)).collect()
}

/// Equality on the fields a paragraph block carries. Production tags, alternates, revision marks,
/// locked pages, omission and tracked changes have no Fountain form and are ignored; notes
/// compare by text because Fountain keeps no anchor offset. Bookmarks and beat links live in the
/// board block, not in the paragraph's block: see [`para_eq`].
pub(crate) fn para_eq_body(a: &Para, b: &Para) -> bool {
    a.element == b.element
        && same_text(a, b)
        && a.scene_number == b.scene_number
        && a.dual == b.dual
        && a.summary == b.summary
        && a.spans == b.spans
        && a.color == b.color
        && a.tags == b.tags
        && a.structure == b.structure
        && a.notes.iter().map(|n| &n.text).eq(b.notes.iter().map(|n| &n.text))
}

/// Verse lines of the speeches of `script` that a Fountain file cannot hold: empty ones (a leading or
/// trailing break included) and ones with blanks around them. A parsed script has none, so each is
/// the author's typing.
pub(crate) fn verse_blanks(script: &Script) -> usize {
    let speeches = script.paras.iter().filter(|p| p.element.keeps_line_breaks() && p.text.contains('\n'));
    speeches.flat_map(|p| p.text.split('\n')).filter(|l| l.is_empty() || l.trim().len() != l.len()).count()
}

/// Equal text; for a speech without styles also when only the empty verse lines and the blanks
/// around lines differ, which a Fountain file cannot hold (a pending Shift+Enter, for one).
fn same_text(a: &Para, b: &Para) -> bool {
    let lines = |t: &'_ str| t.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect::<Vec<_>>();
    a.text == b.text || (a.element.keeps_line_breaks() && a.spans.is_empty() && b.spans.is_empty() && lines(&a.text) == lines(&b.text))
}

/// [`para_eq_body`] plus the bookmark and beat links.
pub(crate) fn para_eq(a: &Para, b: &Para) -> bool {
    para_eq_body(a, b) && a.bookmark == b.bookmark && a.beats == b.beats
}

/// `Ok` when two scripts read the same on everything Fountain can express; `Err` names the first
/// difference.
pub(crate) fn script_eq(a: &Script, b: &Script) -> Result<(), String> {
    if a.title != b.title {
        return Err("title page differs".into());
    }
    if a.structure_tail != b.structure_tail {
        return Err("outline tail differs".into());
    }
    if a.board != b.board {
        return Err("beat board differs".into());
    }
    let (pa, pb) = (effective(a), effective(b));
    if let Some(i) = (0..pa.len().min(pb.len())).find(|&i| !para_eq(pa[i], pb[i])) {
        return Err(format!("paragraph {i} differs ({:?} {:?} vs {:?} {:?})", pa[i].element, short(&pa[i].text), pb[i].element, short(&pb[i].text)));
    }
    if pa.len() != pb.len() {
        return Err(format!("{} paragraphs vs {}", pa.len(), pb.len()));
    }
    Ok(())
}

fn short(s: &str) -> String {
    s.chars().take(40).collect()
}
