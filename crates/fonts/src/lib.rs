//! Courier Badi, a Courier-metric screenplay typeface derived from Courier Prime by Alan Dague-Greene for Quote-Unquote
//! Apps, with Cyrillic by Dmitry Novikov and extensions by the Courier Badi contributors, licensed under the SIL Open Font License 1.1 (see `fonts/OFL.txt` and ATTRIBUTION.md).
//! Spacing glyphs advance approximately 0.6 em, so 12-point text sets at exactly ten characters per inch.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::sync::OnceLock;

/// Courier Badi Regular.
pub const REGULAR: &[u8] = include_bytes!("../fonts/CourierBadi-Regular.ttf");
/// Courier Badi Bold.
pub const BOLD: &[u8] = include_bytes!("../fonts/CourierBadi-Bold.ttf");
/// Courier Badi Italic.
pub const ITALIC: &[u8] = include_bytes!("../fonts/CourierBadi-Italic.ttf");
/// Courier Badi Bold Italic.
pub const BOLD_ITALIC: &[u8] = include_bytes!("../fonts/CourierBadi-BoldItalic.ttf");
/// Noto Emoji (monochrome, regular weight, subset to the emoji and pictograph blocks), SIL OFL 1.1.
pub const EMOJI: &[u8] = include_bytes!("../fonts/NotoEmoji-Subset.ttf");
/// Licence text of the emoji fallback font.
pub const EMOJI_LICENSE: &str = include_str!("../fonts/OFL-NotoEmoji.txt");
/// Source Serif 4 SemiBold, renamed (wght 600, opsz 20, Basic Latin and Latin-1): the wordmark's face only. SIL OFL 1.1.
pub const WORDMARK: &[u8] = include_bytes!("../fonts/SourceSerif4-SemiBold-Subset.ttf");
/// Licence text of the wordmark font.
pub const WORDMARK_LICENSE: &str = include_str!("../fonts/OFL-SourceSerif4.txt");
/// The font's licence text.
pub const LICENSE: &str = include_str!("../fonts/OFL.txt");
/// The family name.
pub const FAMILY: &str = "Courier Badi";

/// Which embedded face draws a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// Courier Badi (any style).
    Primary,
    /// The monochrome emoji font, used only where Courier Badi has no glyph.
    Emoji,
}

fn parsed(data: &'static [u8], cell: &'static OnceLock<Option<ttf_parser::Face<'static>>>) -> Option<&'static ttf_parser::Face<'static>> {
    cell.get_or_init(|| ttf_parser::Face::parse(data, 0).ok()).as_ref()
}

static PRIMARY: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
static EMOJI_FACE: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();

fn has_glyph(f: Option<&ttf_parser::Face<'static>>, c: char) -> bool {
    f.is_some_and(|f| f.glyph_index(c).is_some())
}

/// Resolve the face for `c`: Courier Badi unless it lacks the glyph and the emoji font has one.
/// Display only: the document text is never altered.
pub fn face_for(c: char) -> Fallback {
    if has_glyph(parsed(REGULAR, &PRIMARY), c) || !has_glyph(parsed(EMOJI, &EMOJI_FACE), c) { Fallback::Primary } else { Fallback::Emoji }
}

/// Whether Courier Badi Regular or the emoji font has a glyph for `c`; `false` means a print draws a missing glyph.
pub fn covers(c: char) -> bool {
    has_glyph(parsed(REGULAR, &PRIMARY), c) || has_glyph(parsed(EMOJI, &EMOJI_FACE), c)
}

/// A piece of a line to draw: `text` starts at grid cell `col` (relative to the line text start).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    /// First grid cell of the item.
    pub col: usize,
    /// One emoji character, or a run of Courier Badi text.
    pub text: &'a str,
    /// True when `text` is a single emoji drawn with the fallback font.
    pub emoji: bool,
}

