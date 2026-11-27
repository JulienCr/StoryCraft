#![allow(dead_code)]

use std::ops::Range;
use std::path::PathBuf;

use scriptcraft_doc::Script;
use scriptcraft_fountain::{parse, write};
use storycraft_fountain_src::{Normalization, RewrittenBlock, SaveOutcome, SourceDoc};

/// `(name, text)` of every `.fountain` file of the SC-002 corpus, sorted by name.
pub fn corpus() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../storycraft-corpus/fixtures");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .expect("corpus fixtures directory")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "fountain"))
        .map(|p| (p.file_stem().expect("stem").to_string_lossy().into_owned(), std::fs::read_to_string(&p).expect("fixture is UTF-8")))
        .collect();
    out.sort();
    assert!(out.len() >= 12, "the corpus lost fixtures: {}", out.len());
    out
}

pub fn crlf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "\r\n")
}

pub fn bom(s: &str) -> String {
    format!("\u{feff}{s}")
}

/// LF, CRLF, BOM, BOM+CRLF and no-final-newline variants of `src`.
pub fn variants(src: &str) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("lf", src.as_bytes().to_vec()),
        ("crlf", crlf(src).into_bytes()),
        ("bom", bom(src).into_bytes()),
        ("bom+crlf", bom(&crlf(src)).into_bytes()),
        ("no-final-newline", src.trim_end_matches('\n').as_bytes().to_vec()),
    ]
}

pub fn open(bytes: &[u8]) -> SourceDoc {
    SourceDoc::open(bytes).expect("valid UTF-8")
}

pub fn open_str(s: &str) -> SourceDoc {
    open(s.as_bytes())
}

/// Append a marker to paragraph `i` (uppercase for elements that are written in capitals).
pub fn edited(s: &Script, i: usize) -> Script {
    let mut n = s.clone();
    if n.paras[i].text.is_empty() {
        n.paras[i].text = "Edited text.".into();
        return n;
    }
    let suffix = if n.paras[i].element.uppercase() { " EDITED" } else { " edited" };
    if n.paras[i].element == scriptcraft_doc::Element::Parenthetical && n.paras[i].text.ends_with(')') {
        let at = n.paras[i].text.len() - 1;
        n.paras[i].text.insert_str(at, suffix);
    } else {
        n.paras[i].text.push_str(suffix);
    }
    n
}

pub fn find_para(s: &Script, needle: &str) -> usize {
    s.paras.iter().position(|p| p.text.contains(needle)).unwrap_or_else(|| panic!("no paragraph contains {needle:?}"))
}

pub struct Patch {
    pub bytes: Vec<u8>,
    pub blocks: Vec<RewrittenBlock>,
    pub normalizations: Vec<Normalization>,
}

pub fn patched(out: SaveOutcome) -> Patch {
    match out {
        SaveOutcome::Patched { bytes, rewritten_blocks, normalizations } => Patch { bytes, blocks: rewritten_blocks, normalizations },
        other => panic!("expected Patched, got {}", describe(&other)),
    }
}

pub fn describe(o: &SaveOutcome) -> String {
    match o {
        SaveOutcome::Fallback { reason, losses, .. } => format!("Fallback {{ reason: {reason:?}, losses: {losses:?} }}"),
        SaveOutcome::Patched { rewritten_blocks, .. } => format!("Patched {{ blocks: {rewritten_blocks:?} }}"),
        other => format!("{other:?}"),
    }
}

/// Smallest range of `a` that differs from `b` once the common prefix and suffix are removed.
pub fn diff_span(a: &[u8], b: &[u8]) -> Range<usize> {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count().min(a.len() - pre).min(b.len() - pre);
    pre..a.len() - suf
}

/// Whether the file's decoded text, read again, gives the same paragraphs as `want`.
pub fn reads_as(bytes: &[u8], want: &Script) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let got = parse(text);
    let canon = |s: &Script| s.paras.iter().filter(|p| !p.text.trim().is_empty()).map(|p| (p.element, p.text.clone())).collect::<Vec<_>>();
    canon(&got) == canon(want)
}

/// A full canonical write, for comparison.
pub fn full_write(s: &Script) -> String {
    write(s)
}

/// Edit several paragraphs at once (see [`edited`]).
pub fn edited_many(s: &Script, at: &[usize]) -> Script {
    at.iter().fold(s.clone(), |acc, &i| edited(&acc, i))
}

/// Whether every byte of `original` outside the rewritten blocks is still in `new`, in order:
/// the first and last stretches exactly at the start and end, the ones between found in sequence.
/// `blocks` hold ranges of the decoded text, `bom` is the length of the BOM bytes.
pub fn outside_identical(original: &[u8], bom: usize, new: &[u8], blocks: &[RewrittenBlock]) -> Result<(), String> {
    let mut ranges: Vec<Range<usize>> = blocks.iter().map(|b| b.text_range.start + bom..b.text_range.end + bom).collect();
    ranges.sort_by_key(|r| r.start);
    let mut gaps: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    for r in &ranges {
        if r.start < at {
            continue;
        }
        gaps.push(&original[at..r.start]);
        at = r.end;
    }
    gaps.push(&original[at..]);
    if !new.starts_with(gaps[0]) {
        return Err("bytes before the first rewritten block changed".into());
    }
    if gaps.len() > 1 && !new.ends_with(gaps[gaps.len() - 1]) {
        return Err("bytes after the last rewritten block changed".into());
    }
    let (mut pos, end) = (gaps[0].len(), new.len() - gaps[gaps.len() - 1].len().min(new.len()));
    for (i, g) in gaps.iter().enumerate().take(gaps.len().saturating_sub(1)).skip(1) {
        let Some(found) = new[pos..end.max(pos)].windows(g.len().max(1)).position(|w| w == *g) else {
            return Err(format!("untouched stretch {i} ({} bytes) is not intact", g.len()));
        };
        pos += found + g.len();
    }
    Ok(())
}
