//! Spike for ADR-002: save a Fountain file by patching only the source blocks whose paragraphs
//! changed. A StoryCraft-owned segmenter indexes the original text; the upstream parser stays the
//! only grammar and is used to validate the alignment and every patch (no upstream change).

#[macro_use]
#[path = "fidelity_corpus.rs"]
mod corpus;

use std::ops::Range;

use scriptcraft_doc::{Element, Para, Script};
use scriptcraft_fountain::{parse, write};

const REALISTIC: &str = include_str!("../../fixtures/fidelity/realistic-fr.fountain");

// ---------------------------------------------------------------- segmenter

#[derive(Debug, Clone)]
struct Region {
    range: Range<usize>,
    boneyard: bool,
    terminated: bool,
}

fn find(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    b.get(from..)?.windows(pat.len()).position(|w| w == pat).map(|p| p + from)
}

/// Boneyards and notes as the upstream parser removes them: they may span blank lines.
fn regions(s: &str) -> Vec<Region> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i..].starts_with(b"/*") {
            let end = find(b, i + 2, b"*/").map(|j| j + 2);
            out.push(Region { range: i..end.unwrap_or(b.len()), boneyard: true, terminated: end.is_some() });
            match end {
                Some(e) => i = e,
                None => break,
            }
        } else if b[i..].starts_with(b"[[") {
            let (mut k, mut end) = (i + 2, None);
            while k < b.len() {
                if b[k..].starts_with(b"/*") {
                    match find(b, k + 2, b"*/") {
                        Some(j) => k = j + 2,
                        None => break,
                    }
                } else if b[k..].starts_with(b"]]") {
                    end = Some(k + 2);
                    break;
                } else {
                    k += 1;
                }
            }
            out.push(Region { range: i..end.unwrap_or(b.len()), boneyard: false, terminated: end.is_some() });
            match end {
                Some(e) => i = e,
                None => break,
            }
        } else {
            i += 1;
        }
    }
    out
}

