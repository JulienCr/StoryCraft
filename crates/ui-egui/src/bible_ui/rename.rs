//! The rename dialog (DATA-007): what a new name would change in the script, the mentions that may
//! not be the character left unticked, and one undo step for the text and the bible together.

use std::collections::BTreeMap;

use egui::{RichText, TextEdit};
use serde_json::json;
use storycraft_bible::{OccurrenceKind, RenamePlan, RenameRequest, Suspicion};

use super::{hinted, loaded, refresh_now, refusal};
use crate::ScriptApp;
use crate::i18n::Language;

/// The dialog's inputs and the plan they last produced.
pub(crate) struct Dialog {
    id: String,
    old: String,
    new_name: String,
    keep_old: bool,
    /// The author's answer per suspect, keyed by (paragraph, start).
    toggles: BTreeMap<(usize, usize), bool>,
    error: Option<String>,
    focus: bool,
    plan: Option<(PlanKey, Result<RenamePlan, String>)>,
}

type PlanKey = (String, bool, BTreeMap<(usize, usize), bool>, u64, Option<u64>);

impl Dialog {
    pub(crate) fn new(id: &str, old: &str) -> Dialog {
        Dialog {
            id: id.to_string(),
            old: old.to_string(),
            new_name: old.to_string(),
            keep_old: false,
            toggles: BTreeMap::new(),
            error: None,
            focus: true,
            plan: None,
        }
    }
}

fn kind_label(lang: Language, kind: OccurrenceKind) -> &'static str {
    match kind {
        OccurrenceKind::Cue => lang.text("Cue"),
        OccurrenceKind::Action => lang.text("Action"),
        OccurrenceKind::Dialogue => lang.text("Dialogue"),
        OccurrenceKind::Parenthetical => lang.text("Parenthetical"),
    }
}

fn scene_label(app: &ScriptApp, index: Option<usize>) -> String {
    let lang = app.prefs.appearance.language;
    match index {
        None => lang.text("Before the first scene").to_string(),
        Some(i) => {
            let number = app.session.script.scenes().get(i).and_then(|s| s.number.clone()).unwrap_or_else(|| (i + 1).to_string());
            lang.format("Sc. {n}", &[("n", number)])
        }
    }
}

/// Plan again only when an input, the script or the bible moved.
fn refresh_plan(app: &ScriptApp, d: &mut Dialog) {
    let epoch = app.session.bible_key().map(|k| k.2);
    let key: PlanKey = (d.new_name.clone(), d.keep_old, d.toggles.clone(), app.session.revision(), epoch);
    if d.plan.as_ref().is_some_and(|(k, _)| *k == key) {
        return;
    }
    let lang = app.prefs.appearance.language;
    let result = match loaded(app) {
        None => Err(String::new()),
        Some(bible) => {
            let req = RenameRequest { new_name: d.new_name.clone(), keep_old_as_alias: d.keep_old, toggles: d.toggles.clone() };
            bible.plan_rename(&d.id, &app.session.script, &req).map_err(|e| refusal(lang, &e))
        }
    };
    d.plan = Some((key, result));
}

