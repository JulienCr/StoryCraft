//! Project notes in the window (SC-015b): the Navigator list beside the script notes, the editor and
//! the notes of the scene in the Inspector, the margin pastilles, and the repair actions of the
//! notes whose block or passage is gone.
//!
//! Every change is an `annotation.*` command, so one undo step each. The editor writes on an explicit
//! save, never per keystroke; what is typed and not saved is a draft that costs no step.

use std::collections::HashMap;

use egui::{RichText, Ui};
use serde_json::Value;

use crate::i18n::Language;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
pub use web::*;

/// What a repair card shows about one note.
#[derive(Clone, Debug)]
pub struct Brief {
    pub id: String,
    pub text: String,
    /// The words the note was anchored on, for a passage note.
    pub quote: Option<String>,
    pub has_history: bool,
}

/// What a click on a repair card asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Repair {
    Reanchor(String),
    Detach(String),
    AskDelete(String),
    Delete(String),
    CancelDelete,
    /// Re-anchor note `id` on the words at `start..end` of block `block`: one of the suggested places.
    MoveTo {
        id: String,
        block: String,
        start: usize,
        end: usize,
    },
    /// Go to the note's block and open it in the Inspector.
    Open(String),
}

/// A block that holds the words of a note whose passage moved. It is shown, never chosen for the author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub block: String,
    /// The block's text now.
    pub text: String,
    /// Where the words sit in it, in bytes.
    pub start: usize,
    pub end: usize,
}

/// What the repair rows need from the window: the notes they may act on and where « Réancrer » would put one.
#[derive(Default)]
pub struct RepairCtx {
    pub briefs: HashMap<String, Brief>,
    /// The first words of every note, by id, for the lines that name a note.
    pub titles: HashMap<String, String>,
    /// The anchor of the current selection, or the English hint saying why there is none.
    pub target: Option<Result<Value, &'static str>>,
    /// The note whose deletion waits for a confirmation.
    pub confirming: Option<String>,
    /// Where the words of each note that lost its place may be now, by note id.
    pub places: HashMap<String, Vec<Place>>,
}

/// A delete button that asks first when the note has a history to lose.
fn delete_button(ui: &mut Ui, lang: Language, ctx: &RepairCtx, brief: &Brief) -> Option<Repair> {
    if ctx.confirming.as_deref() == Some(brief.id.as_str()) {
        ui.label(RichText::new(lang.text("Delete this note and its history?")).strong());
        return ui
            .horizontal(|ui| {
                if ui.button(lang.text("Delete")).clicked() {
                    return Some(Repair::Delete(brief.id.clone()));
                }
                ui.button(lang.text("Cancel")).clicked().then_some(Repair::CancelDelete)
            })
            .inner;
    }
    ui.button(lang.text("Delete"))
        .clicked()
        .then(|| if brief.has_history { Repair::AskDelete(brief.id.clone()) } else { Repair::Delete(brief.id.clone()) })
}

/// The words of a place with its surroundings: what came before and after in soft ink, the words marked.
fn excerpt(ui: &mut Ui, t: &crate::theme::Tokens, p: &Place) {
    use egui::text::{LayoutJob, TextFormat};
    let (Some(before), Some(words), Some(after)) = (p.text.get(..p.start), p.text.get(p.start..p.end), p.text.get(p.end..)) else {
        ui.label(RichText::new(&p.text).size(11.5));
        return;
    };
    let tail: String = before.chars().rev().take(36).collect::<Vec<_>>().into_iter().rev().collect();
    let head: String = after.chars().take(36).collect();
    let font = egui::FontId::proportional(11.5);
    let soft = TextFormat { font_id: font.clone(), color: t.text_soft, ..Default::default() };
    let mark = TextFormat { font_id: font, color: t.text, background: t.selection, ..Default::default() };
    let mut job = LayoutJob::default();
    job.append(&format!("{}{tail}", if tail.len() < before.len() { "…" } else { "" }), 0.0, soft.clone());
    job.append(words, 0.0, mark);
    job.append(&format!("{head}{}", if head.len() < after.len() { "…" } else { "" }), 0.0, soft);
    ui.label(job);
}

/// Where the words of a note may be now, one card per block; no place is chosen unless the author clicks it.
fn places_row(ui: &mut Ui, lang: Language, ctx: &RepairCtx, id: &str) -> Option<Repair> {
    let places = ctx.places.get(id).filter(|p| !p.is_empty())?;
    let t = crate::theme::Tokens::get(ui.visuals().dark_mode);
    let mut out = None;
    ui.add_space(2.0);
    ui.label(RichText::new(lang.text("Where the words are now")).size(11.0).strong());
    if places.len() > 1 {
        ui.label(RichText::new(lang.text("Several places hold these words: none is chosen for you.")).size(11.0).color(t.text_soft));
    }
    for p in places {
        egui::Frame::NONE.fill(t.panel).corner_radius(4.0).inner_margin(egui::Margin::same(5)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            excerpt(ui, &t, p);
            if ui.small_button(lang.text("Re-anchor here")).on_hover_text(lang.text("Moves the note onto these words")).clicked() {
                out = Some(Repair::MoveTo { id: id.to_string(), block: p.block.clone(), start: p.start, end: p.end });
            }
        });
        ui.add_space(2.0);
    }
    out
}

