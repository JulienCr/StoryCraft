//! PDF export, written with krilla: each laid-out page becomes a US Letter PDF page with the
//! text set in embedded (subsetted) Courier Badi, so it is selectable and searchable. Bold,
//! italic and bold italic use the matching faces; underlines are drawn as thin rules.
//!
//! A theatre document also prints its cast page after the title page, and an actor's script
//! paints a highlight behind one role's speeches ([`Extras`]).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashSet;

use krilla::Document;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, TextDirection};
use scriptcraft_doc::{Element, Script, Style, character_name};
use scriptcraft_geom::{CHAR_W, FONT_SIZE};
use scriptcraft_layout::{CastEntry, Layout, LineKind, Page, cast_pages, layout};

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

/// What a PDF adds to the laid-out pages.
#[derive(Clone, Debug, Default)]
pub struct Extras {
    /// The cast pages, printed right after the title page (or first, with no title page).
    pub cast: Vec<Page>,
    /// Names (as [`role_key`] writes them) whose speeches get a highlight behind them.
    pub highlight: HashSet<String>,
}

impl Extras {
    /// What an export of `script` with no session adds: the cast pages, from its cues, in a theatre document.
    pub fn for_script(script: &Script) -> Extras {
        let entries: Vec<CastEntry> = script.characters().into_iter().map(|name| CastEntry { name, description: String::new() }).collect();
        let cast = if script.settings.theatre.is_some() { cast_pages(script, &entries) } else { Vec::new() };
        Extras { cast, highlight: HashSet::new() }
    }
}

/// The key a speaker's name is compared by: its name without extensions (`(V.O.)`), in capitals.
pub fn role_key(cue: &str) -> String {
    character_name(cue).to_uppercase()
}

/// For each paragraph, the speaker of the dialogue block it belongs to (a cue and what follows it).
fn speakers(script: &Script) -> Vec<Option<String>> {
    let mut now: Option<String> = None;
    script
        .paras
        .iter()
        .map(|p| {
            match p.element {
                Element::Character => now = Some(role_key(&p.text)),
                Element::Parenthetical | Element::Dialogue => {}
                _ => now = None,
            }
            now.clone()
        })
        .collect()
}

/// One printed page: a laid-out page (index into `l.pages`) or a cast page (index into
/// [`Extras::cast`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    Page(usize),
    Cast(usize),
}

/// The pages to print, in order, with the `cast` cast pages after the title page (or first when
/// the selection has none).
pub fn sheet_order(l: &Layout, which: &[usize], cast: usize) -> Vec<Sheet> {
    let mut out = Vec::new();
    let mut cast = Some(cast).filter(|n| *n > 0);
    let mut cast_sheets = |out: &mut Vec<Sheet>| out.extend((0..cast.take().unwrap_or(0)).map(Sheet::Cast));
    for &i in which {
        let Some(page) = l.pages.get(i) else { continue };
        if !page.title_page {
            cast_sheets(&mut out);
        }
        out.push(Sheet::Page(i));
        if page.title_page {
            cast_sheets(&mut out);
        }
    }
    cast_sheets(&mut out);
    out
}

/// The boxes to paint behind the highlighted speeches of a page: x, top and width, points.
fn highlights(page: &Page, speaker: &[Option<String>], roles: &HashSet<String>) -> Vec<(f32, f32, f32)> {
    page.lines
        .iter()
        .filter(|ln| ln.kind == LineKind::Body)
        .filter(|ln| ln.para.and_then(|p| speaker.get(p)).and_then(Option::as_ref).is_some_and(|n| roles.contains(n)))
        .map(|ln| (ln.x, ln.y, (ln.text.chars().count() + ln.suffix.chars().count()) as f32 * CHAR_W))
        .collect()
}

/// Highlight colour behind an actor's lines.
const HIGHLIGHT: [u8; 3] = [0xff, 0xf5, 0x9d];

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

/// The pages a PDF of `which` prints, in sheet order: laid-out pages and cast pages.
fn sheets<'a>(l: &'a Layout, which: &[usize], extras: &'a Extras) -> Vec<&'a Page> {
    sheet_order(l, which, extras.cast.len())
        .into_iter()
        .filter_map(|sheet| match sheet {
            Sheet::Page(i) => l.pages.get(i),
            Sheet::Cast(i) => extras.cast.get(i),
        })
        .collect()
}

/// The text each draw call of a line sets, in drawing order: its segments, then its display-only suffix.
fn line_draws(line: &scriptcraft_layout::Line) -> Vec<Draw<'_>> {
    let mut out: Vec<Draw<'_>> =
        line.segments().into_iter().flat_map(|(col, text, _)| draws(line.x + col as f32 * CHAR_W, line.baseline(), text)).collect();
    out.extend(suffix_draws(line));
    out
}

