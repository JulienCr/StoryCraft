//! StoryCraft non-regression corpus: fixtures, a hand-rolled golden-file mechanism and the
//! helpers shared by the integration tests and the performance example.

pub mod golden;
pub mod long_doc;
pub mod snapshot;

/// Fountain fixtures: file name (without extension) and content, LF only.
pub const FOUNTAIN_FIXTURES: &[(&str, &str)] = &[
    ("film-en", include_str!("../fixtures/film-en.fountain")),
    ("film-fr", include_str!("../fixtures/film-fr.fountain")),
    ("theatre-fr", include_str!("../fixtures/theatre-fr.fountain")),
    ("duplicates", include_str!("../fixtures/duplicates.fountain")),
    ("unicode", include_str!("../fixtures/unicode.fountain")),
    ("boneyard-notes", include_str!("../fixtures/boneyard-notes.fountain")),
    ("forced-elements", include_str!("../fixtures/forced-elements.fountain")),
    ("whitespace", include_str!("../fixtures/whitespace.fountain")),
    ("poc-theatre-fr", include_str!("../fixtures/poc-theatre-fr.fountain")),
    ("poc-reordered-fr", include_str!("../fixtures/poc-reordered-fr.fountain")),
    ("unclosed-region", include_str!("../fixtures/unclosed-region.fountain")),
    ("title-only", include_str!("../fixtures/title-only.fountain")),
    ("verse-fr", include_str!("../fixtures/verse-fr.fountain")),
    ("series-fr", include_str!("../fixtures/series-fr.fountain")),
];

/// FDX fixtures: name and content.
pub const FDX_FIXTURES: &[(&str, &str)] = &[("film-en", include_str!("../fixtures/film-en.fdx"))];

/// A hand-made Final Draft file with the constructs ScriptCraft does not keep (SC-017b).
pub const HOSTILE_FDX: &str = include_str!("../fixtures/hostile-fd.fdx");

/// Prefix `src` with a UTF-8 byte order mark.
pub fn with_bom(src: &str) -> String {
    format!("\u{feff}{src}")
}

/// Convert LF line endings to CRLF.
pub fn with_crlf(src: &str) -> String {
    src.replace("\r\n", "\n").replace('\n', "\r\n")
}