/// The repair buttons of one note: the places its words may be, re-anchor on the selection, keep as a general note, and delete.
pub fn repair_row(ui: &mut Ui, lang: Language, ctx: &RepairCtx, id: &str, with_delete: bool) -> Option<Repair> {
    let brief = ctx.briefs.get(id)?;
    if with_delete && ctx.confirming.as_deref() == Some(id) {
        return delete_button(ui, lang, ctx, brief);
    }
    let mut out = places_row(ui, lang, ctx, id);
    ui.horizontal_wrapped(|ui| {
        let target = ctx.target.as_ref();
        let ok = target.is_some_and(|t| t.is_ok());
        let button = ui.add_enabled(ok, egui::Button::new(lang.text("Re-anchor on the selection")));
        let why = target.and_then(|t| t.as_ref().err().copied()).unwrap_or("Select the words, or put the caret in a block.");
        if button
            .on_disabled_hover_text(lang.text(why))
            .on_hover_text(lang.text("Moves the note to the selected words, or to the block under the caret"))
            .clicked()
        {
            out = Some(Repair::Reanchor(id.to_string()));
        }
        if ui.button(lang.text("Keep as a general note")).on_hover_text(lang.text("The note stays in the project, attached to no passage")).clicked()
        {
            out = Some(Repair::Detach(id.to_string()));
        }
        if with_delete && let Some(r) = delete_button(ui, lang, ctx, brief) {
            out = Some(r);
        }
    });
    out
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;

    use egui::{Align2, Color32, FontId, Painter, Rect, RichText, Sense, Stroke, Ui, WidgetInfo, WidgetType, pos2, vec2};
    use scriptcraft_doc::Pos;
    use scriptcraft_engine::project_file::{AnchorState, AnnotationView};
    use scriptcraft_layout::Layout;
    use serde_json::{Value, json};
    use storycraft_annotation::{AnchorKind, Annotation, Category, MAX_QUOTE_BYTES, MAX_TEXT_BYTES, Status, T_ANNOTATION};

    use super::{Brief, Place, Repair, RepairCtx, delete_button, repair_row};
    use crate::ScriptApp;
    use crate::i18n::Language;
    use crate::icons::{self, Icon};
    use crate::theme::Tokens;

    /// The pastille's left edge in the page margin, its size and the gap between two on one line, in page points.
    const PASTILLE_X: f32 = 82.0;
    const PASTILLE: f32 = 12.0;
    const PASTILLE_GAP: f32 = 3.0;
    const DANGER: Color32 = Color32::from_rgb(0xd0, 0x3a, 0x3a);
    const CATEGORIES: [Category; 4] = [Category::Personal, Category::Editorial, Category::Staging, Category::Production];

    fn short(text: &str, n: usize) -> String {
        let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        crate::chrome::elide(&flat, n)
    }

    fn pill(ui: &mut Ui, text: &str, fill: Color32, ink: Color32) {
        egui::Frame::NONE
            .fill(fill)
            .corner_radius(9.0)
            .inner_margin(egui::Margin::symmetric(7, 1))
            .show(ui, |ui| ui.label(RichText::new(text).size(10.5).strong().color(ink)));
    }

    /// Which project notes the Navigator list shows.
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    pub enum Filter {
        #[default]
        All,
        Open,
        Resolved,
        Category(Category),
    }

    /// A note's marker in the page margin, as last drawn.
    #[derive(Clone, Debug)]
    pub struct Pastille {
        pub id: String,
        pub rect: Rect,
        pub number: usize,
        pub lost: bool,
        pub resolved: bool,
        pub category: Category,
    }

    /// The note being written or edited in the Inspector.
    #[derive(Clone, Debug)]
    struct Editor {
        /// `None` for a note not created yet.
        id: Option<String>,
        /// The anchor a new note will get.
        anchor: Value,
        /// The words a new passage note was started on, to refuse the save once the script moved under them.
        quote: Option<String>,
        label: String,
        /// The stored note this draft was taken from: when it changes (undo, a repair) the draft is read again.
        loaded: Option<Annotation>,
        text: String,
        category: Category,
        /// `None` follows the category's default until the author chooses.
        private: Option<bool>,
        grab: bool,
        /// The stored note changed (undo, a repair) while this draft had unsaved changes: the draft is kept.
        stale: bool,
        /// Another note or a new one was asked for while this draft had unsaved changes.
        blocked: bool,
    }

    impl Editor {
        fn load(view: &AnnotationView, label: String) -> Editor {
            let n = &view.note;
            Editor {
                id: Some(n.id.clone()),
                anchor: Value::Null,
                quote: None,
                label,
                loaded: Some(n.clone()),
                text: n.text.clone(),
                category: n.category.clone(),
                private: Some(n.private),
                grab: false,
                stale: false,
                blocked: false,
            }
        }

        /// Whether the author typed or chose something that is not stored yet.
        fn has_draft(&self) -> bool {
            match &self.loaded {
                None => !self.text.trim().is_empty(),
                Some(_) => self.changed(),
            }
        }

        fn matches(&self, n: &Annotation) -> bool {
            self.text.trim() == n.text && self.category == n.category && self.private() == n.private
        }

        fn private(&self) -> bool {
            self.private.unwrap_or(self.category == Category::Personal)
        }

        fn changed(&self) -> bool {
            match &self.loaded {
                None => true,
                Some(n) => self.text.trim() != n.text || self.category != n.category || self.private() != n.private,
            }
        }
    }

    /// What the notes of the project remember between frames.
    #[derive(Default)]
    pub struct State {
        seen: Option<(u64, Option<(PathBuf, i64, u64)>)>,
        views: Vec<AnnotationView>,
        /// Every stored note id, readable or not: a dangling link to one of them is still a note.
        stored: HashSet<String>,
        read_error: Option<String>,
        filter: Filter,
        editor: Option<Editor>,
        confirm_delete: Option<String>,
        pastilles: Vec<Pastille>,
        pub media: crate::annotation_media::State,
        /// Where the words of the notes that lost their place may be now, read when the script changes.
        places: HashMap<String, Vec<Place>>,
        places_seen: Option<(u64, Option<(PathBuf, i64, u64)>)>,
    }

    /// Most notes whose suggestions are looked up at once: each lookup reads every block of the script.
    const MAX_PLACE_NOTES: usize = 24;

    /// Look up, once per change of the script, where the words of the notes that lost their place are now.
    pub fn ensure_places(app: &mut ScriptApp) {
        refresh_cache(app);
        let key = (app.session.revision(), app.session.bible_key());
        if app.annotation_ui.places_seen.as_ref() == Some(&key) {
            return;
        }
        let lost: Vec<String> = app
            .annotation_ui
            .views
            .iter()
            .filter(|v| v.note.anchor.kind == AnchorKind::Selection && matches!(v.state, AnchorState::Orphaned | AnchorState::PassageLost))
            .map(|v| v.note.id.clone())
            .take(MAX_PLACE_NOTES)
            .collect();
        let mut places = HashMap::new();
        for id in lost {
            let found = app.session.anchor_suggestions(&id).unwrap_or_default();
            let at: Vec<Place> =
                found.into_iter().map(|f| Place { block: f.block_id, text: f.text, start: f.range.start, end: f.range.end }).collect();
            if !at.is_empty() {
                places.insert(id, at);
            }
        }
        app.annotation_ui.places = places;
        app.annotation_ui.places_seen = Some(key);
    }

    /// Read the notes again when the script or the project changed, and keep the editor in step with them.
    pub fn tick(app: &mut ScriptApp) {
        refresh_cache(app);
        sync_editor(app);
    }

    /// Reload the notes when the script or the project changed; the links review reads them right after an open.
    pub fn refresh_cache(app: &mut ScriptApp) {
        let key = (app.session.revision(), app.session.bible_key());
        if app.annotation_ui.seen.as_ref() != Some(&key) {
            let st = &mut app.annotation_ui;
            (st.views, st.read_error) = match app.session.annotations() {
                Some(Ok(v)) => (v, None),
                Some(Err(e)) => (Vec::new(), Some(e)),
                None => (Vec::new(), None),
            };
            st.stored = match app.session.side_rows(T_ANNOTATION) {
                Some(Ok(rows)) => rows.into_iter().map(|(id, _)| id).collect(),
                _ => HashSet::new(),
            };
            st.seen = Some(key);
        }
    }

    /// Whether `a` and `b` are the same note but for its attachments (which the editor writes at once, apart from the text).
    fn only_attachments_differ(a: &Annotation, b: &Annotation) -> bool {
        let bare = |n: &Annotation| Annotation { media: Vec::new(), edited_ms: 0, ..n.clone() };
        bare(a) == bare(b)
    }

    fn sync_editor(app: &mut ScriptApp) {
        let has_project = app.session.has_project();
        let st = &mut app.annotation_ui;
        let Some(ed) = st.editor.as_mut() else { return };
        match ed.id.clone() {
            None if !has_project => st.editor = None,
            None => {}
            Some(id) => match st.views.iter().find(|v| v.note.id == id) {
                None if ed.has_draft() => ed.stale = true,
                None => st.editor = None,
                Some(v) if ed.loaded.as_ref() != Some(&v.note) => {
                    if ed.has_draft() && !ed.matches(&v.note) {
                        if ed.loaded.as_ref().is_some_and(|old| only_attachments_differ(old, &v.note)) {
                            ed.loaded = Some(v.note.clone());
                        } else {
                            ed.stale = true;
                        }
                    } else {
                        let label = ed.label.clone();
                        *ed = Editor::load(v, label);
                    }
                }
                Some(_) => {}
            },
        }
    }

    /// Whether a link left without a block still names a note the author can act on.
    pub fn keeps_dangling(app: &ScriptApp, note_id: &str) -> bool {
        let st = &app.annotation_ui;
        st.views.iter().any(|v| v.note.id == note_id && v.state == AnchorState::Orphaned)
            || (st.stored.contains(note_id) && !st.views.iter().any(|v| v.note.id == note_id))
    }

    fn brief(v: &AnnotationView) -> Brief {
        Brief { id: v.note.id.clone(), text: v.note.text.clone(), quote: v.note.anchor.quote.clone(), has_history: !v.note.revisions.is_empty() }
    }

    /// The notes whose block is still there but whose quoted words are not.
    pub fn lost_passages(app: &ScriptApp) -> Vec<Brief> {
        app.annotation_ui.views.iter().filter(|v| v.state == AnchorState::PassageLost).map(brief).collect()
    }

    /// The notes a repair row can act on, with the current selection as the place to re-anchor on.
    pub fn repair_ctx(app: &ScriptApp) -> RepairCtx {
        let st = &app.annotation_ui;
        let briefs = st
            .views
            .iter()
            .filter(|v| matches!(v.state, AnchorState::Orphaned | AnchorState::PassageLost))
            .map(|v| (v.note.id.clone(), brief(v)))
            .collect();
        let titles = st.views.iter().map(|v| (v.note.id.clone(), short(&v.note.text, 60))).collect();
        RepairCtx {
            briefs,
            titles,
            target: Some(selection_target(app).map(|(anchor, _)| anchor)),
            confirming: st.confirm_delete.clone().filter(|id| st.editor.as_ref().and_then(|e| e.id.as_deref()) != Some(id.as_str())),
            places: st.places.clone(),
        }
    }

    /// Do what a repair card asked.
    pub fn apply(app: &mut ScriptApp, repair: Repair) {
        match repair {
            Repair::Reanchor(id) => {
                if let Ok((anchor, _)) = selection_target(app) {
                    app.run("annotation.reanchor", json!({"id": id, "anchor": anchor}));
                }
            }
            Repair::Detach(id) => app.run("annotation.detach", json!({"id": id})),
            Repair::MoveTo { id, block, start, end } => {
                app.run("annotation.reanchor", json!({"id": id, "anchor": {"kind": "selection", "block": block, "start": start, "end": end}}))
            }
            Repair::AskDelete(id) => app.annotation_ui.confirm_delete = Some(id),
            Repair::Delete(id) => {
                app.annotation_ui.confirm_delete = None;
                app.run("annotation.delete", json!({"id": id}));
            }
            Repair::CancelDelete => app.annotation_ui.confirm_delete = None,
            Repair::Open(id) => {
                goto(app, &id);
                open(app, &id);
            }
        }
    }

    /// Move the caret to the note's block, when it is in the script.
    fn goto(app: &mut ScriptApp, id: &str) {
        let at = app.annotation_ui.views.iter().find(|v| v.note.id == id).and_then(|v| v.para.map(|p| (p, v.range.as_ref().map_or(0, |r| r.start))));
        if let Some((para, off)) = at {
            app.run("caret.set", json!({"para": para, "off": off}));
            crate::split::show_page(app);
        }
    }

    /// Open note `id` in the Inspector's Notes tab.
    pub fn open(app: &mut ScriptApp, id: &str) {
        let lang = app.prefs.appearance.language;
        let Some(v) = app.annotation_ui.views.iter().find(|v| v.note.id == id).cloned() else { return };
        app.inspector = true;
        app.inspector_tab = crate::shell::INSPECTOR_NOTES;
        if keep_draft(app, Some(id)) {
            return;
        }
        let label = describe(app, lang, v.note.anchor.kind, v.para, v.note.anchor.quote.as_deref());
        app.annotation_ui.editor = Some(Editor::load(&v, label));
    }

    /// Whether the editor holds unsaved changes that opening `next` (a note id, or `None` for a new note) would discard.
    /// When it does, the editor stays and says why.
    fn keep_draft(app: &mut ScriptApp, next: Option<&str>) -> bool {
        match app.annotation_ui.editor.as_mut() {
            Some(ed) if ed.has_draft() && (next.is_none() || ed.id.as_deref() != next) => {
                ed.blocked = true;
                true
            }
            Some(ed) => ed.has_draft(),
            None => false,
        }
    }

    /// The passage notes' markers as last drawn in the margin, with the note each one stands for.
    pub fn pastilles(app: &ScriptApp) -> &[Pastille] {
        &app.annotation_ui.pastilles
    }

    fn category_color(t: &Tokens, c: &Category) -> Color32 {
        match c {
            Category::Personal => t.card_band[0],
            Category::Editorial => t.card_band[1],
            Category::Staging => t.card_band[2],
            Category::Production => t.card_band[3],
            Category::Other(_) => t.text_soft,
        }
    }

    fn category_name(lang: Language, c: &Category) -> String {
        match c {
            Category::Personal => lang.text("Personal").into(),
            Category::Editorial => lang.text("Editorial").into(),
            Category::Staging => lang.text("Staging").into(),
            Category::Production => lang.text("Production").into(),
            Category::Other(s) => s.clone(),
        }
    }

    // ---- where a note can be put ----

    /// The anchor of the current selection and the words that describe it: the selected words when they
    /// sit in one block, the block under the caret when nothing is selected.
    fn selection_target(app: &ScriptApp) -> Result<(Value, String), &'static str> {
        let s = &app.session;
        let (a, b) = s.sel.ordered();
        if a.para != b.para {
            return Err("The selection covers several blocks: select inside one block, or put the note on the scene.");
        }
        let lang = app.prefs.appearance.language;
        let para = s.script.para(a.para).ok_or("The caret is not in the script.")?;
        let id = para.id.ok_or("This paragraph has no identity yet: save the project first.")?.to_string();
        if a.off == b.off {
            return Ok((json!({"kind": "block", "block": id}), describe(app, lang, AnchorKind::Block, Some(a.para), None)));
        }
        let quote = para.text.get(a.off..b.off).ok_or("The selection is outside the paragraph.")?;
        if quote.len() > MAX_QUOTE_BYTES {
            return Err("The selected passage is too long: put the note on the block.");
        }
        Ok((
            json!({"kind": "selection", "block": id, "start": a.off, "end": b.off}),
            describe(app, lang, AnchorKind::Selection, Some(a.para), Some(quote)),
        ))
    }

    /// The words a passage anchor covers in the script as it is now.
    fn quoted(app: &ScriptApp, anchor: &Value) -> Option<String> {
        let (block, start, end) = (anchor["block"].as_str()?, anchor["start"].as_u64()? as usize, anchor["end"].as_u64()? as usize);
        let para = app.session.script.paras.iter().find(|p| p.id.is_some_and(|i| i.to_string() == block))?;
        para.text.get(start..end).map(str::to_string)
    }

    fn scene_target(app: &ScriptApp) -> Result<(Value, String), &'static str> {
        let s = &app.session;
        let para = s.sel.focus.para;
        let id = s.scene_id_of(para).ok_or("The caret is not in a scene.")?.to_string();
        let heading = s.script.scene_of(para).and_then(|i| s.script.scenes().into_iter().nth(i)).map(|sc| sc.para);
        Ok((json!({"kind": "scene", "scene": id}), describe(app, app.prefs.appearance.language, AnchorKind::Scene, heading, None)))
    }

    /// Where a note sits, in words: the scene, the block, the quoted passage.
    fn describe(app: &ScriptApp, lang: Language, kind: AnchorKind, para: Option<usize>, quote: Option<&str>) -> String {
        let text = para.and_then(|p| app.session.script.para(p)).map(|p| short(&p.text, 56)).unwrap_or_default();
        match (kind, para) {
            (AnchorKind::Document, _) => lang.text("A general note of the project").into(),
            (_, None) => lang.text("On a block that is no longer in the script").into(),
            (AnchorKind::Scene, _) => lang.format("On the scene “{text}”", &[("text", text)]),
            (AnchorKind::Block, _) => lang.format("On the block “{text}”", &[("text", text)]),
            (AnchorKind::Selection, _) => lang.format("On “{quote}”", &[("quote", short(quote.unwrap_or_default(), 56))]),
        }
    }

    // ---- the margin ----

    /// Work out where each note's pastille goes: in the left margin, on the line holding its anchor.
    pub fn place(app: &mut ScriptApp, layout: &Layout, pages: &[Rect], z: f32) {
        let mut out: Vec<Pastille> = Vec::new();
        let mut lines: Vec<(usize, f32)> = Vec::new();
        for v in &app.annotation_ui.views {
            let Some(para) = v.para else { continue };
            let off = v.range.as_ref().map_or(0, |r| r.start);
            let Some(c) = layout.caret(Pos::new(para, off)) else { continue };
            let Some(page) = pages.get(c.page) else { continue };
            let slot = lines.iter().filter(|l| **l == (c.page, c.y)).count();
            lines.push((c.page, c.y));
            let first = PASTILLE_X.min(c.x - PASTILLE - PASTILLE_GAP);
            let x = page.left() + (first - slot as f32 * (PASTILLE + PASTILLE_GAP)) * z;
            let y = page.top() + (c.y + (c.h - PASTILLE) / 2.0) * z;
            out.push(Pastille {
                id: v.note.id.clone(),
                rect: Rect::from_min_size(pos2(x, y), vec2(PASTILLE * z, PASTILLE * z)),
                number: out.len() + 1,
                lost: v.state == AnchorState::PassageLost,
                resolved: v.note.status == Status::Resolved,
                category: v.note.category.clone(),
            });
        }
        app.annotation_ui.pastilles = out;
    }

    /// Draw the pastilles `place` found: a numbered square in the note's colour, amber when its passage changed.
    pub fn paint(app: &ScriptApp, p: &Painter, clip: Rect) {
        let t = app.tokens();
        let open = app.annotation_ui.editor.as_ref().and_then(|e| e.id.as_deref());
        for m in app.annotation_ui.pastilles.iter().filter(|m| m.rect.intersects(clip)) {
            let color = if m.lost { t.warn } else { category_color(&t, &m.category) };
            let r = m.rect;
            let radius = r.height() * 0.28;
            if m.lost {
                p.rect_filled(r, radius, t.warn_soft);
                p.rect_stroke(r, radius, Stroke::new(1.2, color), egui::StrokeKind::Inside);
            } else if m.resolved {
                p.rect_stroke(r, radius, Stroke::new(1.2, color.gamma_multiply(0.7)), egui::StrokeKind::Inside);
            } else {
                p.rect_filled(r, radius, color);
            }
            if open == Some(m.id.as_str()) {
                p.rect_stroke(r.expand(2.0), radius + 2.0, Stroke::new(1.5, t.accent), egui::StrokeKind::Outside);
            }
            let ink = if m.resolved || m.lost { color } else { Color32::WHITE };
            p.text(r.center(), Align2::CENTER_CENTER, m.number.to_string(), FontId::proportional(r.height() * 0.62), ink);
        }
    }

    /// The pastille under the pointer.
    fn under_pointer<'a>(app: &'a ScriptApp, ui: &Ui) -> Option<&'a Pastille> {
        let at = ui.input(|i| i.pointer.hover_pos())?;
        app.annotation_ui.pastilles.iter().find(|m| m.rect.expand(2.0).contains(at))
    }

    /// The note whose pastille `resp`, the page's response, was clicked on.
    pub fn clicked(app: &ScriptApp, ui: &Ui, resp: &egui::Response) -> Option<String> {
        under_pointer(app, ui).filter(|_| resp.clicked()).map(|m| m.id.clone())
    }

    /// The hand cursor over a pastille; call it after the page set its own cursor.
    pub fn hand_over_pastille(app: &ScriptApp, ui: &Ui) {
        if under_pointer(app, ui).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    // ---- the Navigator list ----

    /// A script note or a project note, with where it sits in the script.
    enum Entry<'a> {
        Inline(&'a Value),
        Project(usize),
    }

    fn matches_filter(f: &Filter, v: &AnnotationView) -> bool {
        match f {
            Filter::All => true,
            Filter::Open => v.note.status != Status::Resolved,
            Filter::Resolved => v.note.status == Status::Resolved,
            Filter::Category(c) => v.note.category == *c,
        }
    }

    /// The Navigator's Notes list: the script notes and the project notes in script order, each named for what it is.
    pub fn list(app: &mut ScriptApp, ui: &mut Ui, inline: &[Value]) {
        let (lang, t) = (app.prefs.appearance.language, app.tokens());
        if !app.session.has_project() {
            return crate::annotations::inline_only(app, ui, inline);
        }
        if let Some(e) = app.annotation_ui.read_error.clone() {
            ui.label(RichText::new(lang.format("The project notes could not be read: {e}", &[("e", e)])).color(t.warn));
        }
        if app.annotation_ui.views.is_empty() {
            crate::annotations::inline_only(app, ui, inline);
            ui.add_space(6.0);
            ui.label(RichText::new(lang.text("Project notes are added from the Notes tab of the Inspector.")).size(11.5).color(t.text_soft));
            return;
        }
        filter_bar(app, ui);
        ui.add_space(4.0);
        let filter = app.annotation_ui.filter.clone();
        // Script notes have no status or category: they count as open, and a category filter leaves them out.
        let inline_shown = matches!(filter, Filter::All | Filter::Open);
        let mut entries: Vec<((u8, usize, usize), Entry)> = Vec::new();
        for n in inline.iter().filter(|_| inline_shown) {
            let key = (1, n["para"].as_u64().unwrap_or(0) as usize, n["start"].as_u64().unwrap_or(0) as usize);
            entries.push((key, Entry::Inline(n)));
        }
        for (i, v) in app.annotation_ui.views.iter().enumerate().filter(|(_, v)| matches_filter(&filter, v)) {
            let rank = match (v.note.anchor.kind, v.para) {
                (AnchorKind::Document, _) => 0,
                (_, Some(_)) => 1,
                _ => 2,
            };
            entries.push(((rank, v.para.unwrap_or(0), v.range.as_ref().map_or(0, |r| r.start)), Entry::Project(i)));
        }
        entries.sort_by_key(|(k, _)| *k);
        if entries.is_empty() {
            ui.label(RichText::new(lang.text("No note matches this filter.")).color(t.text_soft));
            return;
        }
        let layout = app.session.layout();
        let editing = app.annotation_ui.editor.as_ref().and_then(|e| e.id.clone());
        let (mut inline_action, mut open_id) = (None, None);
        for (_, entry) in &entries {
            match entry {
                Entry::Inline(n) => inline_action = crate::annotations::inline_card(ui, lang, &t, n).or(inline_action),
                Entry::Project(i) => {
                    let v = &app.annotation_ui.views[*i];
                    let meta = v.para.map(|p| (layout.page_number_of(p), app.session.script.scene_of(p).map(|s| s + 1)));
                    let on = editing.as_deref() == Some(v.note.id.as_str());
                    if project_card(ui, lang, &t, v, meta, on) {
                        open_id = Some(v.note.id.clone());
                    }
                }
            }
        }
        if let Some(a) = inline_action {
            crate::annotations::run_inline(app, a);
        }
        if let Some(id) = open_id {
            apply(app, Repair::Open(id));
        }
    }

    fn filter_bar(app: &mut ScriptApp, ui: &mut Ui) {
        let (lang, t) = (app.prefs.appearance.language, app.tokens());
        let mut choice = None;
        ui.horizontal_wrapped(|ui| {
            for (f, label) in [(Filter::All, "All notes"), (Filter::Open, "Open notes"), (Filter::Resolved, "Resolved notes")] {
                if chip(ui, &t, lang.text(label), t.accent, app.annotation_ui.filter == f).clicked() {
                    choice = Some(f);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for c in CATEGORIES {
                let f = Filter::Category(c.clone());
                if chip(ui, &t, &category_name(lang, &c), category_color(&t, &c), app.annotation_ui.filter == f).clicked() {
                    choice = Some(f);
                }
            }
        });
        if let Some(f) = choice {
            app.annotation_ui.filter = f;
        }
    }

    /// A round-cornered toggle in `color`, filled when on.
    fn chip(ui: &mut Ui, t: &Tokens, label: &str, color: Color32, on: bool) -> egui::Response {
        let fill = if on { color.gamma_multiply(if t.dark { 0.45 } else { 0.28 }) } else { Color32::TRANSPARENT };
        let stroke = Stroke::new(if on { 1.5 } else { 1.0 }, if on { color } else { t.chrome_line });
        let r = ui.add(egui::Button::new(RichText::new(label).size(11.5)).fill(fill).stroke(stroke).corner_radius(10.0));
        r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, label));
        r
    }

    fn state_pill(ui: &mut Ui, lang: Language, t: &Tokens, state: AnchorState) {
        match state {
            AnchorState::Resolved => {}
            AnchorState::Ambiguous => pill(ui, lang.text("To check"), t.warn_soft, t.warn),
            AnchorState::Orphaned => pill(ui, lang.text("Without a block"), DANGER.gamma_multiply(0.18), DANGER),
            AnchorState::PassageLost => pill(ui, lang.text("Changed passage"), t.warn_soft, t.warn),
        }
    }

    /// How many attachments a note carries, when it carries any.
    fn attachments_tag(ui: &mut Ui, lang: Language, t: &Tokens, n: &Annotation) {
        if !n.media.is_empty() {
            let text = lang.count(n.media.len(), "{n} attachment", "{n} attachments");
            ui.label(RichText::new(text).size(10.5).color(t.text_soft));
        }
    }

    fn lock(ui: &mut Ui, lang: Language, color: Color32) {
        let (r, resp) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        icons::paint(ui, Icon::Lock, r, color);
        resp.on_hover_text(lang.text("Private: left out of every export"));
    }

    /// One project note as a card of the Navigator list; `true` when it was clicked.
    fn project_card(ui: &mut Ui, lang: Language, t: &Tokens, v: &AnnotationView, at: Option<(usize, Option<usize>)>, editing: bool) -> bool {
        let n = &v.note;
        let color = category_color(t, &n.category);
        let stroke = if editing { Stroke::new(1.5, t.accent) } else { Stroke::new(1.0, t.chrome_line) };
        let resp = egui::Frame::NONE
            .fill(color.gamma_multiply(if t.dark { 0.14 } else { 0.08 }))
            .stroke(stroke)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, color);
                    ui.label(RichText::new(lang.text("project")).size(10.5).strong().color(t.accent));
                    if let Some((page, scene)) = at {
                        let mut meta = lang.format("p.{page}", &[("page", page.to_string())]);
                        if let Some(sc) = scene {
                            meta.push_str(&lang.format(" · scene {sc}", &[("sc", sc.to_string())]));
                        }
                        ui.label(RichText::new(meta).size(11.0).color(t.text_soft));
                    }
                    if n.private {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| lock(ui, lang, t.text_soft));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(category_name(lang, &n.category)).size(11.0).color(t.text_soft));
                    state_pill(ui, lang, t, v.state);
                    attachments_tag(ui, lang, t, n);
                    if n.status == Status::Resolved {
                        pill(ui, lang.text("Resolved"), t.card_band[1].gamma_multiply(0.22), t.card_band[1]);
                    }
                });
                if let Some(q) = n.anchor.quote.as_deref().filter(|_| n.anchor.kind == AnchorKind::Selection) {
                    ui.label(RichText::new(format!("“{}”", short(q, 48))).italics().size(11.5).color(t.text_soft));
                }
                let ink = if n.status == Status::Resolved { t.text_soft } else { t.text };
                ui.label(RichText::new(short(&n.text, 160)).size(12.5).color(ink));
            })
            .response
            .interact(Sense::click());
        ui.add_space(4.0);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    // ---- the Inspector ----

    /// The top of the Inspector's Notes tab: how to add a note and the editor; in a plain script, what a project would bring.
    pub fn inspector_head(app: &mut ScriptApp, ui: &mut Ui) {
        let (lang, t) = (app.prefs.appearance.language, app.tokens());
        if !app.session.has_project() {
            ui.label(RichText::new(lang.text("Project notes")).strong());
            crate::scene_sheet::needs_project(
                app,
                ui,
                "Project notes (private by default, with a category, a history and an open or resolved state) are kept in an enriched project.",
            );
            return;
        }
        ui.label(RichText::new(lang.text("Project notes")).strong());
        ui.add_space(4.0);
        if let Some(e) = app.annotation_ui.read_error.clone() {
            ui.label(RichText::new(lang.format("The project notes could not be read: {e}", &[("e", e)])).color(t.warn));
        }
        add_row(app, ui);
        ui.add_space(6.0);
        editor_card(app, ui);
    }

    fn add_row(app: &mut ScriptApp, ui: &mut Ui) {
        let (lang, t) = (app.prefs.appearance.language, app.tokens());
        let on_selection = selection_target(app);
        let on_scene = scene_target(app);
        ui.horizontal_wrapped(|ui| {
            let button = ui.add_enabled(on_selection.is_ok(), egui::Button::new(lang.text("Add Note")));
            let hover = if app.session.sel.is_caret() { "On the block under the caret" } else { "On the selected words" };
            if button.on_hover_text(lang.text(hover)).clicked()
                && let Ok((anchor, label)) = &on_selection
            {
                start(app, anchor.clone(), label.clone());
            }
            let button = ui.add_enabled(on_scene.is_ok(), egui::Button::new(lang.text("On the scene")));
            if button.on_hover_text(lang.text("A note about the whole scene")).clicked()
                && let Ok((anchor, label)) = &on_scene
            {
                start(app, anchor.clone(), label.clone());
            }
        });
        if let Err(why) = on_selection {
            ui.label(RichText::new(lang.text(why)).size(11.5).color(t.text_soft));
        }
    }

    /// Start a new note on `anchor`.
    fn start(app: &mut ScriptApp, anchor: Value, label: String) {
        if keep_draft(app, None) {
            return;
        }
        let quote = quoted(app, &anchor);
        app.annotation_ui.editor = Some(Editor {
            id: None,
            anchor,
            quote,
            label,
            loaded: None,
            text: String::new(),
            category: Category::Personal,
            private: None,
            grab: true,
            stale: false,
            blocked: false,
        });
    }

    /// The notes of the scene under the caret, then the general ones.
    pub fn inspector_lists(app: &mut ScriptApp, ui: &mut Ui) {
        let (lang, t) = (app.prefs.appearance.language, app.tokens());
        if !app.session.has_project() {
            return;
        }
        let scene = app.session.scene_id_of(app.session.sel.focus.para).map(|s| s.to_string());
        let caret = app.session.sel.focus.para;
        let editing = app.annotation_ui.editor.as_ref().and_then(|e| e.id.clone());
        let mut open_id = None;
        let groups = [("This scene", false), ("General notes", true)];
        for (title, general) in groups {
            let mine: Vec<&AnnotationView> = app
                .annotation_ui
                .views
                .iter()
                .filter(|v| if general { v.note.anchor.kind == AnchorKind::Document } else { scene.is_some() && v.scene_id == scene })
                .collect();
            if general && mine.is_empty() {
                continue;
            }
            crate::shell::section(ui, lang.text(title));
            if mine.is_empty() {
                ui.label(RichText::new(lang.text("No project note on this scene.")).color(t.text_soft));
            }
            for v in mine {
                let on = editing.as_deref() == Some(v.note.id.as_str());
                if compact_card(ui, lang, &t, v, on, v.para == Some(caret)) {
                    open_id = Some(v.note.id.clone());
                }
            }
        }
        if let Some(id) = open_id {
            apply(app, Repair::Open(id));
        }
    }

    fn compact_card(ui: &mut Ui, lang: Language, t: &Tokens, v: &AnnotationView, editing: bool, here: bool) -> bool {
        let n = &v.note;
        let color = category_color(t, &n.category);
        let stroke = if editing { Stroke::new(1.5, t.accent) } else { Stroke::new(1.0, if here { color } else { t.chrome_line }) };
        let resp = egui::Frame::NONE
            .fill(t.card)
            .stroke(stroke)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, color);
                    ui.label(RichText::new(category_name(lang, &n.category)).size(11.0).color(t.text_soft));
                    if n.private {
                        lock(ui, lang, t.text_soft);
                    }
                    state_pill(ui, lang, t, v.state);
                    attachments_tag(ui, lang, t, n);
                    if n.status == Status::Resolved {
                        pill(ui, lang.text("Resolved"), t.card_band[1].gamma_multiply(0.22), t.card_band[1]);
                    }
                });
                if let Some(q) = n.anchor.quote.as_deref().filter(|_| n.anchor.kind == AnchorKind::Selection) {
                    ui.label(RichText::new(format!("“{}”", short(q, 40))).italics().size(11.0).color(t.text_soft));
                }
                ui.label(RichText::new(short(&n.text, 110)).size(12.0).color(if n.status == Status::Resolved { t.text_soft } else { t.text }));
            })
            .response
            .interact(Sense::click());
        ui.add_space(3.0);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    // ---- the editor ----

    /// What the editor's buttons asked for.
    enum Act {
        Save,
        Close,
        Status(Status),
        Restore(usize),
        Repair(Repair),
        Reload,
    }

    fn editor_card(app: &mut ScriptApp, ui: &mut Ui) {
        let Some(mut ed) = app.annotation_ui.editor.take() else { return };
        ensure_places(app);
        let (lang, t) = (app.prefs.appearance.language, app.tokens());
        let view = ed.id.as_ref().and_then(|id| app.annotation_ui.views.iter().find(|v| &v.note.id == id)).cloned();
        let mut ctx = repair_ctx(app);
        ctx.confirming = app.annotation_ui.confirm_delete.clone();
        ed.blocked &= ed.has_draft();
        let mut act = None;
        let paths: HashMap<String, Option<PathBuf>> = view
            .iter()
            .flat_map(|v| v.note.media.iter())
            .filter_map(|m| m.sha256.clone())
            .map(|s| {
                let file = app.session.asset_file(&s);
                (s, file)
            })
            .collect();
        let root = app.session.project_root();
        let mut media = std::mem::take(&mut app.annotation_ui.media);
        let mut media_act = None;
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.accent.gamma_multiply(0.7)))
            .corner_radius(crate::theme::RADIUS)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let title = if ed.id.is_some() { "Project note" } else { "New project note" };
                    ui.label(RichText::new(lang.text(title)).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text(lang.text("Close")).clicked() {
                            act = Some(Act::Close);
                        }
                    });
                });
                ui.label(RichText::new(&ed.label).italics().size(11.5).color(t.text_soft));
                if ed.blocked {
                    ui.label(RichText::new(lang.text("Save or cancel the current note")).color(t.warn));
                }
                if ed.stale {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(lang.text("The note changed elsewhere")).color(t.warn));
                        if ui.button(lang.text("Reload")).clicked() {
                            act = Some(Act::Reload);
                        }
                    });
                }
                if let Some(v) = &view {
                    state_banner(ui, lang, &t, v, &ctx, &mut act);
                }
                ui.add_space(4.0);
                let edit = egui::TextEdit::multiline(&mut ed.text).desired_rows(4).desired_width(f32::INFINITY);
                let field = crate::bible_ui::hinted(ui, edit, lang.text("Note"));
                if std::mem::take(&mut ed.grab) {
                    field.request_focus();
                }
                let too_long = ed.text.trim().len() > MAX_TEXT_BYTES;
                if too_long {
                    let max = MAX_TEXT_BYTES.to_string();
                    ui.label(RichText::new(lang.format("The note is longer than {max} bytes.", &[("max", max)])).color(DANGER));
                }
                ui.add_space(4.0);
                ui.label(RichText::new(lang.text("Category")).size(11.0).color(t.text_soft));
                ui.horizontal_wrapped(|ui| {
                    for c in CATEGORIES {
                        if chip(ui, &t, &category_name(lang, &c), category_color(&t, &c), ed.category == c).clicked() {
                            ed.category = c;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    lock(ui, lang, t.text_soft);
                    let mut private = ed.private();
                    let hint = lang.text("A private note is left out of every export; the assistant only receives it labelled as private");
                    if ui.checkbox(&mut private, lang.text("Private")).on_hover_text(hint).changed() {
                        ed.private = Some(private);
                    }
                });
                ui.add_space(4.0);
                let ready = !ed.text.trim().is_empty() && !too_long && ed.changed();
                ui.horizontal_wrapped(|ui| {
                    let save = if ed.id.is_some() { "Save" } else { "Create" };
                    if ui.add_enabled(ready, egui::Button::new(lang.text(save))).clicked() {
                        act = Some(Act::Save);
                    }
                    if ui.button(lang.text("Cancel")).clicked() {
                        act = Some(Act::Close);
                    }
                    if let Some(v) = &view {
                        let (label, to) =
                            if v.note.status == Status::Resolved { ("Reopen", Status::Open) } else { ("Mark as resolved", Status::Resolved) };
                        if ui.button(lang.text(label)).clicked() {
                            act = Some(Act::Status(to));
                        }
                    }
                });
                if let Some(v) = &view
                    && let Some(r) = delete_button(ui, lang, &ctx, &brief(v))
                {
                    act = Some(Act::Repair(r));
                }
                match &view {
                    Some(v) => media_act = crate::annotation_media::section(ui, lang, &t, &mut media, &v.note, &paths, root.as_deref()),
                    None => {
                        ui.add_space(6.0);
                        ui.label(RichText::new(lang.text("Save the note first, then attach images or links to it.")).size(11.5).color(t.text_soft));
                    }
                }
                if let Some(v) = &view {
                    history(ui, lang, &t, &v.note, &mut act);
                }
            });
        app.annotation_ui.media = media;
        if let (Some(a), Some(id)) = (media_act, ed.id.clone()) {
            crate::annotation_media::apply(app, &id, a);
        }
        let author = app.prefs.editing.note_author.clone();
        let keep = match (act, ed.id.clone()) {
            (None, _) => true,
            (Some(Act::Close), _) => false,
            (Some(Act::Save), None) if ed.quote.is_some() && quoted(app, &ed.anchor) != ed.quote => {
                app.set_status(lang.text("The passage changed since the note was started: select it again."));
                true
            }
            (Some(Act::Save), None) => {
                let mut params = json!({"anchor": ed.anchor, "text": ed.text, "category": ed.category, "author": author});
                if let Some(p) = ed.private {
                    params["private"] = json!(p);
                }
                match app.execute("annotation.create", params) {
                    Ok(v) => {
                        let id = v["id"].as_str().unwrap_or_default().to_string();
                        tick(app);
                        open(app, &id);
                        return;
                    }
                    Err(_) => true,
                }
            }
            (Some(Act::Save), Some(id)) => {
                let params = json!({"id": id, "text": ed.text, "category": ed.category, "private": ed.private()});
                app.run("annotation.edit", params);
                true
            }
            (Some(Act::Status(s)), Some(id)) => {
                app.run("annotation.setStatus", json!({"id": id, "status": s}));
                true
            }
            (Some(Act::Restore(i)), Some(id)) => {
                app.run("annotation.restoreRevision", json!({"id": id, "index": i}));
                true
            }
            (Some(Act::Repair(r)), _) => {
                apply(app, r);
                true
            }
            (Some(Act::Reload), _) => {
                if let Some(v) = &view {
                    app.annotation_ui.editor = Some(Editor::load(v, ed.label.clone()));
                }
                false
            }
            (Some(_), None) => true,
        };
        if keep && app.annotation_ui.editor.is_none() {
            app.annotation_ui.editor = Some(ed);
        }
    }

    /// Say where the note stands and, when its block or passage is gone, how to put it back.
    fn state_banner(ui: &mut Ui, lang: Language, t: &Tokens, v: &AnnotationView, ctx: &RepairCtx, act: &mut Option<Act>) {
        let said = match v.state {
            AnchorState::Resolved => return,
            AnchorState::Ambiguous => "Several blocks could be this one: answer in the links to check.",
            AnchorState::Orphaned => "The block this note was on is no longer in the script.",
            AnchorState::PassageLost => "The words this note was on are no longer in the block.",
        };
        ui.horizontal_wrapped(|ui| {
            state_pill(ui, lang, t, v.state);
            ui.label(RichText::new(lang.text(said)).size(11.5));
        });
        if matches!(v.state, AnchorState::Orphaned | AnchorState::PassageLost)
            && let Some(r) = repair_row(ui, lang, ctx, &v.note.id, false)
        {
            *act = Some(Act::Repair(r));
        }
    }

    /// The earlier versions of the text, newest first, each with a button to put it back.
    fn history(ui: &mut Ui, lang: Language, t: &Tokens, note: &Annotation, act: &mut Option<Act>) {
        if note.revisions.is_empty() {
            return;
        }
        crate::shell::section(ui, lang.text("History"));
        for (i, r) in note.revisions.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let who = if r.author.is_empty() { String::new() } else { format!(" · {}", r.author) };
                ui.label(RichText::new(format!("{}{who}", stamp(lang, r.at_ms))).size(11.0).color(t.text_soft));
                if ui
                    .small_button(lang.text("Restore"))
                    .on_hover_text(lang.text("Put this text back: the text now becomes a version in the history"))
                    .clicked()
                {
                    *act = Some(Act::Restore(i));
                }
            });
            ui.label(RichText::new(short(&r.text, 90)).size(11.5));
            ui.add_space(2.0);
        }
    }

    /// `ms` since the epoch as a UTC date and time, in the language's order.
    pub(super) fn stamp(lang: Language, ms: i64) -> String {
        let days = ms.div_euclid(86_400_000);
        let secs = ms.rem_euclid(86_400_000) / 1000;
        let (h, m) = (secs / 3600, secs % 3600 / 60);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        if lang == Language::English {
            format!("{year}-{month:02}-{day:02} {h:02}:{m:02}")
        } else {
            format!("{day:02}/{month:02}/{year} {h:02}:{m:02}")
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_timestamp_is_a_utc_date_in_the_order_of_the_language() {
            assert_eq!(stamp(Language::English, 0), "1970-01-01 00:00");
            assert_eq!(stamp(Language::French, 1_709_251_199_000), "29/02/2024 23:59");
            assert_eq!(stamp(Language::English, -1000), "1969-12-31 23:59");
        }
    }
}

