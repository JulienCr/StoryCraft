//! Colour tokens for the light and dark themes (our own palette).

use egui::{Color32, Visuals};

#[derive(Clone, Copy)]
pub struct Tokens {
    pub dark: bool,
    /// Menu bar, top bar, toolbar, status bar.
    pub chrome: Color32,
    pub chrome_line: Color32,
    /// Sidebars.
    pub panel: Color32,
    /// The desk behind the pages.
    pub desk: Color32,
    /// The page: the brightest surface of the window in both themes.
    pub paper: Color32,
    pub paper_edge: Color32,
    /// Text on the page (dark on both themes' paper).
    pub ink: Color32,
    /// Page numbers, (MORE), scene numbers.
    pub ink_soft: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    /// The indigo accent for text, lines and outlines.
    pub accent: Color32,
    /// The accent as a filled background (white text on it).
    pub accent_fill: Color32,
    pub selection: Color32,
    pub caret: Color32,
    /// Amber for something waiting on the author: text, and the pill behind it.
    pub warn: Color32,
    pub warn_soft: Color32,
    pub card: Color32,
    pub card_band: [Color32; 4],
}

/// Corner radius of every control and panel card, in points.
pub const RADIUS: u8 = 6;

impl Tokens {
    pub fn get(dark: bool) -> Tokens {
        if dark {
            Tokens {
                dark,
                chrome: Color32::from_rgb(0x1a, 0x1d, 0x24),
                chrome_line: Color32::from_rgb(0x2e, 0x33, 0x3f),
                panel: Color32::from_rgb(0x21, 0x25, 0x2d),
                desk: Color32::from_rgb(0x13, 0x15, 0x1a),
                paper: Color32::from_rgb(0xe6, 0xe2, 0xd8),
                paper_edge: Color32::from_rgb(0x3a, 0x3e, 0x4a),
                ink: Color32::from_rgb(0x1c, 0x1c, 0x20),
                ink_soft: Color32::from_rgb(0x6b, 0x6d, 0x78),
                text: Color32::from_rgb(0xe6, 0xe8, 0xed),
                text_soft: Color32::from_rgb(0x98, 0x9e, 0xab),
                accent: Color32::from_rgb(0x9a, 0xa4, 0xff),
                accent_fill: Color32::from_rgb(0x58, 0x60, 0xe0),
                selection: Color32::from_rgba_unmultiplied(0x58, 0x60, 0xe0, 70),
                caret: Color32::from_rgb(0x38, 0x3c, 0xc4),
                warn: Color32::from_rgb(0xf2, 0xc8, 0x6b),
                warn_soft: Color32::from_rgb(0x4a, 0x3b, 0x17),
                card: Color32::from_rgb(0x2a, 0x2e, 0x37),
                card_band: [
                    Color32::from_rgb(0x55, 0x6c, 0xd6),
                    Color32::from_rgb(0x3f, 0x9c, 0x8a),
                    Color32::from_rgb(0xc0, 0x84, 0x3c),
                    Color32::from_rgb(0xa8, 0x5c, 0x9a),
                ],
            }
        } else {
            Tokens {
                dark,
                chrome: Color32::from_rgb(0xf4, 0xf5, 0xf9),
                chrome_line: Color32::from_rgb(0xdc, 0xdf, 0xe8),
                panel: Color32::from_rgb(0xf9, 0xfa, 0xfc),
                desk: Color32::from_rgb(0xe3, 0xe6, 0xed),
                paper: Color32::WHITE,
                paper_edge: Color32::from_rgb(0xc9, 0xce, 0xd9),
                ink: Color32::from_rgb(0x17, 0x18, 0x1c),
                ink_soft: Color32::from_rgb(0x6e, 0x73, 0x81),
                text: Color32::from_rgb(0x1c, 0x1f, 0x29),
                text_soft: Color32::from_rgb(0x62, 0x68, 0x78),
                accent: Color32::from_rgb(0x4f, 0x46, 0xe5),
                accent_fill: Color32::from_rgb(0x4f, 0x46, 0xe5),
                selection: Color32::from_rgba_unmultiplied(0x4f, 0x46, 0xe5, 56),
                caret: Color32::from_rgb(0x37, 0x30, 0xa3),
                warn: Color32::from_rgb(0x85, 0x55, 0x00),
                warn_soft: Color32::from_rgb(0xfb, 0xe7, 0xb0),
                card: Color32::WHITE,
                card_band: [
                    Color32::from_rgb(0x4c, 0x6e, 0xf5),
                    Color32::from_rgb(0x2f, 0x9e, 0x86),
                    Color32::from_rgb(0xe0, 0x8e, 0x2b),
                    Color32::from_rgb(0xb5, 0x4f, 0xa6),
                ],
            }
        }
    }