pub(crate) fn show(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut d) = app.bible_ui.rename.take() else { return };
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    if loaded(app).is_none() {
        return;
    }
    let unchanged = d.new_name.trim() == d.old;
    refresh_plan(app, &mut d);
    let (mut apply, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::new("bible-rename")).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.label(RichText::new(lang.text("Rename character")).size(17.0).strong());
        ui.add_space(4.0);
        ui.label(lang.format("Current name: {name}", &[("name", d.old.clone())]));
        let edit = TextEdit::singleline(&mut d.new_name).id_salt("bible-rename-name").desired_width(f32::INFINITY);
        let name = hinted(ui, edit, lang.text("New name"));
        if std::mem::take(&mut d.focus) {
            name.request_focus();
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), name.id) {
                let end = egui::text::CCursor::new(d.new_name.chars().count());
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                state.store(ui.ctx(), name.id);
            }
        }
        ui.checkbox(&mut d.keep_old, lang.text("Keep the old name as an alias"));
        let plan = d.plan.as_ref().map(|(_, r)| r);
        match plan {
            Some(Err(why)) if !unchanged && !why.is_empty() => {
                ui.add_space(4.0);
                ui.label(RichText::new(why).color(t.warn));
            }
            Some(Ok(plan)) if !unchanged => preview(app, ui, &t, lang, plan, &mut d.toggles),
            _ => {}
        }
        if let Some(why) = &d.error {
            ui.label(RichText::new(why).color(t.warn));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ready = !unchanged && matches!(plan, Some(Ok(_)));
            if ui.add_enabled(ready, egui::Button::new(lang.text("Rename"))).clicked() {
                apply = true;
            }
            if ui.button(lang.text("Cancel")).clicked() {
                cancel = true;
            }
        });
    });
    let open = !cancel && !modal.should_close();
    if apply && let Some((_, Ok(plan))) = &d.plan {
        let edits: Vec<_> = plan
            .edits
            .iter()
            .map(|e| json!({"para": e.para, "start": e.start, "end": e.end, "expected": e.expected, "replacement": e.replacement}))
            .collect();
        match app.execute("bible.apply", json!({"action": "rename", "patches": plan.patches, "edits": edits})) {
            Ok(_) => {
                app.bible_ui.notice = None;
                refresh_now(app);
                return;
            }
            Err(e) => d.error = Some(e.to_string()),
        }
    }
    if open {
        app.bible_ui.rename = Some(d);
    }
}

/// What the rename changes, the suspects to tick, and the sheets it leaves alone.
fn preview(
    app: &ScriptApp,
    ui: &mut egui::Ui,
    t: &crate::theme::Tokens,
    lang: Language,
    plan: &RenamePlan,
    toggles: &mut BTreeMap<(usize, usize), bool>,
) {
    let applied: Vec<_> = plan.preview.applied().collect();
    let cues = applied.iter().filter(|o| o.kind == OccurrenceKind::Cue).count();
    ui.add_space(6.0);
    ui.label(
        RichText::new(lang.format(
            "{cues} cues and {mentions} mentions will change.",
            &[("cues", cues.to_string()), ("mentions", (applied.len() - cues).to_string())],
        ))
        .strong(),
    );
    egui::CollapsingHeader::new(lang.text("What changes")).id_salt("bible-rename-changes").show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("bible-rename-changes-list").max_height(150.0).show(ui, |ui| {
            for o in &applied {
                ui.label(
                    RichText::new(format!("{} · {} · {} → {}", scene_label(app, o.scene_index), kind_label(lang, o.kind), o.text, o.replacement))
                        .size(12.0),
                );
            }
        });
    });
    let suspects: Vec<_> = plan.preview.suspects().collect();
    if !suspects.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(lang.format("To check ({n})", &[("n", suspects.len().to_string())])).strong());
        ui.label(RichText::new(lang.text("These mentions are left as they are unless you tick them.")).size(12.0).color(t.text_soft));
        egui::ScrollArea::vertical().id_salt("bible-rename-suspects").max_height(170.0).show(ui, |ui| {
            for o in suspects {
                let mut on = o.apply;
                let label = format!("{} · {}", scene_label(app, o.scene_index), o.context.trim());
                if ui.checkbox(&mut on, label).on_hover_text(why(app, lang, o.suspicion.as_ref())).changed() {
                    toggles.insert((o.para, o.start), on);
                }
                ui.label(RichText::new(why(app, lang, o.suspicion.as_ref())).size(11.5).color(t.text_soft));
            }
        });
    }
    if !plan.skipped_sheets.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(lang.text("Episode sheets left as they are")).strong());
        for s in &plan.skipped_sheets {
            ui.label(lang.format("{name} (episode {scope}) keeps its own name.", &[("name", s.name.clone()), ("scope", s.scope.clone())]));
        }
    }
}

fn why(app: &ScriptApp, lang: Language, s: Option<&Suspicion>) -> String {
    match s {
        Some(Suspicion::LowercaseWord) => lang.text("Lower case: probably the common word.").to_string(),
        Some(Suspicion::HyphenCompound) => lang.text("Joined by a hyphen: probably another name.").to_string(),
        Some(Suspicion::LongerName { character_id }) => {
            let name = loaded(app).and_then(|b| b.character(character_id).map(|c| c.name.clone())).unwrap_or_else(|| character_id.clone());
            lang.format("Part of the longer name “{name}”.", &[("name", name)])
        }
        None => String::new(),
    }
}
