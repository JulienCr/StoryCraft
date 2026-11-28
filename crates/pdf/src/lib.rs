//! PDF export, written with krilla: each laid-out page becomes a US Letter PDF page with the
//! text set in embedded (subsetted) Courier Badi, so it is selectable and searchable. Bold,
//! italic and bold italic use the matching faces; underlines are drawn as thin rules.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use krilla::Document;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, TextDirection};
use scriptcraft_doc::Script;
use scriptcraft_doc::Style;
use scriptcraft_geom::{CHAR_W, FONT_SIZE};
use scriptcraft_layout::{Layout, layout};

#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum PdfError {
    #[error("the embedded font could not be loaded")]
    Font,
    #[error("PDF writing failed: {0}")]
    Write(String),
}

/// Export a script as PDF bytes.
pub fn export(script: &Script) -> Result<Vec<u8>, PdfError> {
    export_layout(script, &layout(script))
}

/// Which pages to print or export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// First script page number (inclusive); `None` = from the start.
    pub from: Option<usize>,
    /// Last script page number (inclusive); `None` = to the end.
    pub to: Option<usize>,
    /// Include the title page (when the script has one).
    pub title_page: bool,
    /// Only pages with revision marks (the title page still follows `title_page`).
    pub revised_only: bool,
}

impl Default for Selection {
    fn default() -> Self {
        Selection { from: None, to: None, title_page: true, revised_only: false }
    }
}

impl Selection {
    /// Whether this selection keeps a page.
    pub fn keeps(&self, page: &scriptcraft_layout::Page) -> bool {
        if page.title_page {
            return self.title_page;
        }
        let n = page.number.unwrap_or(0);
        self.from.is_none_or(|f| n >= f) && self.to.is_none_or(|t| n <= t)
    }

    /// Indices (into `l.pages`) of the pages kept.
    pub fn pages(&self, l: &Layout) -> Vec<usize> {
        let revised = |i: usize| l.page_rev.get(i).copied().flatten().is_some();
        l.pages.iter().enumerate().filter(|(i, p)| self.keeps(p) && (p.title_page || !self.revised_only || revised(*i))).map(|(i, _)| i).collect()
    }
}

/// One text draw call: position, font size and whether it uses the emoji fallback font.
#[derive(Debug, PartialEq)]
struct Draw<'a> {
    x: f32,
    y: f32,
    size: f32,
    emoji: bool,
    text: &'a str,
}

/// Draw calls for `text` starting at `x`: every char on its own grid cell, each emoji scaled into one cell.
fn draws(x: f32, baseline: f32, text: &str) -> Vec<Draw<'_>> {
    scriptcraft_fonts::plan(text)
        .into_iter()
        .filter(|it| it.emoji || !it.text.trim().is_empty())
        .map(|it| {
            let cx = x + it.col as f32 * CHAR_W;
            let Some(c) = it.text.chars().next().filter(|_| it.emoji) else {
                return Draw { x: cx, y: baseline, size: FONT_SIZE, emoji: false, text: it.text };
            };
            let fit = scriptcraft_fonts::emoji_fit(c, CHAR_W, FONT_SIZE);
            Draw { x: cx + fit.dx, y: baseline - fit.up, size: fit.size, emoji: true, text: it.text }
        })
        .collect()
}

/// Draw calls for a line's display-only suffix, which starts on the cell right after its text.
fn suffix_draws(line: &scriptcraft_layout::Line) -> Vec<Draw<'_>> {
    if line.suffix.trim().is_empty() {
        return Vec::new();
    }
    draws(line.x + line.text.chars().count() as f32 * CHAR_W, line.baseline(), &line.suffix)
}

/// Export an existing layout of `script`.
pub fn export_layout(script: &Script, l: &Layout) -> Result<Vec<u8>, PdfError> {
    export_pages(script, l, &(0..l.pages.len()).collect::<Vec<_>>())
}

