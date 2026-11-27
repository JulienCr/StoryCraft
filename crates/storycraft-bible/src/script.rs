//! Reading a `scriptcraft_doc::Script` for the bible: scenes, cues and name mentions.

use scriptcraft_doc::{Element, Script};

use crate::model::SceneRef;

/// The scene index of every paragraph (`None` before the first heading).
pub(crate) fn scene_of_paras(script: &Script) -> Vec<Option<usize>> {
    let mut current: Option<usize> = None;
    script
        .paras
        .iter()
        .map(|p| {
            if p.element == Element::SceneHeading {
                current = Some(current.map_or(0, |c| c + 1));
            }
            current
        })
        .collect()
}

/// The id of scene `index`: the block id of its heading, when the script carries identities.
pub fn scene_ref_of(script: &Script, index: usize) -> Option<SceneRef> {
    let heading = script.paras.iter().enumerate().filter(|(_, p)| p.element == Element::SceneHeading).nth(index)?.0;
    script.block_id(heading).map(|id| SceneRef(id.to_string()))
}

/// The index of the scene whose heading block id is `scene`.
pub fn scene_index_of(script: &Script, scene: &SceneRef) -> Option<usize> {
    script
        .paras
        .iter()
        .enumerate()
        .filter(|(_, p)| p.element == Element::SceneHeading)
        .position(|(i, _)| script.block_id(i).is_some_and(|id| id.to_string() == scene.0))
}

/// Byte range of the name inside a cue: no leading space, no `(V.O.)` extension, no dual-dialogue `^`.
pub(crate) fn cue_name_range(text: &str) -> Option<(usize, usize)> {
    let head = text.split('(').next().unwrap_or("");
    let start = head.len() - head.trim_start().len();
    let end = start + head.trim_start().trim_end().trim_end_matches('^').trim_end().len();
    (end > start).then_some((start, end))
}

fn lower(c: char) -> String {
    c.to_lowercase().collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || ('\u{300}'..='\u{36f}').contains(&c)
}

/// Whole-word, case-insensitive hits of `needle` in `text`, as byte ranges.
pub(crate) fn find_words(text: &str, needle: &str) -> Vec<(usize, usize)> {
    let wanted: Vec<String> = needle.chars().map(lower).collect();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut hits = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let end_ix = i + wanted.len();
        let same = !wanted.is_empty() && end_ix <= chars.len() && chars[i..end_ix].iter().zip(&wanted).all(|((_, c), w)| lower(*c) == *w);
        let bounded = same && !(i > 0 && is_word(chars[i - 1].1)) && !chars.get(end_ix).is_some_and(|(_, c)| is_word(*c));
        if bounded {
            hits.push((chars[i].0, chars.get(end_ix).map_or(text.len(), |(b, _)| *b)));
            i = end_ix;
        } else {
            i += 1;
        }
    }
    hits
}

/// A bounded excerpt of a paragraph for previews.
pub(crate) fn excerpt(text: &str) -> String {
    text.chars().take(120).collect()
}
