//! Lossless Fountain source for StoryCraft (ADR-002).
//!
//! A [`SourceDoc`] keeps the original bytes of a `.fountain` file next to the [`Script`] the
//! upstream parser reads from it, plus a verified block index. [`SourceDoc::save`] turns an edited
//! script into new bytes by rewriting only the blocks that changed, and proves the result by
//! re-parsing it. When no patch can be proved it says so and returns a full write
//! ([`SaveOutcome::Fallback`]) for the caller to confirm. `crates/fountain` is used as is.

mod equal;
mod export;
mod index;
mod loss;
mod regions;
mod save;
mod text;

use std::ops::Range;

use scriptcraft_doc::{MAX_PARA_BYTES, Script};
use scriptcraft_fountain::parse;
use sha2::{Digest, Sha256};

pub use export::{ExportOptions, ExportReport, export_fountain, export_fountain_with};
pub use index::TruncationCause;
pub use loss::{LossReport, NativeFields, TruncatedTail, UnclosedRegion, native_fields};
pub use regions::RegionKind;
#[cfg(feature = "fault-injection")]
pub use save::PatchFault;
pub use save::{FallbackReason, Normalization, NormalizationKind, RewriteKind, RewrittenBlock, SaveOutcome};
pub use text::{Encoding, EolStyle, OpenError};

/// Whether two scripts read the same on everything a Fountain file can express. Production tags,
/// alternates, revision marks, locked pages, omission, tracked changes and note anchors are
/// ignored; so are empty paragraphs, which `write` drops. Use it to tell if a save would change
/// the file.
pub fn expressible_eq(a: &Script, b: &Script) -> bool {
    equal::script_eq(a, b).is_ok()
}

/// How many verse lines of `script` a Fountain file cannot keep: empty lines, a trailing break, blanks
/// around a line. A save drops them, so the author must be told (a status, a normalization).
pub fn verse_blanks_dropped(script: &Script) -> usize {
    equal::verse_blanks(script)
}

/// Something about a freshly opened file that the author should know (ADR-002 section 7.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenWarning {
    /// A `/*` or `[[` is never closed: from this line the upstream parser ignores the rest of the
    /// file. The text is kept and never rewritten unless an edit forces a full write.
    UnclosedRegion { kind: RegionKind, line: usize },
    /// The upstream parser stops reading at a limit; the rest is kept verbatim and not editable.
    TruncatedTail { cause: TruncationCause, line: usize },
    /// A paragraph reaches the paragraph byte limit and may have been cut when read.
    ParagraphAtByteLimit { paragraph: usize },
    /// The blocks do not read like the whole file: every edit will fall back to a full write.
    NotAligned { reason: String },
}

/// A paragraph-bearing source block with the blocks that belong to it (ADR-002 assumption A2).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Unit {
    /// Byte range of [`SourceDoc::text`]. A session locator, never an identity (A3).
    pub text_range: Range<usize>,
    /// Paragraphs of [`SourceDoc::script`] that this unit holds.
    pub paragraphs: Range<usize>,
    /// SHA-256 of the unit's bytes in `text` (UTF-8 whatever the file encoding), for
    /// reconciliation after an external edit (A4).
    pub sha256: [u8; 32],
}

/// An opened Fountain file: original bytes, decoded text, parsed script and block index.
pub struct SourceDoc {
    bytes: Vec<u8>,
    pub(crate) encoding: Encoding,
    pub(crate) bom: bool,
    pub(crate) text: String,
    eol_style: EolStyle,
    pub(crate) eol: &'static str,
    pub(crate) final_newline: bool,
    pub(crate) script: Script,
    pub(crate) index: index::Index,
    units: Vec<Unit>,
    warnings: Vec<OpenWarning>,
}

impl SourceDoc {
    /// Open UTF-8 bytes (with or without a BOM). Bytes that are not valid UTF-8 are an error,
    /// never reinterpreted: pick an encoding with [`SourceDoc::open_with_encoding`].
    pub fn open(bytes: &[u8]) -> Result<SourceDoc, OpenError> {
        Self::open_with_encoding(bytes, Encoding::Utf8)
    }