/// Zero-width joiner and variation selector 16: they occupy a grid cell in the layout but draw nothing.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200D}' | '\u{FE0F}')
}

/// Split `text` into draw items on the character grid: one cell per char, so layout, caret and selection agree.
/// Each emoji is its own item; invisible joiners are dropped but still count as a cell.
pub fn plan(text: &str) -> Vec<Item<'_>> {
    let mut out: Vec<Item<'_>> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for (col, (i, c)) in text.char_indices().enumerate() {
        if is_invisible(c) {
            flush(text, &mut run, i, &mut out);
        } else if face_for(c) == Fallback::Emoji {
            flush(text, &mut run, i, &mut out);
            out.push(Item { col, text: &text[i..i + c.len_utf8()], emoji: true });
        } else if run.is_none() {
            run = Some((col, i));
        }
    }
    flush(text, &mut run, text.len(), &mut out);
    out
}

fn flush<'a>(text: &'a str, run: &mut Option<(usize, usize)>, end: usize, out: &mut Vec<Item<'a>>) {
    if let Some((col, start)) = run.take() {
        out.push(Item { col, text: &text[start..end], emoji: false });
    }
}

/// Where and how large to draw one emoji so it fits a single grid cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmojiFit {
    /// Font size, at most `line_size`, such that the glyph advance is at most `cell_w`.
    pub size: f32,
    /// Horizontal offset from the cell's left edge (centres a glyph narrower than the cell).
    pub dx: f32,
    /// Lift above the line baseline that centres the glyph on the lowercase body of the line.
    pub up: f32,
}

/// Fit the emoji `c` into a cell of width `cell_w` on a line set at `line_size`.
pub fn emoji_fit(c: char, cell_w: f32, line_size: f32) -> EmojiFit {
    static EMOJI_FACE: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
    let (mut adv, mut centre) = (1.0, 0.35);
    if let Some(f) = parsed(EMOJI, &EMOJI_FACE) {
        let upm = f32::from(f.units_per_em()).max(1.0);
        if let Some(a) = f.glyph_index(c).and_then(|g| f.glyph_hor_advance(g)) {
            adv = f32::from(a) / upm;
        }
        centre = (f32::from(f.ascender()) + f32::from(f.descender())) / 2.0 / upm;
    }
    let size = line_size.min(cell_w / adv.max(0.01));
    EmojiFit { size, dx: (cell_w - adv * size) / 2.0, up: BODY_CENTRE * line_size - centre * size }
}

/// Height of the lowercase body centre above the baseline, in em.
const BODY_CENTRE: f32 = 0.33;

#[cfg(test)]
mod tests {
    #[test]
    fn the_wordmark_font_is_semibold_and_covers_basic_latin_and_latin_1() {
        let face = ttf_parser::Face::parse(super::WORDMARK, 0).expect("the wordmark font parses");
        assert_eq!(face.weight(), ttf_parser::Weight::SemiBold);
        assert!(!face.is_variable(), "the weight is instanced, not left variable");
        for code in (0x20u32..=0x7e).chain(0xa0..=0xff) {
            let c = char::from_u32(code).expect("a scalar value");
            assert!(face.glyph_index(c).is_some(), "U+{code:04X} is missing");
        }
        assert!(super::WORDMARK_LICENSE.contains("SIL Open Font License"));
        // OFL: a modified version must not carry the Reserved Font Name "Source" in its names.
        for name in face.names() {
            if matches!(name.name_id, 1 | 3 | 4 | 6 | 16) {
                let text = name.to_string().unwrap_or_default();
                assert!(!text.contains("Source"), "name {}: {text}", name.name_id);
            }
        }
    }

    #[test]
    fn emoji_resolve_to_the_fallback_font_not_the_primary() {
        use super::{Fallback, face_for};
        for c in ['\u{1F600}', '\u{1F3AC}', '\u{2764}', '\u{2B50}'] {
            assert_eq!(face_for(c), Fallback::Emoji, "{c}");
        }
    }