/// What a PDF of `which` prints, per sheet and per line: the text of the line's draw calls, joined.
/// Whitespace-only runs are not drawn, so they are absent here too.
pub fn printed_lines(l: &Layout, which: &[usize], extras: &Extras) -> Vec<Vec<String>> {
    sheets(l, which, extras).into_iter().map(|page| page.lines.iter().map(|ln| line_draws(ln).iter().map(|d| d.text).collect()).collect()).collect()
}

/// The characters a PDF of `which` draws with no glyph in any embedded face, with how often each is drawn, by code point.
pub fn missing_glyphs(l: &Layout, which: &[usize], extras: &Extras) -> Vec<(char, usize)> {
    let mut found: std::collections::BTreeMap<char, usize> = std::collections::BTreeMap::new();
    for page in sheets(l, which, extras) {
        for d in page.lines.iter().flat_map(line_draws).filter(|d| !d.emoji) {
            for c in d.text.chars().filter(|c| !scriptcraft_fonts::covers(*c)) {
                *found.entry(c).or_default() += 1;
            }
        }
    }
    found.into_iter().collect()
}

/// Export an existing layout of `script`.
pub fn export_layout(script: &Script, l: &Layout) -> Result<Vec<u8>, PdfError> {
    export_pages_with(script, l, &(0..l.pages.len()).collect::<Vec<_>>(), &Extras::for_script(script))
}

/// Export some pages of a layout (indices into `l.pages`, in order; unknown ones are skipped).
pub fn export_pages(script: &Script, l: &Layout, which: &[usize]) -> Result<Vec<u8>, PdfError> {
    export_pages_with(script, l, which, &Extras::default())
}

