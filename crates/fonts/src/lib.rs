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

/// Resolve the face for `c`: Courier Badi unless it lacks the glyph and the emoji font has one.
/// Display only: the document text is never altered.
pub fn face_for(c: char) -> Fallback {
    static PRIMARY: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
    static EMOJI_FACE: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
    let has = |f: Option<&ttf_parser::Face<'static>>| f.is_some_and(|f| f.glyph_index(c).is_some());
    if has(parsed(REGULAR, &PRIMARY)) || !has(parsed(EMOJI, &EMOJI_FACE)) { Fallback::Primary } else { Fallback::Emoji }
}

/// Split `text` into maximal runs drawn by the same face, in order. Concatenating the runs gives `text`.
pub fn runs(text: &str) -> Vec<(Fallback, &str)> {
    let mut out: Vec<(Fallback, &str)> = Vec::new();
    let mut start = 0;
    let mut cur: Option<Fallback> = None;
    for (i, c) in text.char_indices() {
        let f = face_for(c);
        if let Some(k) = cur
            && k != f
        {
            out.push((k, &text[start..i]));
            start = i;
        }
        cur = Some(f);
    }
    if let Some(k) = cur {
        out.push((k, &text[start..]));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn emoji_resolve_to_the_fallback_font_not_the_primary() {
        use super::{Fallback, face_for, runs};
        assert_eq!(face_for('a'), Fallback::Primary);
        assert_eq!(face_for('\u{e9}'), Fallback::Primary);
        for c in ['\u{1F600}', '\u{1F3AC}', '\u{2764}', '\u{2B50}'] {
            assert_eq!(face_for(c), Fallback::Emoji, "{c}");
        }
        let r = runs("Hi \u{1F600}\u{1F3AC} ok");
        assert_eq!(r, [(Fallback::Primary, "Hi "), (Fallback::Emoji, "\u{1F600}\u{1F3AC}"), (Fallback::Primary, " ok")]);
        assert!(runs("").is_empty());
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
