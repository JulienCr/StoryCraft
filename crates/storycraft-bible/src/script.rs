//! Reading a `scriptcraft_doc::Script` for the bible: scenes, cues and name mentions.

use scriptcraft_doc::{Element, Script};
use unicode_normalization::UnicodeNormalization;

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

/// Whether `c` composes with `prev` into one Hangul syllable (lead + vowel, or open syllable/vowel + tail).
fn hangul_joins(prev: char, c: char) -> bool {
    let lead_vowel = ('\u{1100}'..='\u{1112}').contains(&prev) && ('\u{1161}'..='\u{1175}').contains(&c);
    let open_syllable = ('\u{ac00}'..='\u{d7a3}').contains(&prev) && (prev as u32 - 0xac00).is_multiple_of(28);
    let vowel = ('\u{1161}'..='\u{1175}').contains(&prev);
    lead_vowel || (('\u{11a8}'..='\u{11c2}').contains(&c) && (open_syllable || vowel))
}

/// The NFC characters of `text`, each with the byte range of the original cluster (a base character and
/// its combining marks) it came from, so a match can be mapped back to the text as written.
fn nfc_chars(text: &str) -> Vec<(char, usize, usize)> {
    let mut clusters: Vec<(usize, usize)> = Vec::new();
    let mut prev: Option<char> = None;
    for (i, c) in text.char_indices() {
        match clusters.last_mut() {
            Some(last) if ('\u{300}'..='\u{36f}').contains(&c) || prev.is_some_and(|p| hangul_joins(p, c)) => last.1 = i + c.len_utf8(),
            _ => clusters.push((i, i + c.len_utf8())),
        }
        prev = Some(c);
    }
    clusters.into_iter().flat_map(|(s, e)| text[s..e].nfc().map(move |c| (c, s, e))).collect()
}

/// Whole-word, case-insensitive, normalization-insensitive hits of `needle` in `text`, as byte ranges of `text`.
pub(crate) fn find_words(text: &str, needle: &str) -> Vec<(usize, usize)> {
    let wanted: Vec<String> = needle.nfc().map(lower).collect();
    let chars = nfc_chars(text);
    let mut hits = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let end_ix = i + wanted.len();
        let same = !wanted.is_empty() && end_ix <= chars.len() && chars[i..end_ix].iter().zip(&wanted).all(|((c, ..), w)| lower(*c) == *w);
        let bounded = same && !(i > 0 && is_word(chars[i - 1].0)) && !chars.get(end_ix).is_some_and(|(c, ..)| is_word(*c));
        if bounded {
            hits.push((chars[i].1, chars[end_ix - 1].2));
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
