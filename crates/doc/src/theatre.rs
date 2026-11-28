//! The French theatre profile: how a speech is laid out (D-016) and the formats that go with it.
//!
//! A document is a theatre document when `Settings::theatre` holds a style; film and TV leave it
//! `None`. The profile is A4, and the three styles differ only in how a speaker's name sits
//! against the speech:
//!
//! - `centered`: the name centred in capitals, the speech below it.
//! - `inline`: the name in capitals opens the speech's first row (`NOM. — texte`).
//! - `stacked`: the name at the left in bold, the speech on the next row.

use serde::{Deserialize, Serialize};

use crate::{Align, Element, ElementFormat, Paper, Settings};

/// Left edge of the text block on A4, inches (symmetric with [`BLOCK_RIGHT`] around the page centre).
pub const BLOCK_LEFT: f32 = 1.2;
/// Right edge of the text block on A4, inches.
pub const BLOCK_RIGHT: f32 = 7.07;

/// How a speaker's name and speech are set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TheatreStyle {
    Centered,
    Inline,
    Stacked,
}

impl TheatreStyle {
    pub const ALL: [TheatreStyle; 3] = [TheatreStyle::Centered, TheatreStyle::Inline, TheatreStyle::Stacked];

    /// The default style of a new play.
    pub const DEFAULT: TheatreStyle = TheatreStyle::Centered;

    pub const fn id(self) -> &'static str {
        match self {
            TheatreStyle::Centered => "centered",
            TheatreStyle::Inline => "inline",
            TheatreStyle::Stacked => "stacked",
        }
    }

    /// The English display name (the window translates it).
    pub const fn name(self) -> &'static str {
        match self {
            TheatreStyle::Centered => "Centred Name",
            TheatreStyle::Inline => "Inline Name",
            TheatreStyle::Stacked => "Bold Name on Its Own Line",
        }
    }

    /// The style named `s` (its id, any case); `None` for anything else.
    pub fn parse(s: &str) -> Option<TheatreStyle> {
        TheatreStyle::ALL.into_iter().find(|t| t.id().eq_ignore_ascii_case(s.trim()))
    }

    /// The format of a speech element in this style.
    pub fn speech_format(self, e: Element) -> Option<ElementFormat> {
        let mut f = ElementFormat::default_for(e);
        (f.left, f.right) = (BLOCK_LEFT, BLOCK_RIGHT);
        match e {
            Element::Character => {
                f.before = 1;
                f.align = if self == TheatreStyle::Centered { Align::Center } else { Align::Left };
            }
            Element::Parenthetical => {
                f.before = 0;
                if self == TheatreStyle::Centered {
                    (f.left, f.right, f.align) = (BLOCK_LEFT + 0.5, BLOCK_RIGHT - 0.5, Align::Center);
                } else {
                    f.align = Align::Left;
                }
            }
            Element::Dialogue => {
                f.before = 0;
                f.align = Align::Left;
            }
            _ => return None,
        }
        Some(f)
    }
}

impl Settings {
    /// Make this a theatre document in `style`: only the speech formats change.
    pub fn set_theatre_style(&mut self, style: TheatreStyle) {
        self.theatre = Some(style);
        for e in [Element::Character, Element::Parenthetical, Element::Dialogue] {
            if let Some(f) = style.speech_format(e) {
                self.elements.set(e, f);
            }
        }
    }

    /// The settings a theatre document in `style` starts from: A4 and the profile's formats.
    pub fn for_theatre(style: TheatreStyle) -> Settings {
        let mut s = Settings::default();
        s.apply_theatre_profile(style);
        s
    }

    /// Put the theatre profile's paper and formats into these settings (other options are kept).
    pub(crate) fn apply_theatre_profile(&mut self, style: TheatreStyle) {
        self.page.paper = Paper::A4;
        let mut set = |e: Element, edit: &dyn Fn(&mut ElementFormat)| {
            let mut f = self.elements.get(e);
            (f.left, f.right) = (BLOCK_LEFT, BLOCK_RIGHT);
            edit(&mut f);
            self.elements.set(e, f);
        };
        set(Element::SceneHeading, &|f| {
            f.align = Align::Center;
            f.before = 2;
        });
        set(Element::Action, &|f| f.left = BLOCK_LEFT + 1.5);
        set(Element::Transition, &|f| f.left = 4.0);
        set(Element::Shot, &|_| {});
        set(Element::General, &|f| {
            f.align = Align::Center;
            f.uppercase = true;
            f.new_page = true;
            f.enter = Element::SceneHeading;
        });
        self.set_theatre_style(style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for s in TheatreStyle::ALL {
            assert_eq!(TheatreStyle::parse(s.id()), Some(s));
            assert_eq!(serde_json::to_value(s).ok().and_then(|v| v.as_str().map(str::to_string)), Some(s.id().to_string()));
        }
        assert_eq!(TheatreStyle::parse(" INLINE "), Some(TheatreStyle::Inline));
        assert_eq!(TheatreStyle::parse("film"), None);
        assert_eq!(TheatreStyle::parse(""), None);
    }

    #[test]
    fn changing_the_style_touches_only_the_speech_formats() {
        let mut s = Settings::for_theatre(TheatreStyle::Centered);
        let before = s.clone();
        s.set_theatre_style(TheatreStyle::Stacked);
        assert_eq!(s.theatre, Some(TheatreStyle::Stacked));
        assert_eq!(s.elements.get(Element::Character).align, Align::Left);
        assert_eq!(before.elements.get(Element::Character).align, Align::Center);
        for e in [Element::SceneHeading, Element::Action, Element::General, Element::Transition, Element::Shot] {
            assert_eq!(s.elements.get(e), before.elements.get(e), "{e:?}");
        }
        assert_eq!(s.page, before.page);
    }

    #[test]
    fn the_profile_is_a4_with_a_centred_block() {
        let s = Settings::for_theatre(TheatreStyle::Inline);
        assert_eq!(s.page.paper, Paper::A4);
        let d = s.elements.get(Element::Dialogue);
        let centre = (d.left + d.right) / 2.0 * 72.0;
        assert!((centre - Paper::A4.width_pt() / 2.0).abs() < 1.0, "{centre}");
        assert_eq!(Settings::default().theatre, None);
    }
}