    /// Open bytes in an explicitly chosen encoding.
    pub fn open_with_encoding(bytes: &[u8], encoding: Encoding) -> Result<SourceDoc, OpenError> {
        let (text, bom) = text::decode(bytes, encoding)?;
        let (eol_style, eol) = text::detect_eol(&text);
        let final_newline = text.is_empty() || text.ends_with(['\n', '\r']);
        let script = parse(&text);
        let index = index::build(&text, &script);
        let units = index
            .units
            .iter()
            .map(|u| {
                let range = index.segs[u.segs.start].range.start..index.segs[u.segs.end - 1].range.end;
                Unit { sha256: Sha256::digest(&text.as_bytes()[range.clone()]).into(), text_range: range, paragraphs: u.paras.clone() }
            })
            .collect();
        let warnings = warnings(&text, &script, &index);
        Ok(SourceDoc { bytes: bytes.to_vec(), encoding, bom, text, eol_style, eol, final_newline, script, index, units, warnings })
    }

    /// The bytes exactly as opened.
    pub fn original_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The decoded text, without the BOM. Offsets in [`Unit`] and [`RewrittenBlock`] refer to it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The upstream parse of [`SourceDoc::text`].
    pub fn script(&self) -> &Script {
        &self.script
    }

    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    pub fn has_bom(&self) -> bool {
        self.bom
    }

    pub fn eol_style(&self) -> EolStyle {
        self.eol_style
    }

    pub fn has_final_newline(&self) -> bool {
        self.final_newline
    }

    /// Warnings to show when the file opens.
    pub fn warnings(&self) -> &[OpenWarning] {
        &self.warnings
    }

    /// `Err` with the reason when the blocks do not read like the whole file.
    pub fn alignment(&self) -> Result<(), &str> {
        self.index.alignment.as_ref().map(|_| ()).map_err(String::as_str)
    }

    /// The source units, in order.
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// What a full rewrite of the file as opened would lose (ADR-002 section 7.3).
    pub fn loss_report(&self) -> LossReport {
        self.loss_report_for(&self.script)
    }

    /// Bytes for `edited`, in the encoding the file was opened with. See [`SaveOutcome`].
    pub fn save(&self, edited: &Script) -> SaveOutcome {
        self.save_impl(edited, self.encoding, None)
    }

    /// Like [`SourceDoc::save`] in another encoding. Unedited blocks are converted, so this is
    /// the author's explicit choice (ADR-002 section 7.5).
    pub fn save_as(&self, edited: &Script, encoding: Encoding) -> SaveOutcome {
        self.save_impl(edited, encoding, None)
    }

    /// [`SourceDoc::save`] with `fault` applied to the candidate patch before verification: when
    /// a patch is attempted, the outcome must never be `Patched`.
    #[cfg(feature = "fault-injection")]
    pub fn save_with_injected_fault(&self, edited: &Script, fault: PatchFault) -> SaveOutcome {
        self.save_impl(edited, self.encoding, Some(fault))
    }
}

fn warnings(text: &str, script: &Script, index: &index::Index) -> Vec<OpenWarning> {
    let mut out = Vec::new();
    if let Err(reason) = &index.alignment {
        out.push(OpenWarning::NotAligned { reason: reason.clone() });
    }
    for r in index.regions.iter().filter(|r| !r.terminated) {
        out.push(OpenWarning::UnclosedRegion { kind: r.kind, line: text::line_of(text, r.range.start) });
    }
    if let Some(t) = index.tail {
        out.push(OpenWarning::TruncatedTail { cause: t.cause, line: text::line_of(text, t.start) });
    }
    for (i, p) in script.paras.iter().enumerate() {
        if p.text.len() + 4 > MAX_PARA_BYTES {
            out.push(OpenWarning::ParagraphAtByteLimit { paragraph: i });
        }
    }
    out
}