/// [`export_pages`] with a cast page and a highlighted role.
pub fn export_pages_with(script: &Script, l: &Layout, which: &[usize], extras: &Extras) -> Result<Vec<u8>, PdfError> {
    let load = |b: &'static [u8]| Font::new(b.to_vec().into(), 0).ok_or(PdfError::Font);
    let faces =
        [load(scriptcraft_fonts::REGULAR)?, load(scriptcraft_fonts::BOLD)?, load(scriptcraft_fonts::ITALIC)?, load(scriptcraft_fonts::BOLD_ITALIC)?];
    let emoji = load(scriptcraft_fonts::EMOJI)?;
    let face = |st: Style| faces[usize::from(st.bold) + 2 * usize::from(st.italic)].clone();
    let mut doc = Document::new();
    let settings = || PageSettings::from_wh(l.page_width(), l.paper.height_pt());
    let rev = &script.settings.revision;
    let speaker = speakers(script);
    for sheet in sheet_order(l, which, extras.cast.len()) {
        let (page, idx) = match sheet {
            Sheet::Page(i) => (l.pages.get(i), Some(i)),
            Sheet::Cast(i) => (extras.cast.get(i), None),
        };
        let Some(page) = page else { continue };
        let Some(ps) = settings() else { return Err(PdfError::Write("bad page size".into())) };
        let mut p = doc.start_page_with(ps);
        let mut surface = p.surface();
        // Coloured revision pages: the page tinted with its revision set's colour.
        if rev.color_pages
            && let Some(set) = idx.and_then(|i| l.page_rev.get(i)).copied().flatten().and_then(|lvl| rev.set(lvl))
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
        for (x, y, w) in highlights(page, &speaker, &extras.highlight) {
            let mut pb = PathBuilder::new();
            if let Some(r) = Rect::from_xywh(x, y, w, scriptcraft_geom::LINE_H) {
                pb.push_rect(r);
            }
            if let Some(path) = pb.finish() {
                let [r, g, b] = HIGHLIGHT;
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

    fn play(style: scriptcraft_doc::TheatreStyle) -> Script {
        let mut s = Script::from_paras(vec![
            Para::new(Element::Character, "ARMAND (V.O.)"),
            Para::new(Element::Parenthetical, "(entrant)"),
            Para::new(Element::Dialogue, "Madame la Comtesse, vous voila."),
            Para::new(Element::Character, "LA COMTESSE"),
            Para::new(Element::Dialogue, "Armand."),
        ])
        .unwrap();
        s.settings = scriptcraft_doc::Settings::for_theatre(style);
        s
    }

    /// What the export draws, per layout line: x, baseline and text, suffix included.
    fn drawn(l: &Layout) -> Vec<(f32, f32, String)> {
        l.pages
            .iter()
            .flat_map(|p| &p.lines)
            .filter(|ln| ln.kind == LineKind::Body)
            .map(|ln| {
                let mut text = String::new();
                for (_, seg, _) in ln.segments() {
                    text.push_str(&draws(ln.x, ln.baseline(), seg).iter().map(|d| d.text).collect::<String>());
                }
                text.push_str(&suffix_draws(ln).iter().map(|d| d.text).collect::<String>());
                (ln.x, ln.baseline(), text.replace(' ', ""))
            })
            .collect()
    }

    #[test]
    fn each_speech_layout_is_drawn_where_the_layout_put_it() {
        use scriptcraft_doc::TheatreStyle::{Centered, Inline, Stacked};
        let left = 1.2 * 72.0;
        let rows = |style| drawn(&layout(&play(style)));
        let c = rows(Centered);
        assert_eq!(c[0].2, "ARMAND(V.O.)");
        assert!(c[0].0 > left && c[1].0 > left && c[2].0 == left, "name and stage direction centred, speech at the left: {c:?}");
        assert!(c[2].1 > c[1].1 && c[1].1 > c[0].1);
        let st = rows(Stacked);
        assert_eq!((st[0].0, st[2].0), (left, left));
        assert!(st[2].1 > st[0].1);
        let l = layout(&play(Stacked));
        let cue = l.pages[0].lines.iter().find(|x| x.element == Some(Element::Character)).unwrap();
        assert!(cue.segments().iter().all(|(_, _, s)| s.bold), "the name is set in the bold face");
        let inl = rows(Inline);
        assert_eq!(inl[0].2, "ARMAND(V.O.).\u{2014}", "the name carries its dash");
        assert!(inl.iter().take(3).all(|r| r.1 == inl[0].1), "name, stage direction and speech share a baseline");
        assert!(inl[0].0 == left && inl[1].0 > left && inl[2].0 > inl[1].0);
        for style in [Centered, Inline, Stacked] {
            assert!(export(&play(style)).unwrap().starts_with(b"%PDF-"));
        }
    }

    #[test]
    fn the_cast_page_follows_the_title_page_and_only_in_a_theatre_document() {
        let mut titled = play(scriptcraft_doc::TheatreStyle::Centered);
        titled.title.title = "La piece".into();
        let l = layout(&titled);
        assert!(l.pages[0].title_page);
        use Sheet::{Cast, Page};
        assert_eq!(sheet_order(&l, &[0, 1], 1), [Page(0), Cast(0), Page(1)]);
        assert_eq!(sheet_order(&l, &[0, 1], 2), [Page(0), Cast(0), Cast(1), Page(1)], "a long cast keeps its order");
        assert_eq!(sheet_order(&l, &[1], 1), [Cast(0), Page(1)]);
        assert_eq!(sheet_order(&l, &[0, 1, 9], 0), [Page(0), Page(1)]);
        assert_eq!(sheet_order(&l, &[], 1), [Cast(0)]);
        let theatre = play(scriptcraft_doc::TheatreStyle::Centered);
        let (with, without) = (export(&theatre).unwrap(), export_pages(&theatre, &layout(&theatre), &[0]).unwrap());
        assert_ne!(with, without, "the plain export of a play adds its cast page");
        assert!(Extras::for_script(&Script::new()).cast.is_empty(), "film has none");
        let cast = Extras::for_script(&theatre).cast;
        let names: Vec<&str> = cast[0].lines.iter().map(|x| x.text.as_str()).collect();
        assert!(names.contains(&"ARMAND") && names.contains(&"LA COMTESSE"), "{names:?}");
    }

    #[test]
    fn only_the_chosen_roles_speeches_get_a_highlight() {
        let s = play(scriptcraft_doc::TheatreStyle::Stacked);
        let l = layout(&s);
        let page = &l.pages[0];
        let roles: HashSet<String> = [role_key("armand")].into();
        let boxes = highlights(page, &speakers(&s), &roles);
        let rows: Vec<f32> = page.lines.iter().filter(|x| matches!(x.para, Some(0..=2))).map(|x| x.y).collect();
        assert_eq!(boxes.iter().map(|b| b.1).collect::<Vec<_>>(), rows, "cue, stage direction and speech, nothing of the other role");
        let dialogue = page.lines.iter().find(|x| x.para == Some(2)).unwrap();
        assert_eq!(boxes[2], (dialogue.x, dialogue.y, dialogue.text.chars().count() as f32 * CHAR_W));
        assert!(highlights(page, &speakers(&s), &HashSet::new()).is_empty());
        let other: HashSet<String> = [role_key("La Comtesse")].into();
        assert_eq!(highlights(page, &speakers(&s), &other).len(), 2);
        let extras = Extras { highlight: roles, ..Extras::default() };
        assert_ne!(export_pages_with(&s, &l, &[0], &extras).unwrap(), export_pages(&s, &l, &[0]).unwrap());
    }

    #[test]
    fn the_audit_names_what_no_face_can_draw_and_reads_what_the_pdf_sets() {
        let s = Script::from_paras(vec![Para::new(Element::Action, "Caf\u{e9} \u{1F600} \u{1F1EB}\u{1F1F7} \u{1F1EB}")]).unwrap();
        let l = layout(&s);
        let all: Vec<usize> = (0..l.pages.len()).collect();
        let none = Extras::default();
        assert_eq!(missing_glyphs(&l, &all, &none), [('\u{1F1EB}', 2), ('\u{1F1F7}', 1)]);
        let lines = printed_lines(&l, &all, &none);
        assert!(lines.iter().flatten().any(|t| t.starts_with("Caf\u{e9}")), "{lines:?}");
        assert!(missing_glyphs(&layout(&Script::new()), &[0], &none).is_empty());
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