/// The browser build has no project package, so no project notes: the script notes alone.
#[cfg(target_arch = "wasm32")]
mod web {
    use egui::{Rect, Ui};
    use scriptcraft_layout::Layout;
    use serde_json::Value;

    use super::{Brief, Repair, RepairCtx};
    use crate::ScriptApp;

    #[derive(Default)]
    pub struct State;

    pub fn tick(_app: &mut ScriptApp) {}
    pub fn refresh_cache(_app: &mut ScriptApp) {}
    pub fn ensure_places(_app: &mut ScriptApp) {}
    pub fn keeps_dangling(_app: &ScriptApp, _note_id: &str) -> bool {
        false
    }
    pub fn lost_passages(_app: &ScriptApp) -> Vec<Brief> {
        Vec::new()
    }
    pub fn repair_ctx(_app: &ScriptApp) -> RepairCtx {
        RepairCtx::default()
    }
    pub fn apply(_app: &mut ScriptApp, _repair: Repair) {}
    pub fn place(_app: &mut ScriptApp, _layout: &Layout, _pages: &[Rect], _z: f32) {}
    pub fn paint(_app: &ScriptApp, _p: &egui::Painter, _clip: Rect) {}
    pub fn clicked(_app: &ScriptApp, _ui: &Ui, _resp: &egui::Response) -> Option<String> {
        None
    }
    pub fn hand_over_pastille(_app: &ScriptApp, _ui: &Ui) {}
    pub fn open(_app: &mut ScriptApp, _id: &str) {}
    pub fn list(app: &mut ScriptApp, ui: &mut Ui, inline: &[Value]) {
        crate::annotations::inline_only(app, ui, inline);
    }
    pub fn inspector_head(app: &mut ScriptApp, ui: &mut Ui) {
        crate::scene_sheet::needs_project(app, ui, "Project notes are kept in an enriched project, and the browser build has none.");
    }
    pub fn inspector_lists(_app: &mut ScriptApp, _ui: &mut Ui) {}
}