    #[test]
    fn courier_badi_wins_wherever_it_has_the_glyph() {
        use super::{Fallback, face_for};
        // The copyright and trademark signs exist in both fonts: only the priority picks Courier Badi.
        for c in ['a', '\u{e9}', '\u{a9}', '\u{2122}', '\u{ab}', '\u{bb}', '\u{2019}', '\u{2026}'] {
            assert_eq!(face_for(c), Fallback::Primary, "{c}");
        }
    }

    #[test]
    fn covers_tells_the_characters_no_embedded_face_can_draw() {
        use super::covers;
        for c in ['a', '\u{e9}', '\u{153}', '\u{2019}', '\u{1F600}', '\u{1F44D}'] {
            assert!(covers(c), "U+{:04X}", c as u32);
        }
        for c in ['\u{1F1EB}', '\u{1F1F7}', '\u{4E2D}'] {
            assert!(!covers(c), "U+{:04X}", c as u32);
        }
    }

    #[test]
    fn plan_puts_every_char_on_its_own_grid_cell() {
        use super::{Item, plan};
        let it = |col, text, emoji| Item { col, text, emoji };
        assert_eq!(plan("a\u{1F3AC}b"), [it(0, "a", false), it(1, "\u{1F3AC}", true), it(2, "b", false)]);
        let six = "\u{1F600}".repeat(6) + " x";
        let p = plan(&six);
        assert_eq!(p.len(), 7);
        assert_eq!(p[6], it(6, " x", false));
        // ZWJ and VS16 take a cell but draw nothing.
        assert_eq!(plan("\u{2764}\u{FE0F}b"), [it(0, "\u{2764}", true), it(2, "b", false)]);
        assert_eq!(plan("a\u{200D}b"), [it(0, "a", false), it(2, "b", false)]);
        assert!(plan("").is_empty());
    }

    #[test]
    fn emoji_fit_stays_within_one_cell() {
        let cell = 7.2;
        let fit = super::emoji_fit('\u{1F600}', cell, 12.0);
        assert!(fit.size < 12.0 && fit.size > 3.0, "{}", fit.size);
        assert!(fit.dx >= 0.0 && fit.dx < 0.01, "{}", fit.dx);
        let face = ttf_parser::Face::parse(super::EMOJI, 0).unwrap();
        let adv = f32::from(face.glyph_hor_advance(face.glyph_index('\u{1F600}').unwrap()).unwrap()) / f32::from(face.units_per_em());
        assert!(adv * fit.size <= cell + 0.01);
    }

    #[test]
    fn fallback_font_is_truetype_with_licence() {
        assert_eq!(super::EMOJI.get(..4), Some(&[0, 1, 0, 0][..]));
        assert!(super::EMOJI_LICENSE.contains("SIL Open Font License"));
    }

    #[test]
    fn russian_alphabet_has_screenplay_metrics_in_every_face() {
        let alphabet = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя«»—";
        for data in [super::REGULAR, super::BOLD, super::ITALIC, super::BOLD_ITALIC] {
            let face = ttf_parser::Face::parse(data, 0).unwrap();
            for c in alphabet.chars().chain("ABCabc012 ".chars()) {
                let glyph = face.glyph_index(c).unwrap_or_else(|| panic!("missing {c}"));
                let advance = f32::from(face.glyph_hor_advance(glyph).unwrap()) / f32::from(face.units_per_em());
                assert!((advance - 0.6).abs() < 0.001, "{c}: {advance}");
            }
        }
    }

    #[test]
    fn fonts_are_truetype() {
        for f in [super::REGULAR, super::BOLD, super::ITALIC, super::BOLD_ITALIC] {
            assert_eq!(f.get(..4), Some(&[0, 1, 0, 0][..]));
        }
        assert!(super::LICENSE.contains("SIL Open Font License"));
    }
}
