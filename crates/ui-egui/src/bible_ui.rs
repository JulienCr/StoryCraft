//! The story bible screens (SC-013b): the sheet in the centre of the Bible mode, the Characters tab of
//! the Navigator, the Character tab of the Inspector and the rename dialog.
//!
//! The widgets read a [`storycraft_bible::Bible`] copy and never write it: every action asks the bible
//! for patches and sends them through `bible.apply`, one undo step each (ADR-004). The copy is read
//! again whenever the project's side rows move (action, undo, redo, save).
//!
//! The confirmation type that makes a fact canon is named in exactly one place, [`promote_to_canon`],
//! reached from the click on « Confirmer au canon ». A test checks the sources for any other.

#[cfg(not(target_arch = "wasm32"))]
mod inspector;
#[cfg(not(target_arch = "wasm32"))]
mod navigator;
#[cfg(not(target_arch = "wasm32"))]
mod rename;
#[cfg(not(target_arch = "wasm32"))]
mod sheet;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use egui::{Color32, RichText, Shape, Stroke, Ui};
    use serde_json::json;
    use storycraft_bible::{Bible, BibleError, CanonStatus, Character, EntityKind, EntityRef, EntryKind, HumanConfirmation, Location, Standing};
    use storycraft_project::SidePatch;

    use crate::ScriptApp;
    use crate::i18n::Language;
    use crate::shell::Mode;
    use crate::theme::Tokens;

    /// What the bible screens remember between frames.
    #[derive(Default)]
    pub struct State {
        /// Shared, so a frame can keep drawing one copy while an action reads the next.
        pub(crate) bible: Option<Arc<Bible>>,
        pub(crate) load_error: Option<String>,
        /// Deleted locations: the bible lists live ones only, and a deleted one must stay restorable.
        pub(crate) deleted_locations: Vec<Location>,
        /// Episode sheets, which the bible does not list: shown on the shared sheet they override.
        pub(crate) episodes: Vec<Character>,
        seen: Option<(PathBuf, i64, u64)>,
        /// The sheet on screen.
        pub(crate) selected: Option<EntityRef>,
        /// Why the last action was refused, until the next one.
        pub(crate) notice: Option<String>,
        pub(crate) forms: super::sheet::Forms,
        pub(crate) rename: Option<super::rename::Dialog>,
        pub(crate) navigator: super::navigator::Filter,
        pub(crate) inspector: super::inspector::Cache,
    }

    /// Whether a screen that reads the bible is on: the Bible mode, or a side tab that lists it.
    fn wanted(app: &ScriptApp) -> bool {
        crate::shell::mode(app) == Mode::Bible
            || crate::theatre_ui::wants_bible(app)
            || (app.navigator && app.nav_tab == crate::chrome::NAV_CHARACTERS)
            || (app.inspector && matches!(app.inspector_tab, crate::shell::INSPECTOR_SCENE | crate::shell::INSPECTOR_CHARACTER))
    }

    /// Per frame: read the bible again when the project's rows moved and a screen needs it.
    pub fn tick(app: &mut ScriptApp) {
        let key = app.session.bible_key();
        if key.is_none() {
            if app.bible_ui.seen.is_some() || app.bible_ui.bible.is_some() {
                app.bible_ui = State::default();
            }
            return;
        }
        if key != app.bible_ui.seen && wanted(app) {
            reload(app, key);
        }
    }

    /// After a command that may have swapped the project: the copy is read again at the next frame.
    pub fn after_command(app: &mut ScriptApp, id: &str) {
        if id.starts_with("file.") || id.starts_with("project.") {
            app.bible_ui.seen = None;
            app.bible_ui.rename = None;
            app.bible_ui.forms = Default::default();
        }
    }

    fn reload(app: &mut ScriptApp, key: Option<(PathBuf, i64, u64)>) {
        let rows = |table| match app.session.side_rows(table) {
            Some(Ok(rows)) => rows.into_iter().map(|(_, v)| v).collect(),
            _ => Vec::new(),
        };
        let locations: Vec<serde_json::Value> = rows(storycraft_bible::T_LOCATION);
        let characters: Vec<serde_json::Value> = rows(storycraft_bible::T_CHARACTER);
        let bible = app.session.bible();
        let ui = &mut app.bible_ui;
        ui.seen = key;
        match bible {
            Some(Ok(b)) => {
                ui.load_error = None;
                ui.bible = Some(Arc::new(b));
            }
            Some(Err(e)) => {
                ui.load_error = Some(e);
                ui.bible = None;
            }
            None => ui.bible = None,
        }
        ui.deleted_locations =
            locations.into_iter().filter_map(|v| serde_json::from_value::<Location>(v).ok()).filter(|l| l.retired_at_revision.is_some()).collect();
        ui.episodes = characters
            .into_iter()
            .filter_map(|v| serde_json::from_value::<Character>(v).ok())
            .filter(|c| c.scope.is_some() && c.retired_at_revision.is_none())
            .collect();
        let live = |b: &Bible, r: &EntityRef| match r.kind {
            EntityKind::Character => b.character(&r.id).is_some_and(|c| c.retired_at_revision.is_none()),
            EntityKind::Location => b.location(&r.id).is_some_and(|l| l.retired_at_revision.is_none()),
        };
        if let (Some(b), Some(sel)) = (&ui.bible, &ui.selected)
            && !live(b, sel)
        {
            ui.selected = None;
        }
    }

    /// Read the bible again now, for the rest of the frame that just ran an action.
    pub(crate) fn refresh_now(app: &mut ScriptApp) {
        let key = app.session.bible_key();
        reload(app, key);
    }

    /// The bible of the open project, once read.
    pub fn loaded(app: &ScriptApp) -> Option<Arc<Bible>> {
        app.bible_ui.bible.clone()
    }

    /// The sheet on screen in the Bible mode.
    pub fn selected_sheet(app: &ScriptApp) -> Option<&EntityRef> {
        app.bible_ui.selected.as_ref()
    }

    /// Show `sheet` in the Bible mode.
    pub fn open_sheet(app: &mut ScriptApp, sheet: EntityRef) {
        select(app, Some(sheet));
        crate::shell::set_mode(app, Mode::Bible);
    }

    /// Choose the sheet on screen; what was being typed in the old one is saved first.
    pub(crate) fn select(app: &mut ScriptApp, sheet: Option<EntityRef>) {
        flush_drafts(app);
        app.bible_ui.notice = None;
        app.bible_ui.forms.reset_for_selection();
        app.bible_ui.selected = sheet;
    }

    /// Write what is being typed in a sheet field as its own undo step.
    pub fn flush_drafts(app: &mut ScriptApp) {
        super::sheet::flush(app);
    }

    /// The centre of the Bible mode.
    pub fn view(app: &mut ScriptApp, ui: &mut Ui) {
        super::sheet::view(app, ui);
        super::rename::show(app, ui.ctx());
    }

    /// The Inspector's Character tab.
    pub fn inspector_tab(app: &mut ScriptApp, ui: &mut Ui) {
        super::inspector::tab(app, ui);
    }

    /// The Navigator's Characters tab. `false`, drawing nothing, when there is no bible to list.
    pub fn navigator_tab(app: &mut ScriptApp, ui: &mut Ui) -> bool {
        super::navigator::tab(app, ui)
    }

    /// The status bar text of the Bible mode.
    pub fn status_text(app: &ScriptApp) -> Option<String> {
        let b = loaded(app)?;
        let lang = app.prefs.appearance.language;
        Some(lang.format(
            "Bible · {characters} characters · {places} places",
            &[("characters", b.characters().count().to_string()), ("places", b.locations().count().to_string())],
        ))
    }

    /// A text field that shows `hint` while empty and carries it as its accessible label.
    pub(crate) fn hinted(ui: &mut Ui, edit: egui::TextEdit<'_>, hint: &str) -> egui::Response {
        let r = ui.add(edit.hint_text(hint));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, hint));
        r
    }

    /// An id for a new entry: opaque, path safe, unique in the process and in time.
    pub(crate) fn mint_id(prefix: &str) -> String {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros());
        format!("{prefix}-{now:x}-{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
    }

    /// Plan one action on the live bible and run it as one undo step. A field being typed in is written
    /// first, so the plan sees it. `false` when the bible or the engine refused: the sheet says why.
    pub(crate) fn act(app: &mut ScriptApp, plan: impl FnOnce(&Bible) -> Result<Vec<SidePatch>, BibleError>, select: Option<EntityRef>) -> bool {
        flush_drafts(app);
        let Some(bible) = loaded(app) else { return false };
        let lang = app.prefs.appearance.language;
        let patches = match plan(&bible) {
            Ok(p) => p,
            Err(e) => {
                app.bible_ui.notice = Some(refusal(lang, &e));
                return false;
            }
        };
        if patches.is_empty() {
            return true;
        }
        match app.execute("bible.apply", json!({"patches": patches})) {
            Ok(_) => {
                app.bible_ui.notice = None;
                if select.is_some() {
                    app.bible_ui.selected = select;
                }
                refresh_now(app);
                true
            }
            Err(e) => {
                app.bible_ui.notice = Some(e.to_string());
                false
            }
        }
    }

    /// A refusal of the bible in the author's language.
    pub(crate) fn refusal(lang: Language, e: &BibleError) -> String {
        let name = |s: &str| s.to_string();
        match e {
            BibleError::AliasTaken { alias, .. } => {
                lang.format("The name “{alias}” already belongs to another character.", &[("alias", name(alias))])
            }
            BibleError::NameMissing { alias } => lang.format("The name “{alias}” no longer belongs to anyone.", &[("alias", name(alias))]),
            BibleError::Retired { .. } => lang.text("This entry is deleted: restore it first.").to_string(),
            BibleError::NeedsHumanConfirmation(_) => lang.text("Only your confirmation can make this canon.").to_string(),
            BibleError::Conflict { .. } => lang.text("This entry was changed elsewhere. Try again.").to_string(),
            BibleError::Invalid(why) => lang.format("Refused: {why}", &[("why", name(why))]),
            other => lang.format("Refused: {why}", &[("why", other.to_string())]),
        }
    }

    /// The only place the confirmation is built: the click on « Confirmer au canon ».
    pub(crate) fn promote_to_canon(app: &mut ScriptApp, kind: EntryKind, id: &str) {
        let author = author_name(app);
        act(app, |bible| HumanConfirmation::by(author).and_then(|by| bible.promote(kind, id, &by)), None);
    }

    /// Stored as the confirmer when the title page names no author; shown as « the author ».
    const AUTHOR_FALLBACK: &str = "author";

    /// Who confirms what the person at the keyboard types or clicks: the title page's author.
    pub(crate) fn author_name(app: &ScriptApp) -> String {
        let named = app.session.script.title.get("author").map(str::trim).filter(|a| !a.is_empty());
        named.unwrap_or(AUTHOR_FALLBACK).to_string()
    }

    /// What an author-typed entry starts as: canon by the author's own act, with their name on it.
    pub(crate) fn typed_standing(app: &ScriptApp, hypothesis: bool) -> Standing {
        if hypothesis {
            return Standing { status: CanonStatus::Hypothesis, provenance: storycraft_bible::Provenance::Manual, confirmed_by: None };
        }
        Standing { confirmed_by: Some(author_name(app)), ..Standing::manual() }
    }

    /// A confirmer's name as the author reads it: the stored fallback is localised.
    pub(crate) fn confirmer_label(lang: Language, who: &str) -> String {
        let shown = if who == AUTHOR_FALLBACK { lang.text("the author").to_string() } else { who.to_string() };
        lang.format("Confirmed by {who}", &[("who", shown)])
    }

    /// The label and look of a status: Canon is solid, anything else waits for the author and is dashed.
    pub(crate) fn status_badge(ui: &mut Ui, t: &Tokens, lang: Language, standing: &Standing) -> egui::Response {
        let (label, solid) = match standing.status {
            CanonStatus::Canonical => ("Canon", true),
            CanonStatus::Hypothesis => ("Hypothesis", false),
            CanonStatus::ToVerify => ("To verify", false),
            CanonStatus::AiProposal => ("AI proposal", false),
            CanonStatus::Obsolete => ("Obsolete", false),
        };
        let (fill, ink) = if solid { (t.card_band[1], Color32::WHITE) } else { (t.warn_soft, t.warn) };
        let frame = egui::Frame::NONE.fill(fill).corner_radius(9.0).inner_margin(egui::Margin::symmetric(8, 1));
        let out = frame.show(ui, |ui| ui.label(RichText::new(lang.text(label)).size(11.5).strong().color(ink)));
        if !solid {
            let r = out.response.rect;
            let edge = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            for side in edge.windows(2) {
                ui.painter().extend(Shape::dashed_line(side, Stroke::new(1.0, t.warn), 3.0, 2.5));
            }
        }
        match &standing.confirmed_by {
            Some(who) => out.response.on_hover_text(confirmer_label(lang, who)),
            None => out.response,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_stored_fallback_is_shown_localised_and_a_real_name_as_it_is() {
            assert_eq!(confirmer_label(Language::French, AUTHOR_FALLBACK), "Confirmé par l’auteur");
            assert_eq!(confirmer_label(Language::English, AUTHOR_FALLBACK), "Confirmed by the author");
            assert_eq!(confirmer_label(Language::French, "Ada Lovelace"), "Confirmé par Ada Lovelace");
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::*;

/// The browser build has no project package, so no bible: the same entry points, doing nothing.
#[cfg(target_arch = "wasm32")]
mod web {
    use egui::Ui;

    use crate::ScriptApp;

    #[derive(Default)]
    pub struct State;

    pub fn tick(_app: &mut ScriptApp) {}
    pub fn after_command(_app: &mut ScriptApp, _id: &str) {}
    pub fn flush_drafts(_app: &mut ScriptApp) {}
    pub fn view(app: &mut ScriptApp, ui: &mut Ui) {
        let lang = app.prefs.appearance.language;
        ui.label(lang.text("The bible needs a project, and the browser build has none."));
    }
    pub fn inspector_tab(app: &mut ScriptApp, ui: &mut Ui) {
        view(app, ui);
    }
    pub fn navigator_tab(_app: &mut ScriptApp, _ui: &mut Ui) -> bool {
        false
    }
    pub fn status_text(_app: &ScriptApp) -> Option<String> {
        None
    }
}