fn split_lines(s: &str) -> Vec<Range<usize>> {
    let b = s.as_bytes();
    let (mut v, mut start, mut i) = (Vec::new(), 0, 0);
    while i < b.len() {
        match b[i] {
            b'\n' => {
                v.push(start..i + 1);
                start = i + 1;
                i += 1;
            }
            b'\r' => {
                let e = if b.get(i + 1) == Some(&b'\n') { i + 2 } else { i + 1 };
                v.push(start..e);
                start = e;
                i = e;
            }
            _ => i += 1,
        }
    }
    if start < b.len() {
        v.push(start..b.len());
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attach {
    /// Belongs to the next paragraph (own-line note, section and its synopsis).
    Pre,
    /// Belongs to the previous paragraph (synopsis, colour and tags notes).
    Post,
    /// Never owned: kept verbatim (boneyard, page break, title page, unknown).
    Free,
}

#[derive(Debug, Clone)]
struct Seg {
    range: Range<usize>,
    blank: bool,
    /// Paragraphs the upstream parser reads from this block alone.
    paras: usize,
    attach: Attach,
}

/// A paragraph-bearing block with the zero-paragraph blocks that belong to it.
#[derive(Debug, Clone)]
struct Unit {
    segs: Range<usize>,
    paras: Range<usize>,
}

struct SourceMap {
    src: String,
    body_at: usize,
    eol: &'static str,
    segs: Vec<Seg>,
    units: Vec<Unit>,
    /// Err: the isolated block reads do not add up to the whole-file read.
    aligned: Result<(), String>,
    unterminated: Option<usize>,
}

fn core(p: &Para) -> String {
    format!("{:?}|{}|{:?}|{}|{:?}", p.element, p.text, p.scene_number, p.dual, p.spans)
}

fn visible(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for r in regions(text).iter().filter(|r| r.boneyard) {
        out.push_str(&text[at..r.range.start]);
        at = r.range.end;
    }
    out.push_str(&text[at..]);
    out
}

fn classify(text: &str, prev_pre_section: bool) -> Attach {
    let v = visible(text);
    let first = v.trim_start();
    let note_only = first.lines().filter(|l| !l.trim().is_empty()).all(|l| l.trim().starts_with("[[") && l.trim().ends_with("]]"));
    if first.is_empty() || first.starts_with("===") {
        Attach::Free
    } else if first.starts_with('#') {
        Attach::Pre
    } else if first.starts_with('=') {
        if prev_pre_section { Attach::Pre } else { Attach::Post }
    } else if note_only {
        if first.starts_with("[[color:") || first.starts_with("[[tags:") { Attach::Post } else { Attach::Pre }
    } else {
        Attach::Free
    }
}

impl SourceMap {
    fn new(raw: &str) -> SourceMap {
        let body_at = if raw.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
        let body = &raw[body_at..];
        let regs = regions(body);
        let unterminated = regs.iter().find(|r| !r.terminated).map(|r| r.range.start);
        let eol = match split_lines(body).first().map(|l| &body[l.clone()]) {
            Some(l) if l.ends_with("\r\n") => "\r\n",
            Some(l) if l.ends_with('\r') => "\r",
            _ => "\n",
        };
        let mut segs: Vec<Seg> = Vec::new();
        for l in split_lines(body) {
            let inside = regs.iter().any(|r| r.range.start < l.start && l.start < r.range.end);
            let blank = !inside && body[l.clone()].trim().is_empty();
            match segs.last_mut() {
                Some(s) if s.blank == blank => s.range.end = l.end,
                _ => segs.push(Seg { range: l, blank, paras: 0, attach: Attach::Free }),
            }
        }
        let full = parse(body);
        let mut aligned = Ok(());
        let (mut cursor, mut prev_pre_section) = (0, false);
        let (mut units, mut pending): (Vec<Unit>, Option<usize>) = (Vec::new(), None);
        for si in 0..segs.len() {
            if segs[si].blank {
                continue;
            }
            let text = &body[segs[si].range.clone()];
            let iso_src = if segs[si].range.start == 0 { text.to_string() } else { format!("\n{text}") };
            let iso = parse(&iso_src);
            let empty_default = iso.paras.len() == 1 && iso.paras[0].element == Element::Action && iso.paras[0].text.is_empty();
            let n = if empty_default { 0 } else { iso.paras.len() };
            let want: Vec<String> = full.paras.iter().skip(cursor).take(n).map(core).collect();
            let got: Vec<String> = iso.paras.iter().take(n).map(core).collect();
            if want != got && aligned.is_ok() {
                aligned = Err(format!("block {si} reads differently alone than in the file"));
            }
            segs[si].paras = n;
            if n > 0 {
                let start = pending.take().unwrap_or(si);
                units.push(Unit { segs: start..si + 1, paras: cursor..cursor + n });
                cursor += n;
                prev_pre_section = false;
                continue;
            }
            let is_title_page = segs[si].range.start == 0 && iso.title != scriptcraft_doc::TitlePage::default();
            let attach = if is_title_page { Attach::Free } else { classify(text, prev_pre_section) };
            segs[si].attach = attach;
            prev_pre_section = attach == Attach::Pre && visible(text).trim_start().starts_with(['#', '=']);
            match attach {
                Attach::Pre => {
                    pending.get_or_insert(si);
                }
                Attach::Post => match units.last_mut() {
                    Some(u) if pending.is_none() && (si == u.segs.end || si == u.segs.end + 1) => u.segs.end = si + 1,
                    _ => segs[si].attach = Attach::Free,
                },
                Attach::Free => pending = None,
            }
        }
        if aligned.is_ok() && cursor != full.paras.len() {
            aligned = Err(format!("blocks read {cursor} paragraphs, the file reads {}", full.paras.len()));
        }
        SourceMap { src: raw.to_string(), body_at, eol, segs, units, aligned, unterminated }
    }

    fn body(&self) -> &str {
        &self.src[self.body_at..]
    }
}

// ---------------------------------------------------------------- patch writer

#[derive(Debug)]
enum Outcome {
    /// Nothing the file can express changed: the source is returned as is.
    Unchanged(String),
    Patched {
        text: String,
        units: Range<usize>,
        hoisted: usize,
    },
    Fallback {
        text: String,
        reason: String,
    },
}

fn project(s: &Script) -> String {
    let paras: Vec<String> = s
        .paras
        .iter()
        .map(|p| {
            let notes: Vec<&str> = p.notes.iter().map(|n| n.text.as_str()).collect();
            format!(
                "{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
                core(p),
                p.summary,
                p.color,
                p.tags,
                p.structure,
                notes,
                p.bookmark,
                p.beats,
                p.element
            )
        })
        .collect();
    format!("{:?}|{:?}|{:?}|{}", s.title, s.structure_tail, s.board, paras.join("\n"))
}

fn expressible_equal(a: &Script, b: &Script) -> bool {
    project(a) == project(b)
}

fn regenerate(paras: &[Para], like: &Script) -> String {
    if paras.is_empty() {
        return String::new();
    }
    let mut frag = Script::from_paras(paras.to_vec()).unwrap_or_default();
    frag.settings = like.settings.clone();
    frag.paras = paras.to_vec();
    write(&frag)
}

fn save(map: &SourceMap, old: &Script, new: &Script) -> Outcome {
    if expressible_equal(old, new) {
        return Outcome::Unchanged(map.src.clone());
    }
    let full = |reason: String| Outcome::Fallback { text: write(new), reason };
    if let Err(e) = &map.aligned {
        return full(format!("not aligned: {e}"));
    }
    if old.title != new.title || old.structure_tail != new.structure_tail || old.board != new.board {
        return full("title, outline tail or board changed".into());
    }
    let (n_old, n_new) = (old.paras.len(), new.paras.len());
    let a = (0..n_old.min(n_new)).take_while(|&i| old.paras[i] == new.paras[i]).count();
    let b = (0..n_old.min(n_new) - a).take_while(|&i| old.paras[n_old - 1 - i] == new.paras[n_new - 1 - i]).count();
    let (end_old, last_unit) = (n_old - b, map.units.len().saturating_sub(1));
    let unit_of = |p: usize| map.units.iter().position(|u| u.paras.contains(&p));
    let (u0, u1) = if end_old > a {
        (unit_of(a), unit_of(end_old - 1))
    } else {
        let u = unit_of(a.saturating_sub(1));
        (u, u)
    };
    let (Some(u0), Some(u1)) = (u0, u1) else { return full("no unit for the change".into()) };
    let mut last_reason = String::from("no verified patch");
    for widen in 0..=2 {
        let (w0, w1) = (u0.saturating_sub(widen), (u1 + widen).min(last_unit));
        match try_patch(map, new, w0..w1 + 1, n_new as isize - n_old as isize) {
            Ok((text, hoisted)) => return Outcome::Patched { text, units: w0..w1 + 1, hoisted },
            Err(r) => last_reason = r,
        }
    }
    full(last_reason)
}

fn try_patch(map: &SourceMap, new: &Script, units: Range<usize>, delta: isize) -> Result<(String, usize), String> {
    let (first, last) = (&map.units[units.start], &map.units[units.end - 1]);
    let new_end = (last.paras.end as isize + delta) as usize;
    let gen_raw = regenerate(&new.paras[first.paras.start..new_end], new);
    let (mut from, mut to) = (map.segs[first.segs.start].range.start, map.segs[last.segs.end - 1].range.end);
    let body = map.body();
    let old_text = &body[from..to];
    let regs = regions(old_text);
    if regs.iter().any(|r| !r.terminated) {
        return Err("an unterminated /* or [[ lies inside the regenerated unit".into());
    }
    let hoisted: Vec<&str> = regs.iter().filter(|r| r.boneyard).map(|r| &old_text[r.range.clone()]).filter(|t| !gen_raw.contains(*t)).collect();
    let last_line = split_lines(old_text).last().map_or("", |l| &old_text[l.clone()]);
    let tail_term = &last_line[last_line.trim_end_matches(['\r', '\n']).len()..];
    let mut blocks: Vec<String> = hoisted.iter().map(|h| h.to_string()).collect();
    if !gen_raw.trim().is_empty() {
        blocks.push(gen_raw.trim_end_matches('\n').to_string());
    }
    let mut repl = blocks.join("\n\n").replace('\n', map.eol);
    if repl.is_empty() {
        match map.segs.get(last.segs.end).filter(|s| s.blank) {
            Some(s) => to = s.range.end,
            None => {
                if let Some(s) = first.segs.start.checked_sub(1).and_then(|i| map.segs.get(i)).filter(|s| s.blank) {
                    from = s.range.start
                }
            }
        }
    } else {
        repl.push_str(tail_term);
    }
    let patched_body = format!("{}{}{}", &body[..from], repl, &body[to..]);
    if !expressible_equal(&parse(&patched_body), new) {
        let (x, y) = (project(&parse(&patched_body)), project(new));
        let at = x.lines().zip(y.lines()).position(|(p, q)| p != q).unwrap_or(0);
        return Err(format!(
            "the patched text does not read back as the edited script (paragraph {at}: {:?} vs {:?})",
            x.lines().nth(at),
            y.lines().nth(at)
        ));
    }
    Ok((format!("{}{}", &map.src[..map.body_at], patched_body), hoisted.len()))
}

// ---------------------------------------------------------------- helpers

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

fn variants() -> Vec<(&'static str, String)> {
    vec![
        ("lf", REALISTIC.to_string()),
        ("crlf", crlf(REALISTIC)),
        ("bom+lf", format!("\u{feff}{REALISTIC}")),
        ("bom+crlf", format!("\u{feff}{}", crlf(REALISTIC))),
        ("no final newline", REALISTIC.trim_end().to_string()),
    ]
}

fn find_para(s: &Script, needle: &str) -> usize {
    s.paras.iter().position(|p| p.text.contains(needle)).expect(needle)
}

fn edited(s: &Script, i: usize) -> Script {
    let mut n = s.clone();
    let suffix = if n.paras[i].element.uppercase() { " EDITED" } else { " edited" };
    n.paras[i].text.push_str(suffix);
    n
}

fn diff_span(a: &str, b: &str) -> Range<usize> {
    let pre = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let suf = a.bytes().rev().zip(b.bytes().rev()).take_while(|(x, y)| x == y).count().min(a.len() - pre).min(b.len() - pre);
    pre..a.len() - suf
}

fn unit_bytes(map: &SourceMap, unit: &Unit) -> Range<usize> {
    map.body_at + map.segs[unit.segs.start].range.start..map.body_at + map.segs[unit.segs.end - 1].range.end
}

fn patched(map: &SourceMap, old: &Script, new: &Script) -> (String, Range<usize>, usize) {
    match save(map, old, new) {
        Outcome::Patched { text, units, hoisted } => (text, units, hoisted),
        other => panic!("expected a patch, got {other:?}"),
    }
}

// ---------------------------------------------------------------- tests

#[test]
fn full_write_of_the_realistic_file_is_not_byte_identical() {
    let out = write(&parse(REALISTIC));
    assert_ne!(out, REALISTIC);
    for sentinel in ["BONEYARD_SENTINEL_1", "BONEYARD_SENTINEL_2", "BONEYARD_SENTINEL_3", "Revision: 3"] {
        assert!(!out.contains(sentinel), "{sentinel}");
    }
}

#[test]
fn realistic_file_blocks_align_with_upstream_paragraphs() {
    let map = SourceMap::new(REALISTIC);
    assert_eq!(map.aligned, Ok(()));
    let n = parse(REALISTIC).paras.len();
    let covered: usize = map.units.iter().map(|u| u.paras.len()).sum();
    assert_eq!(covered, n);
    assert!(map.units.windows(2).all(|w| w[0].paras.end == w[1].paras.start && w[0].segs.end <= w[1].segs.start));
    assert!(map.unterminated.is_none());
}

#[test]
fn unmodified_document_re_emits_byte_identical_in_every_encoding_variant() {
    for (name, src) in variants() {
        let map = SourceMap::new(&src);
        assert_eq!(map.aligned, Ok(()), "{name}");
        let old = parse(map.body());
        match save(&map, &old, &old.clone()) {
            Outcome::Unchanged(text) => assert_eq!(text.as_bytes(), src.as_bytes(), "{name}"),
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn editing_one_dialogue_line_changes_only_its_block_and_keeps_the_line_endings() {
    for (name, src) in variants() {
        let map = SourceMap::new(&src);
        let old = parse(map.body());
        let i = find_para(&old, "Il est d");
        let (out, units, hoisted) = patched(&map, &old, &edited(&old, i));
        let span = diff_span(&src, &out);
        let block = unit_bytes(&map, &map.units[units.start]);
        assert!(block.start <= span.start && span.end <= block.end + out.len() - src.len(), "{name}: {span:?} outside {block:?}");
        assert_eq!(hoisted, 0, "{name}");
        for s in ["BONEYARD_SENTINEL_1", "BONEYARD_SENTINEL_2", "BONEYARD_SENTINEL_3", "Revision: 3", "Texte indent\u{e9} apr\u{e8}s"] {
            assert!(out.contains(s), "{name}: {s}");
        }
        assert!(out.contains("Il est d\u{e9}j\u{e0} tard. edited"), "{name}");
        assert_eq!(out.starts_with('\u{feff}'), src.starts_with('\u{feff}'), "{name}");
        if name.contains("crlf") {
            assert_eq!(out.matches('\n').count(), out.matches("\r\n").count(), "{name}: bare LF in a CRLF file");
        }
        assert_eq!(out.ends_with('\n'), src.ends_with('\n'), "{name}");
        assert!(expressible_equal(&parse(out.trim_start_matches('\u{feff}')), &edited(&old, i)), "{name}");
    }
}

#[test]
fn editing_a_paragraph_with_an_inline_boneyard_hoists_the_comment_in_front_of_it() {
    let map = SourceMap::new(REALISTIC);
    let old = parse(REALISTIC);
    let i = find_para(&old, "hésite");
    let (out, _, hoisted) = patched(&map, &old, &edited(&old, i));
    assert_eq!(hoisted, 1);
    assert_eq!(out.matches("BONEYARD_SENTINEL_2").count(), 1);
    assert!(out.find("BONEYARD_SENTINEL_2") < out.find("hésite"));
}

#[test]
fn editing_a_heading_regenerates_its_synopsis_and_colour_note_without_duplicating_them() {
    let map = SourceMap::new(REALISTIC);
    let old = parse(REALISTIC);
    let h = find_para(&old, "CUISINE");
    let mut new = old.clone();
    new.paras[h].summary = "Nouveau résumé.".into();
    let (out, _, _) = patched(&map, &old, &new);
    assert_eq!(out.matches("= Nouveau résumé.").count(), 1);
    assert!(!out.contains("Clara découvre le mot."));
    assert_eq!(out.matches("[[color: blue]]").count(), 1);
    assert!(out.contains("BONEYARD_SENTINEL_1") && out.contains("BONEYARD_SENTINEL_3"));
}

#[test]
fn inserting_and_deleting_paragraphs_only_touches_the_neighbouring_units() {
    let map = SourceMap::new(REALISTIC);
    let old = parse(REALISTIC);

    let mut grown = old.clone();
    let at = find_para(&old, "Texte indent") + 1;
    grown.paras.insert(at, Para::new(Element::Action, "Un paragraphe inséré."));
    let (out, units, _) = patched(&map, &old, &grown);
    let span = diff_span(REALISTIC, &out);
    assert!(span.start >= unit_bytes(&map, &map.units[units.start]).start);
    assert!(out.contains("Un paragraphe inséré."));
    assert_eq!(out.matches("BONEYARD_SENTINEL").count(), 3);

    let mut shrunk = old.clone();
    shrunk.paras.remove(find_para(&old, "RIDEAU"));
    let (out, _, _) = patched(&map, &old, &shrunk);
    assert!(!out.contains("RIDEAU"));
    assert_eq!(out.matches("BONEYARD_SENTINEL").count(), 3);
    assert!(out.contains("Revision: 3"));
}

#[test]
fn editing_the_title_falls_back_to_a_full_write_and_names_the_reason() {
    let map = SourceMap::new(REALISTIC);
    let old = parse(REALISTIC);
    let mut new = old.clone();
    new.title.title = "Autre titre".into();
    match save(&map, &old, &new) {
        Outcome::Fallback { text, reason } => {
            assert_eq!(text, write(&new));
            assert!(reason.contains("title"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_block_that_reads_differently_alone_is_detected_and_forces_the_fallback() {
    let src = "INT. A - DAY\n\n!\n\nMore text.\n";
    let map = SourceMap::new(src);
    assert!(map.aligned.is_err());
    let old = parse(src);
    assert!(matches!(save(&map, &old, &old.clone()), Outcome::Unchanged(t) if t == src));
    match save(&map, &old, &edited(&old, old.paras.len() - 1)) {
        Outcome::Fallback { reason, .. } => assert!(reason.starts_with("not aligned")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unterminated_boneyard_is_reported_and_its_tail_survives_an_edit_before_it() {
    let src = "INT. A - DAY\n\nOne.\n\nTwo /* oops\n\nThree.\n\nFour.\n";
    let map = SourceMap::new(src);
    assert_eq!(map.unterminated, Some(src.find("/*").expect("marker")));
    let old = parse(src);
    assert!(!write(&old).contains("Three."));
    let (out, _, _) = patched(&map, &old, &edited(&old, find_para(&old, "One.")));
    assert!(out.ends_with("Two /* oops\n\nThree.\n\nFour.\n"));
    assert!(out.contains("One. edited"));
    match save(&map, &old, &edited(&old, find_para(&old, "Two"))) {
        Outcome::Fallback { reason, .. } => assert!(reason.contains("unterminated")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unterminated_note_swallows_the_tail_in_the_segmenter_too() {
    let src = "INT. A - DAY\n\nOne.\n\nTwo [[oops\n\nThree.\n";
    let map = SourceMap::new(src);
    assert_eq!(map.unterminated, Some(src.find("[[").expect("marker")));
    assert!(map.segs.iter().filter(|s| !s.blank).count() == 3);
}

macro_rules! named_inputs {
    ($($name:ident : $class:ident, $input:expr => $out:expr, [$($probe:expr),*];)*) => { &[$((stringify!($name), $input)),*] };
}

fn inventory() -> &'static [(&'static str, &'static str)] {
    fidelity_rows!(named_inputs)
}

#[test]
fn unmodified_save_is_byte_identical_for_every_inventory_input_even_when_misaligned() {
    let (mut aligned, mut misaligned) = (0, Vec::new());
    for (name, src) in inventory() {
        for text in [src.to_string(), crlf(src)] {
            let map = SourceMap::new(&text);
            let old = parse(map.body());
            match save(&map, &old, &old.clone()) {
                Outcome::Unchanged(t) => assert_eq!(t, text, "{name}"),
                other => panic!("{name}: {other:?}"),
            }
            if map.aligned.is_ok() {
                aligned += 1;
            } else {
                misaligned.push(*name);
            }
        }
    }
    println!("aligned {aligned} of {}; misaligned: {misaligned:?}", inventory().len() * 2);
    assert_eq!(misaligned, vec!["normalized_title_only_file_gains_a_blank_line"; 2]);
}

#[test]
fn every_patch_on_the_inventory_inputs_is_verified_and_local_or_falls_back() {
    let (mut patched_n, mut fallbacks) = (0, Vec::new());
    for (name, src) in inventory() {
        let map = SourceMap::new(src);
        let old = parse(map.body());
        for i in 0..old.paras.len().min(6) {
            let new = edited(&old, i);
            match save(&map, &old, &new) {
                Outcome::Patched { text, units, .. } => {
                    patched_n += 1;
                    assert!(expressible_equal(&parse(text.trim_start_matches('\u{feff}')), &new), "{name} para {i}");
                    let span = unit_bytes(&map, &map.units[units.start]).start..unit_bytes(&map, &map.units[units.end - 1]).end;
                    assert!(text.starts_with(&src[..span.start]), "{name} para {i}: bytes before the unit changed");
                    let tail = &src[span.end..];
                    assert!(text.ends_with(tail) || text.ends_with(tail.trim_start()), "{name} para {i}: bytes after the unit changed");
                }
                Outcome::Fallback { text, reason } => {
                    assert_eq!(text, write(&new));
                    fallbacks.push(format!("{name}[{i}]: {reason}"));
                }
                Outcome::Unchanged(_) => panic!("{name}: an edited paragraph must change the script"),
            }
        }
    }
    println!("patched {patched_n}, fallback {}", fallbacks.len());
    for f in &fallbacks {
        println!("  {}", f.chars().take(160).collect::<String>());
    }
    assert!(patched_n > 10 * fallbacks.len());
}

#[test]
fn index_and_patch_cost_on_a_ten_thousand_paragraph_file_is_reported() {
    let body = REALISTIC.split_once("\n\n").map_or(REALISTIC, |(_, rest)| rest);
    let src = body.repeat(400);
    let t0 = std::time::Instant::now();
    let map = SourceMap::new(&src);
    let t_index = t0.elapsed();
    assert_eq!(map.aligned, Ok(()));
    let old = parse(map.body());
    let t1 = std::time::Instant::now();
    let (out, _, _) = patched(&map, &old, &edited(&old, old.paras.len() / 2));
    let t_patch = t1.elapsed();
    println!("{} paragraphs, {} units: index {t_index:?}, one-paragraph patch {t_patch:?} (debug build)", old.paras.len(), map.units.len());
    assert!(diff_span(&src, &out).len() < 200, "a one-paragraph edit must change a small byte range");
    assert!(t_index.as_secs() < 30 && t_patch.as_secs() < 30);
}
