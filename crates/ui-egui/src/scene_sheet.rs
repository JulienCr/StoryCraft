//! The scene sheet of the Inspector's Scene tab (SC-014, mock-up A-01): objective, conflict, stakes,
//! turning point, timeline, the characters present and the bible entries that come from the scene.
//!
//! Everything is kept by `scene.setSheet`, one undo step per field. A field being typed in is a draft,
//! written when it loses the keyboard and, through [`ScriptApp::flush_drafts`], before any other command
//! and when the window closes.

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use egui::{Button, RichText, TextEdit, Ui};
    use scriptcraft_engine::project_file::SceneSheet;
    use serde_json::json;
    use storycraft_bible::{Bible, EntityKind, EntityRef, Source};

    use crate::ScriptApp;
    use crate::bible_ui::{hinted, loaded, open_sheet, status_badge};
    use crate::i18n::Language;
    use crate::shell::Mode;
    use crate::theme::Tokens;

    /// The text fields of the sheet, in the order they are drawn.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Field {
        Objective,
        Conflict,
        Stakes,
        TurningPoint,
        Timeline,
    }

    impl Field {
        const ALL: [Field; 5] = [Field::Objective, Field::Conflict, Field::Stakes, Field::TurningPoint, Field::Timeline];

        /// The parameter of `scene.setSheet`.
        fn key(self) -> &'static str {
            match self {
                Field::Objective => "objective",
                Field::Conflict => "conflict",
                Field::Stakes => "stakes",
                Field::TurningPoint => "turning_point",
                Field::Timeline => "timeline",
            }
        }

        fn label(self) -> &'static str {
            match self {
                Field::Objective => "Objective",
                Field::Conflict => "Conflict",
                Field::Stakes => "Stakes",
                Field::TurningPoint => "Turning point",
                Field::Timeline => "Timeline",
            }
        }

        fn hint(self) -> &'static str {
            match self {
                Field::Objective => "What the main character of the scene wants",
                Field::Conflict => "What stands in the way",
                Field::Stakes => "What can be won or lost",
                Field::TurningPoint => "What has changed by the end of the scene",
                Field::Timeline => "Story day, for example 3",
            }
        }

        fn value(self, sheet: &SceneSheet) -> String {
            match self {
                Field::Objective => sheet.objective.clone(),
                Field::Conflict => sheet.conflict.clone(),
                Field::Stakes => sheet.stakes.clone(),
                Field::TurningPoint => sheet.turning_point.clone(),
                Field::Timeline => sheet.timeline.map(|d| d.to_string()).unwrap_or_default(),
            }
        }
    }

    /// A field being typed in: written when it loses the keyboard.
    struct Draft {
        scene: String,
        field: Field,
        text: String,
    }

    /// A draft `scene.setSheet` refused: kept, with the reason, until the author retries or discards it.
    /// It belongs to the project it was typed in: another project never offers it.
    struct Refused {
        draft: Draft,
        why: String,
        project: Option<PathBuf>,
    }

    /// What the sheet remembers between frames.
    #[derive(Default)]
    pub struct State {
        /// What `sheets` was read at: the project folder, its saved revision and the side-row epoch.
        seen: Option<(PathBuf, i64, u64)>,
        sheets: BTreeMap<String, SceneSheet>,
        draft: Option<Draft>,
        refused: Vec<Refused>,
    }

    /// Read the sheets again when the project's rows moved. Call it before drawing anything that reads them.
    pub fn sync(app: &mut ScriptApp) {
        let key = app.session.bible_key();
        if key == app.scene_sheet.seen {
            return;
        }
        app.scene_sheet.sheets = match app.session.scene_sheets() {
            Some(Ok(sheets)) => sheets,
            _ => BTreeMap::new(),
        };
        app.scene_sheet.seen = key;
    }

    /// After a command that may have swapped the project: the sheets are read again at the next frame.
    pub fn after_command(app: &mut ScriptApp, id: &str) {
        if id.starts_with("file.") || id.starts_with("project.") {
            app.scene_sheet.seen = None;
        }
    }

    /// The scene id of the scene that holds paragraph `para`.
    fn scene_of(app: &ScriptApp, para: usize) -> Option<String> {
        app.session.scene_id_of(para).map(|id| id.to_string())
    }

    /// The objective of the scene whose heading is paragraph `para`, for the cards.
    pub fn objective_of(app: &ScriptApp, para: usize) -> Option<String> {
        let sheet = app.scene_sheet.sheets.get(&scene_of(app, para)?)?;
        Some(sheet.objective.trim().to_string()).filter(|o| !o.is_empty())
    }

    /// The status of the scene whose heading is paragraph `para`, as stored, for the cards.
    pub fn status_of(app: &ScriptApp, para: usize) -> Option<String> {
        app.scene_sheet.sheets.get(&scene_of(app, para)?)?.status_text()
    }

    /// The names of the characters the author added by hand to the scene at paragraph `para`.
    pub fn extra_cast_names(app: &ScriptApp, para: usize) -> Vec<String> {
        let (Some(scene), Some(bible)) = (scene_of(app, para), loaded(app)) else { return Vec::new() };
        let Some(sheet) = app.scene_sheet.sheets.get(&scene) else { return Vec::new() };
        sheet.extra_characters.iter().filter_map(|id| bible.character(id).map(|c| c.name.clone())).collect()
    }

    /// Write the field being typed in as one `scene.setSheet`.
    pub fn flush(app: &mut ScriptApp) {
        if let Some(draft) = app.scene_sheet.draft.take() {
            write(app, draft);
        }
    }

    /// Run `scene.setSheet` for `draft`; when the engine refuses, the text is kept in `refused`, never dropped.
    fn write(app: &mut ScriptApp, draft: Draft) {
        let project = app.session.bible_key().map(|k| k.0);
        let value = if draft.field == Field::Timeline {
            match draft.text.trim() {
                "" => json!(null),
                day => match day.parse::<i64>() {
                    Ok(n) => json!(n),
                    Err(_) => {
                        let lang = app.prefs.appearance.language;
                        app.set_status(lang.text("The timeline is a whole number: the story day."));
                        return;
                    }
                },
            }
        } else {
            json!(draft.text)
        };
        let params = json!({"scene": draft.scene, draft.field.key(): value});
        match app.execute("scene.setSheet", params) {
            Ok(_) => {
                app.scene_sheet.refused.retain(|r| r.project != project || r.draft.scene != draft.scene || r.draft.field != draft.field);
                app.scene_sheet.seen = None;
            }
            Err(e) => app.scene_sheet.refused.push(Refused { draft, why: e.to_string(), project }),
        }
    }

    /// Whether the engine refused text the author typed and has not yet retried or discarded.
    pub fn has_refused(app: &ScriptApp) -> bool {
        !app.scene_sheet.refused.is_empty()
    }

    /// The drafts the engine refused, with what to do about each. Shown until each is written or discarded.
    fn refused_notice(app: &mut ScriptApp, ui: &mut Ui) {
        let (t, lang) = (app.tokens(), app.prefs.appearance.language);
        let (mut retry, mut discard) = (None, None);
        let here = app.session.bible_key().map(|k| k.0);
        for (i, r) in app.scene_sheet.refused.iter().enumerate().filter(|(_, r)| r.project == here) {
            egui::Frame::NONE.fill(t.warn_soft).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let says = lang.format(
                    "Not written to the scene sheet ({field}): {why}",
                    &[("field", lang.text(r.draft.field.label()).to_string()), ("why", r.why.clone())],
                );
                ui.label(RichText::new(says).size(12.5).color(t.warn));
                ui.label(RichText::new(&r.draft.text).size(12.5).color(t.text));
                ui.horizontal(|ui| {
                    if ui.button(lang.text("Try again")).clicked() {
                        retry = Some(i);
                    }
                    if ui.button(lang.text("Discard")).clicked() {
                        discard = Some(i);
                    }
                });
            });
        }
        if let Some(i) = discard {
            app.scene_sheet.refused.remove(i);
        } else if let Some(i) = retry {
            let r = app.scene_sheet.refused.remove(i);
            write(app, r.draft);
        }
    }

    /// The text of a field as the author sees it: the draft being typed, else the stored value.
    fn shown(app: &ScriptApp, scene: &str, field: Field, stored: &str) -> String {
        match &app.scene_sheet.draft {
            Some(d) if d.scene == scene && d.field == field => d.text.clone(),
            _ => stored.to_string(),
        }
    }

    fn type_in(app: &mut ScriptApp, scene: &str, field: Field, text: String) {
        if app.scene_sheet.draft.as_ref().is_some_and(|d| d.scene != scene || d.field != field) {
            flush(app);
        }
        app.scene_sheet.draft = Some(Draft { scene: scene.to_string(), field, text });
    }

    fn text_field(app: &mut ScriptApp, ui: &mut Ui, scene: &str, field: Field, stored: &str) {
        let lang = app.prefs.appearance.language;
        crate::shell::section(ui, lang.text(field.label()));
        let mut text = shown(app, scene, field, stored);
        let id = ("scene-sheet", scene.to_string(), field.key());
        let edit = if field == Field::Timeline {
            TextEdit::singleline(&mut text).desired_width(140.0)
        } else {
            TextEdit::multiline(&mut text).desired_width(f32::INFINITY).desired_rows(1)
        };
        let response = hinted(ui, edit.id_salt(id), lang.text(field.hint()));
        if response.changed() {
            type_in(app, scene, field, text);
        }
        if response.lost_focus() {
            flush(app);
        }
    }

    /// Objective, conflict, stakes, turning point, timeline and the characters present, for the scene
    /// at scene `index` whose heading is paragraph `para`. Needs a project.
    pub fn fields(app: &mut ScriptApp, ui: &mut Ui, index: usize, para: usize) {
        sync(app);
        refused_notice(app, ui);
        let Some(scene) = scene_of(app, para) else { return };
        let sheet = app.scene_sheet.sheets.get(&scene).cloned().unwrap_or_default();
        status_field(app, ui, &scene, &sheet);
        for field in Field::ALL {
            text_field(app, ui, &scene, field, &field.value(&sheet));
        }
        characters(app, ui, index, &scene, &sheet);
    }

    /// The status of the scene: one of the four writing states or none, one undo step per change.
    fn status_field(app: &mut ScriptApp, ui: &mut Ui, scene: &str, sheet: &SceneSheet) {
        let lang = app.prefs.appearance.language;
        crate::shell::section(ui, lang.text("Status"));
        let status = sheet.status_text();
        let stored = status.as_deref();
        let shown = stored.map_or_else(|| lang.text("No status").to_string(), |id| crate::cards::status_label(lang, id));
        let mut chosen: Option<Option<&str>> = None;
        egui::ComboBox::from_id_salt(("scene-status", scene)).selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(stored.is_none(), lang.text("No status")).clicked() {
                chosen = Some(None);
            }
            for (id, label) in crate::cards::STATUSES {
                if ui.selectable_label(stored == Some(id), lang.text(label)).clicked() {
                    chosen = Some(Some(id));
                }
            }
        });
        if let Some(next) = chosen.filter(|next| *next != stored) {
            app.run("scene.setSheet", json!({"scene": scene, "status": next}));
        }
    }

    /// One character of the scene's cast.
    struct Chip {
        name: String,
        /// The bible sheet, when the name has one.
        id: Option<String>,
        by_hand: bool,
    }

    /// The cast of the scene: who has a cue in it, then who the author added.
    fn cast(app: &ScriptApp, bible: &Bible, index: usize, sheet: &SceneSheet) -> Vec<Chip> {
        let mut chips = Vec::new();
        if let Some(found) = bible.scene_cast(&app.session.script, index) {
            for member in found.characters {
                let name = bible.character(&member.character_id).map_or_else(|| member.character_id.clone(), |c| c.name.clone());
                chips.push(Chip { name, id: Some(member.character_id), by_hand: false });
            }
            chips.extend(found.unresolved_cues.into_iter().map(|name| Chip { name, id: None, by_hand: false }));
        }
        for id in &sheet.extra_characters {
            let named = bible.characters().find(|c| c.id == *id);
            if let Some(c) = named.filter(|c| !chips.iter().any(|chip| chip.id.as_deref() == Some(c.id.as_str()))) {
                chips.push(Chip { name: c.name.clone(), id: Some(c.id.clone()), by_hand: true });
            }
        }
        chips
    }

    fn characters(app: &mut ScriptApp, ui: &mut Ui, index: usize, scene: &str, sheet: &SceneSheet) {
        let (t, lang) = (app.tokens(), app.prefs.appearance.language);
        crate::shell::section(ui, lang.text("Characters present"));
        let Some(bible) = loaded(app) else {
            let why = app.bible_ui.load_error.clone().unwrap_or_else(|| lang.text("Reading the bible…").to_string());
            ui.label(RichText::new(why).color(t.text_soft));
            return;
        };
        let chips = cast(app, &bible, index, sheet);
        let mut open: Option<String> = None;
        let mut removed: Option<String> = None;
        let mut added: Option<String> = None;
        crate::cards::chip_row(ui, |ui| {
            for chip in &chips {
                match &chip.id {
                    Some(id) => {
                        let hint = if chip.by_hand { "Added by hand" } else { "From the cues of this scene" };
                        let label = lang.format("Open the sheet of {name}", &[("name", chip.name.clone())]);
                        let response = ui.add(crate::cards::chip(&t, &chip.name));
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
                        if response.on_hover_text(format!("{} · {}", lang.text(hint), lang.text("Open in the Bible"))).clicked() {
                            open = Some(id.clone());
                        }
                        if chip.by_hand {
                            let label = lang.format("Remove {name}", &[("name", chip.name.clone())]);
                            let cross = ui.add(Button::new("×").small().frame(false));
                            cross.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
                            if cross.on_hover_text(&label).clicked() {
                                removed = Some(id.clone());
                            }
                        }
                    }
                    None => {
                        ui.label(RichText::new(&chip.name).size(12.0).color(t.text_soft))
                            .on_hover_text(lang.text("This name has no sheet in the bible."));
                    }
                }
            }
            let mut free: Vec<(String, String)> = bible
                .characters()
                .filter(|c| !chips.iter().any(|chip| chip.id.as_deref() == Some(c.id.as_str())))
                .map(|c| (c.name.clone(), c.id.clone()))
                .collect();
            free.sort();
            ui.add_enabled_ui(!free.is_empty(), |ui| {
                ui.menu_button(lang.text("+ Add"), |ui| {
                    for (name, id) in &free {
                        if ui.button(name).clicked() {
                            added = Some(id.clone());
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(lang.text("Add a character of the bible to this scene"));
            });
        });
        if let Some(id) = open {
            open_sheet(app, EntityRef::character(id));
        }
        let mut by_hand = sheet.extra_characters.clone();
        by_hand.retain(|id| removed.as_ref() != Some(id));
        by_hand.extend(added);
        if by_hand != sheet.extra_characters {
            app.run("scene.setSheet", json!({"scene": scene, "extra_characters": by_hand}));
        }
    }

    fn entity_name(bible: &Bible, r: &EntityRef) -> String {
        match r.kind {
            EntityKind::Character => bible.character(&r.id).map(|c| c.name.clone()),
            EntityKind::Location => bible.location(&r.id).map(|l| l.name.clone()),
        }
        .unwrap_or_else(|| r.id.clone())
    }

    /// The facts and the relations whose source is the scene, each with its provenance badge.
    pub fn bible_links(app: &mut ScriptApp, ui: &mut Ui, para: usize) {
        let (t, lang) = (app.tokens(), app.prefs.appearance.language);
        let Some(scene) = scene_of(app, para) else { return };
        let Some(bible) = loaded(app) else { return };
        crate::shell::section(ui, lang.text("Bible links"));
        let from_here = |s: &Source| s.scene.as_ref().is_some_and(|r| r.0 == scene);
        let mut facts: Vec<_> = bible.effective_facts(None).into_iter().filter(|f| from_here(&f.source)).collect();
        facts.sort_by(|a, b| a.id.cmp(&b.id));
        let mut relations: Vec<_> = bible.relations().filter(|r| from_here(&r.source)).collect();
        relations.sort_by(|a, b| a.id.cmp(&b.id));
        if facts.is_empty() && relations.is_empty() {
            ui.label(RichText::new(lang.text("Nothing in the bible comes from this scene yet.")).size(12.0).color(t.text_soft));
            return;
        }
        let mut open: Option<EntityRef> = None;
        for f in facts {
            let says = lang.format(
                "{subject} · {predicate}: {value}",
                &[("subject", entity_name(&bible, &f.subject)), ("predicate", f.predicate.clone()), ("value", f.value.clone())],
            );
            link_row(ui, &t, lang, &f.standing, &says, &f.subject, &mut open);
        }
        for r in relations {
            let says = lang.format(
                "{from} — {nature} — {to}",
                &[("from", entity_name(&bible, &r.from)), ("nature", r.nature.clone()), ("to", entity_name(&bible, &r.to))],
            );
            link_row(ui, &t, lang, &r.standing, &says, &r.from, &mut open);
        }
        if let Some(entity) = open {
            open_sheet(app, entity);
        }
    }

    fn link_row(
        ui: &mut Ui,
        t: &Tokens,
        lang: Language,
        standing: &storycraft_bible::Standing,
        says: &str,
        entity: &EntityRef,
        open: &mut Option<EntityRef>,
    ) {
        ui.horizontal_wrapped(|ui| {
            status_badge(ui, t, lang, standing);
            if ui.link(says).on_hover_text(lang.text("Open in the Bible")).clicked() {
                *open = Some(entity.clone());
            }
        });
    }

    /// What a script without a project says about what needs one (`message`, an English catalogue key), with the way to get one.
    pub fn needs_project(app: &mut ScriptApp, ui: &mut Ui, message: &str) {
        let (t, lang) = (app.tokens(), app.prefs.appearance.language);
        ui.add_space(10.0);
        ui.label(RichText::new(lang.text(message)).size(12.0).color(t.text_soft));
        // The Bible screen already carries this button in its centre.
        if crate::shell::mode(app) != Mode::Bible {
            ui.add_space(6.0);
            if ui.button(lang.text("Create Enriched Project…")).clicked() {
                app.run("ui.createProject", json!({}));
            }
        }
    }
}

/// The browser build has no project package, so no sheet: the same entry points, doing nothing.
#[cfg(target_arch = "wasm32")]
mod web {
    use egui::Ui;

    use crate::ScriptApp;

    #[derive(Default)]
    pub struct State;

    pub fn sync(_app: &mut ScriptApp) {}
    pub fn after_command(_app: &mut ScriptApp, _id: &str) {}
    pub fn flush(_app: &mut ScriptApp) {}
    pub fn has_refused(_app: &ScriptApp) -> bool {
        false
    }
    pub fn objective_of(_app: &ScriptApp, _para: usize) -> Option<String> {
        None
    }
    pub fn status_of(_app: &ScriptApp, _para: usize) -> Option<String> {
        None
    }
    pub fn extra_cast_names(_app: &ScriptApp, _para: usize) -> Vec<String> {
        Vec::new()
    }
    pub fn fields(_app: &mut ScriptApp, _ui: &mut Ui, _index: usize, _para: usize) {}
    pub fn bible_links(_app: &mut ScriptApp, _ui: &mut Ui, _para: usize) {}
    pub fn needs_project(_app: &mut ScriptApp, _ui: &mut Ui, _message: &str) {}
}
