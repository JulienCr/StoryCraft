//! Boneyards (`/* */`) and notes (`[[ ]]`) as the upstream parser removes them: both may span
//! blank lines, an unclosed one runs to the end of the file.

use std::ops::Range;

/// The marker of ScriptCraft's private board block (see `scriptcraft_fountain`).
const BOARD_MARK: &str = "/* ScriptCraft board:";

/// What kind of protected region a [`Region`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionKind {
    /// `/* ... */`
    Boneyard,
    /// `[[ ... ]]`
    Note,
}

#[derive(Clone, Debug)]
pub(crate) struct Region {
    pub range: Range<usize>,
    pub kind: RegionKind,
    pub terminated: bool,
}

fn find(b: &[u8], from: usize, pat: &[u8; 2]) -> Option<usize> {
    let tail = b.get(from..)?;
    tail.windows(2).position(|w| w == pat).map(|p| p + from)
}

/// Every region of `s`, in order of start. A boneyard inside a note is listed right after its
/// note (inside its range), as upstream strips boneyards before it looks for notes.
pub(crate) fn scan(s: &str) -> Vec<Region> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + 1 < b.len() {
        if b[i] == b'/' && b[i + 1] == b'*' {
            let end = find(b, i + 2, b"*/").map(|j| j + 2);
            out.push(Region { range: i..end.unwrap_or(b.len()), kind: RegionKind::Boneyard, terminated: end.is_some() });
            match end {
                Some(e) => i = e,
                None => break,
            }
        } else if b[i] == b'[' && b[i + 1] == b'[' {
            let (mut k, mut end) = (i + 2, None);
            let mut inner: Vec<Region> = Vec::new();
            while k + 1 < b.len() {
                if b[k] == b'/' && b[k + 1] == b'*' {
                    match find(b, k + 2, b"*/") {
                        Some(j) => {
                            inner.push(Region { range: k..j + 2, kind: RegionKind::Boneyard, terminated: true });
                            k = j + 2;
                        }
                        None => break,
                    }
                } else if b[k] == b']' && b[k + 1] == b']' {
                    end = Some(k + 2);
                    break;
                } else {
                    k += 1;
                }
            }
            out.push(Region { range: i..end.unwrap_or(b.len()), kind: RegionKind::Note, terminated: end.is_some() });
            out.extend(inner);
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

/// The range upstream treats as the board block: the last marker up to the next `*/`.
pub(crate) fn board_range(s: &str) -> Option<Range<usize>> {
    let a = s.rfind(BOARD_MARK)?;
    let b = s.get(a + BOARD_MARK.len()..)?.find("*/")?;
    Some(a..a + BOARD_MARK.len() + b + 2)
}

/// `s` without the given regions.
pub(crate) fn without(s: &str, regions: &[Region], kinds: &[RegionKind]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    for r in regions.iter().filter(|r| kinds.contains(&r.kind)) {
        if r.range.start < at {
            continue;
        }
        out.push_str(&s[at..r.range.start]);
        at = r.range.end;
    }
    out.push_str(&s[at..]);
    out
}

/// Whether `a` and `b` share at least one byte.
pub(crate) fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// Every `/* ... */` of `s` by plain text search, nested in a note or not (an unclosed one runs
/// to the end), with the private board block left out. Independent of [`scan`] on purpose: this
/// is the check that must not share the scanner's blind spots.
pub(crate) fn boneyard_spans(s: &str) -> Vec<Range<usize>> {
    let board = board_range(s);
    let (mut out, mut i) = (Vec::new(), 0);
    while let Some(a) = s[i..].find("/*").map(|p| p + i) {
        let end = s[a + 2..].find("*/").map_or(s.len(), |p| a + 2 + p + 2);
        if board.as_ref().is_none_or(|b| b.start != a) {
            out.push(a..end);
        }
        i = end;
    }
    out
}