    /// egui visuals in our colours: 6 px corners, 1 px dividers, one light shadow, flat fills.
    pub fn visuals(&self) -> Visuals {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        let radius = egui::CornerRadius::same(RADIUS);
        let shadow = egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(if self.dark { 90 } else { 30 }) };
        v.panel_fill = self.chrome;
        v.window_fill = self.panel;
        v.window_stroke = egui::Stroke::new(1.0, self.chrome_line);
        v.window_corner_radius = radius;
        v.menu_corner_radius = radius;
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        v.extreme_bg_color = if self.dark { Color32::from_rgb(0x17, 0x19, 0x1e) } else { Color32::WHITE };
        v.selection.bg_fill = self.accent_fill;
        v.selection.stroke.color = Color32::WHITE;
        v.hyperlink_color = self.accent;
        let (idle, hover, press) = if self.dark {
            (Color32::from_rgb(0x2a, 0x2f, 0x3a), Color32::from_rgb(0x34, 0x3a, 0x47), Color32::from_rgb(0x3e, 0x45, 0x54))
        } else {
            (Color32::from_rgb(0xee, 0xf0, 0xf6), Color32::from_rgb(0xe4, 0xe7, 0xf0), Color32::from_rgb(0xd8, 0xdc, 0xe8))
        };
        let line = egui::Stroke::new(1.0, self.chrome_line);
        v.widgets.noninteractive.bg_stroke = line;
        for (w, fill) in
            [(&mut v.widgets.inactive, idle), (&mut v.widgets.hovered, hover), (&mut v.widgets.active, press), (&mut v.widgets.open, hover)]
        {
            w.corner_radius = radius;
            w.weak_bg_fill = fill;
            w.bg_fill = fill;
            w.bg_stroke = line;
        }
        v.widgets.noninteractive.corner_radius = radius;
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, self.accent.gamma_multiply(0.6));
        v.override_text_color = Some(self.text);
        v
    }
}

/// Name of the font family used by the « StoryCraft » wordmark and nothing else.
pub const WORDMARK_FAMILY: &str = "wordmark";

/// Register Source Serif 4 SemiBold as the wordmark family (it is not a fallback of any other family).
pub fn add_wordmark_font(fonts: &mut egui::FontDefinitions) {
    fonts.font_data.insert("source-serif-4-semibold".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::WORDMARK)));
    fonts.families.insert(egui::FontFamily::Name(WORDMARK_FAMILY.into()), vec!["source-serif-4-semibold".into()]);
}

/// Register the monochrome emoji font as the last-resort glyph source of every family.
/// Display only: the document text is never altered.
pub fn add_emoji_fallback(fonts: &mut egui::FontDefinitions) {
    fonts.font_data.insert("noto-emoji".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::EMOJI)));
    for names in fonts.families.values_mut() {
        names.push("noto-emoji".into());
    }
}

#[cfg(test)]
mod wordmark_tests {
    #[test]
    fn the_wordmark_family_is_its_own_and_no_other_family_falls_back_to_it() {
        let mut fonts = egui::FontDefinitions::default();
        let others: Vec<_> = fonts.families.keys().cloned().collect();
        super::add_wordmark_font(&mut fonts);
        assert_eq!(fonts.families[&egui::FontFamily::Name(super::WORDMARK_FAMILY.into())], ["source-serif-4-semibold"]);
        for family in others {
            assert!(!fonts.families[&family].iter().any(|n| n == "source-serif-4-semibold"), "{family:?}");
        }
    }

    #[test]
    fn the_wordmark_family_measures_differently_from_courier() {
        let ctx = egui::Context::default();
        let mut app = crate::ScriptApp::new(scriptcraft_engine::Session::new(Default::default()));
        app.install_fonts(&ctx);
        let width = |family: egui::FontFamily| {
            let mut w = 0.0;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                w = ui
                    .ctx()
                    .fonts_mut(|f| f.layout_no_wrap("StoryCraft".into(), egui::FontId::new(19.0, family.clone()), egui::Color32::BLACK).size().x);
            });
            out.textures_delta.clear();
            w
        };
        let serif = width(egui::FontFamily::Name(super::WORDMARK_FAMILY.into()));
        let mono = width(egui::FontFamily::Name("courier".into()));
        assert!(serif > 20.0 && (serif - mono).abs() > 5.0, "serif {serif} vs courier {mono}: the wordmark is not drawn in its own face");
    }
}

#[cfg(test)]
mod emoji_tests {
    use super::add_emoji_fallback;

    fn page_fonts() -> egui::FontDefinitions {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("courier-badi".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::REGULAR)));
        fonts.families.insert(egui::FontFamily::Name("courier".into()), vec!["courier-badi".into()]);
        fonts
    }

    fn width(fonts: egui::FontDefinitions, text: &str) -> f32 {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut w = 0.0;
        let family = egui::FontFamily::Name("courier".into());
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            w = ui.ctx().fonts_mut(|f| f.layout_no_wrap(text.into(), egui::FontId::new(14.0, family.clone()), egui::Color32::BLACK).size().x);
        });
        out.textures_delta.clear();
        w
    }

    #[test]
    fn the_apps_real_font_setup_resolves_emoji_through_the_fallback() {
        let measure = |ctx: &egui::Context| {
            let mut w = 0.0;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let id = egui::FontId::new(14.0, egui::FontFamily::Name("courier".into()));
                w = ui.ctx().fonts_mut(|f| f.layout_no_wrap("\u{1F3AC}".into(), id, egui::Color32::BLACK).size().x);
            });
            out.textures_delta.clear();
            w
        };
        let bare = egui::Context::default();
        bare.set_fonts(page_fonts());
        let ctx = egui::Context::default();
        let mut app = crate::ScriptApp::new(scriptcraft_engine::Session::new(Default::default()));
        app.install_fonts(&ctx);
        assert!((measure(&ctx) - measure(&bare)).abs() > 0.01, "app fonts draw the missing glyph for an emoji");
    }

    #[test]
    fn page_family_draws_emoji_only_with_the_fallback_registered() {
        let base = page_fonts();
        let mut with = base.clone();
        add_emoji_fallback(&mut with);
        assert!(with.families.values().all(|f| f.last().map(String::as_str) == Some("noto-emoji")));
        let missing = width(base, "\u{1F3AC}");
        let found = width(with, "\u{1F3AC}");
        assert!((found - missing).abs() > 0.01, "emoji width unchanged: {found} vs {missing}");
    }
}