/// Export some pages of a layout (indices into `l.pages`, in order; unknown ones are skipped).
pub fn export_pages(script: &Script, l: &Layout, which: &[usize]) -> Result<Vec<u8>, PdfError> {
    let load = |b: &'static [u8]| Font::new(b.to_vec().into(), 0).ok_or(PdfError::Font);
    let faces =
        [load(scriptcraft_fonts::REGULAR)?, load(scriptcraft_fonts::BOLD)?, load(scriptcraft_fonts::ITALIC)?, load(scriptcraft_fonts::BOLD_ITALIC)?];
    let emoji = load(scriptcraft_fonts::EMOJI)?;
    let face = |st: Style| faces[usize::from(st.bold) + 2 * usize::from(st.italic)].clone();
    let mut doc = Document::new();
    let settings = || PageSettings::from_wh(l.page_width(), l.paper.height_pt());
    let rev = &script.settings.revision;
    for (page, idx) in which.iter().filter_map(|i| l.pages.get(*i).map(|p| (p, *i))) {
        let Some(ps) = settings() else { return Err(PdfError::Write("bad page size".into())) };
        let mut p = doc.start_page_with(ps);
        let mut surface = p.surface();
        // Coloured revision pages: the page tinted with its revision set's colour.
        if rev.color_pages
            && let Some(set) = l.page_rev.get(idx).copied().flatten().and_then(|lvl| rev.set(lvl))
            && set.color != [0xff, 0xff, 0xff]
        {
            let [r, g, b] = set.color;
            let mut pb = PathBuilder::new();
            if let Some(rect) = Rect::from_xywh(0.0, 0.0, l.page_width(), l.paper.height_pt()) {
                pb.push_rect(rect);
            }
            if let Some(path) = pb.finish() {
                surface.set_fill(Some(Fill { paint: krilla::color::rgb::Color::new(r, g, b).into(), ..Fill::default() }));
                surface.draw_path(&path);
                surface.set_fill(Some(Fill::default()));
            }
        }
        for line in &page.lines {
            for (col, text, st) in line.segments() {
                let x = line.x + col as f32 * CHAR_W;
                for d in draws(x, line.baseline(), text) {
                    let f = if d.emoji { emoji.clone() } else { face(st) };
                    surface.draw_text(Point::from_xy(d.x, d.y), f, d.size, d.text, false, TextDirection::Auto);
                }
                if st.underline {
                    let w = text.chars().count() as f32 * CHAR_W;
                    let mut pb = PathBuilder::new();
                    if let Some(r) = Rect::from_xywh(x, line.baseline() + 1.6, w, 0.6) {
                        pb.push_rect(r);
                    }
                    if let Some(path) = pb.finish() {
                        surface.set_fill(Some(Fill::default()));
                        surface.draw_path(&path);
                    }
                }
            }
            for d in suffix_draws(line) {
                let f = if d.emoji { emoji.clone() } else { face(Style::PLAIN) };
                surface.draw_text(Point::from_xy(d.x, d.y), f, d.size, d.text, false, TextDirection::Auto);
            }
        }
        surface.finish();
        p.finish();
    }
    let t = &script.title;
    let mut meta = Metadata::new().creator("ScriptCraft".to_string()).producer("ScriptCraft (krilla)".to_string());
    if !t.title.trim().is_empty() {
        meta = meta.title(t.title.trim().to_string());
    }
    if !t.author.trim().is_empty() {
        meta = meta.authors(vec![t.author.trim().to_string()]);
    }
    doc.set_metadata(meta);
    doc.finish().map_err(|e| PdfError::Write(format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use scriptcraft_doc::{Element, Para};

    use super::*;

    #[test]
    fn russian_script_exports_in_every_style() {
        let mut s = Script::from_paras(vec![Para::new(Element::Action, "Ёжик ждёт у окна. Алёна говорит: «Всё готово?»")]).unwrap();
        s.title.title = "Ночной разговор".into();
        s.title.author = "Алёна Ёлкина".into();
        for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
            let end = s.paras[0].text.len();
            s.set_flag(scriptcraft_doc::Pos::new(0, 0), scriptcraft_doc::Pos::new(0, end), scriptcraft_doc::Flag::Bold, bold);
            s.set_flag(scriptcraft_doc::Pos::new(0, 0), scriptcraft_doc::Pos::new(0, end), scriptcraft_doc::Flag::Italic, italic);
            assert!(export(&s).unwrap().starts_with(b"%PDF-"));
        }
    }

    #[test]
    fn emoji_are_embedded_through_the_fallback_font() {
        let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        let emoji = Script::from_paras(vec![Para::new(Element::Action, "Cut to \u{1F3AC} now")]).unwrap();
        let plain = Script::from_paras(vec![Para::new(Element::Action, "Cut to now")]).unwrap();
        assert!(has(&export(&emoji).unwrap(), b"NotoEmoji"));
        assert!(!has(&export(&plain).unwrap(), b"NotoEmoji"));
    }

    #[test]
    fn text_after_emoji_stays_on_the_grid_and_emoji_fit_one_cell() {
        let text = "\u{1F600}".repeat(6) + " x";
        let d = draws(100.0, 50.0, &text);
        assert_eq!(d.len(), 7);
        // " x" starts after exactly six cells, and its x is the grid position of the x char.
        assert_eq!(d[6].text, " x");
        assert_eq!(d[6].x, 100.0 + 6.0 * CHAR_W);
        for (i, e) in d[..6].iter().enumerate() {
            assert!(e.emoji && e.size < FONT_SIZE);
            assert!((e.x - (100.0 + i as f32 * CHAR_W)).abs() < 0.01);
            assert!(e.y < 50.0, "emoji is lifted to the line body");
        }
        assert_eq!(d[0].size, scriptcraft_fonts::emoji_fit('\u{1F600}', CHAR_W, FONT_SIZE).size);
        // ZWJ and VS16 take a cell and draw nothing.
        let j = draws(0.0, 0.0, "\u{2764}\u{FE0F}b");
        assert_eq!(j.iter().map(|d| (d.text, d.x)).collect::<Vec<_>>(), [("\u{2764}", j[0].x), ("b", 2.0 * CHAR_W)]);
    }

    #[test]
    fn suffix_is_drawn_on_the_cell_after_the_text() {
        let line = scriptcraft_layout::Line {
            kind: scriptcraft_layout::LineKind::Body,
            element: None,
            x: 108.0,
            y: 200.0,
            text: "ANNA".into(),
            suffix: " (CONT'D)".into(),
            spans: Vec::new(),
            para: None,
            start: 0,
            end: 4,
        };
        let d = suffix_draws(&line);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].text, d[0].x, d[0].y), (" (CONT'D)", 108.0 + 4.0 * CHAR_W, line.baseline()));
        assert!(suffix_draws(&scriptcraft_layout::Line { suffix: String::new(), ..line }).is_empty());
    }

    #[test]
    fn each_verse_line_of_a_speech_is_drawn_on_its_own_baseline() {
        let verses = ["Quand je vous aurai dit", "ce que je viens de voir,", "Vous comprendrez, Monsieur", "l'effroi qui me dévore."];
        let s = Script::from_paras(vec![Para::new(Element::Character, "CLARA"), Para::new(Element::Dialogue, verses.join("\n"))]).unwrap();
        let l = layout(&s);
        let mut rows: Vec<(f32, String)> = Vec::new();
        for line in l.pages[0].lines.iter().filter(|ln| ln.element == Some(Element::Dialogue)) {
            let mut text = String::new();
            for (_, seg, _) in line.segments() {
                text.push_str(&draws(line.x, line.baseline(), seg).iter().map(|d| d.text).collect::<String>());
            }
            rows.push((line.baseline(), text));
        }
        let drawn: Vec<String> = rows.iter().map(|(_, t)| t.replace(' ', "")).collect();
        assert_eq!(drawn, verses.map(|v| v.replace(' ', "")).to_vec());
        assert!(rows.windows(2).all(|w| w[1].0 > w[0].0), "{rows:?}");
        assert!(export(&s).unwrap().starts_with(b"%PDF-"));
    }

    #[test]
    fn writes_pages() {
        let mut s = Script::from_paras((0..80).map(|i| Para::new(Element::Action, format!("Line {i} & more."))).collect()).unwrap();
        s.title.title = "Test".into();
        let bytes = export(&s).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 1000);
        assert!(export(&Script::new()).unwrap().starts_with(b"%PDF-"));
        let mut st = Script::from_paras(vec![Para::new(Element::Action, "Plain bold italic under")]).unwrap();
        st.set_flag(scriptcraft_doc::Pos::new(0, 6), scriptcraft_doc::Pos::new(0, 10), scriptcraft_doc::Flag::Bold, true);
        st.set_flag(scriptcraft_doc::Pos::new(0, 11), scriptcraft_doc::Pos::new(0, 17), scriptcraft_doc::Flag::Italic, true);
        st.set_flag(scriptcraft_doc::Pos::new(0, 18), scriptcraft_doc::Pos::new(0, 23), scriptcraft_doc::Flag::Underline, true);
        let styled = export(&st).unwrap();
        assert!(styled.len() > export(&Script::from_paras(vec![Para::new(Element::Action, "Plain bold italic under")]).unwrap()).unwrap().len());
    }
}
