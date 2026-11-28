//! The sheet in the centre of the Bible mode (mock-up A-02): name, aliases, identity, facts and
//! relations with their provenance, then what the bible finds wrong with itself.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Align, Layout, RichText, TextEdit, Ui};
use serde_json::json;
use storycraft_bible::{
    Bible, CanonStatus, Character, EntityKind, EntityRef, EntryKind, Fact, Location, Provenance, Relation, Setting, Source, Standing,
};

use super::{act, hinted, mint_id, promote_to_canon, select, status_badge, typed_standing};
use crate::ScriptApp;
use crate::i18n::Language;
use crate::theme::{RADIUS, Tokens};

/// What is being typed in the sheet's forms, kept between frames.
#[derive(Default)]
pub(crate) struct Forms {
    /// A field being typed in: (sheet id, field) to its text, written when it loses the keyboard.
    drafts: HashMap<(String, &'static str), String>,
    alias: String,
    fact: FactForm,
    relation: RelationForm,
    pub(crate) create: Option<Create>,
}

#[derive(Default)]
struct FactForm {
    predicate: String,
    value: String,
    source: String,
    hypothesis: bool,
}

#[derive(Default)]
struct RelationForm {
    other: Option<EntityRef>,
    nature: String,
    source: String,
    hypothesis: bool,
}

/// The « new character » or « new place » form.
pub(crate) struct Create {
    pub kind: EntityKind,
    pub name: String,
    pub aliases: String,
}

impl Forms {
    pub(crate) fn reset_for_selection(&mut self) {
        self.alias.clear();
        self.fact = FactForm::default();
        self.relation = RelationForm::default();
    }
}

/// Open the creation form for a new character or place.
pub(crate) fn start_create(app: &mut ScriptApp, kind: EntityKind) {
    super::flush_drafts(app);
    app.bible_ui.forms.create = Some(Create { kind, name: String::new(), aliases: String::new() });
}

/// Write the drafts of the sheet fields, one undo step each.
pub(crate) fn flush(app: &mut ScriptApp) {
    let drafts = std::mem::take(&mut app.bible_ui.forms.drafts);
    for ((id, field), text) in drafts {
        commit_field(app, &id, field, &text);
    }
}

fn commit_field(app: &mut ScriptApp, id: &str, field: &'static str, text: &str) {
    let lines = |s: &str| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let plan = |bible: &Bible| {
        if bible.character(id).is_some() {
            bible.update_character(id, |c| match field {
                "description" => c.description = text.to_string(),
                "goals" => c.goals = text.to_string(),
                "voice" => c.voice = text.to_string(),
                _ => c.arcs = lines(text),
            })
        } else {
            bible.update_location(id, |l| match field {
                "name" => l.name = text.trim().to_string(),
                "place_type" => l.place_type = text.trim().to_string(),
                _ => l.description = text.to_string(),
            })
        }
    };
    act(app, plan, None);
}

/// A text field on a sheet: the current value until it is typed in, then the draft, written when it
/// loses the keyboard.
fn field(app: &mut ScriptApp, ui: &mut Ui, id: &str, name: &'static str, current: &str, rows: usize, hint: &str) {
    let key = (id.to_string(), name);
    let mut text = app.bible_ui.forms.drafts.get(&key).cloned().unwrap_or_else(|| current.to_string());
    let edit = TextEdit::multiline(&mut text).id_salt(("bible-field", id, name)).desired_width(f32::INFINITY).desired_rows(rows);
    let r = hinted(ui, edit, hint);
    if r.changed() {
        app.bible_ui.forms.drafts.insert(key.clone(), text);
    }
    if r.lost_focus()
        && let Some(done) = app.bible_ui.forms.drafts.remove(&key)
        && done != current
    {
        commit_field(app, id, name, &done);
    }
}

fn entity_name(bible: &Bible, r: &EntityRef) -> String {
    match r.kind {
        EntityKind::Character => bible.character(&r.id).map(|c| c.name.clone()),
        EntityKind::Location => bible.location(&r.id).map(|l| l.name.clone()),
    }
    .unwrap_or_else(|| r.id.clone())
}

fn section(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(text).size(16.0).strong().color(t.text));
    ui.add_space(4.0);
}

fn soft(t: &Tokens, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.0).color(t.text_soft)
}

/// The scene of a source as the author reads it, or `None` for a source that points at no scene.
fn source_text(app: &ScriptApp, lang: Language, s: &Source) -> Option<String> {
    let script = &app.session.script;
    let scene = s.scene.as_ref().map(|r| match storycraft_bible::scene_index_of(script, r) {
        Some(i) => {
            let number = script.scenes().get(i).and_then(|sc| sc.number.clone()).unwrap_or_else(|| (i + 1).to_string());
            lang.format("Sc. {n}", &[("n", number)])
        }
        None => lang.text("Scene no longer in the script").to_string(),
    });
    let parts: Vec<String> = scene.into_iter().chain(s.reference.clone()).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// A sheet is drawn on a white card in the middle of the desk.
fn card(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui)) {
    let width = (ui.available_width() - 40.0).clamp(320.0, 760.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(width);
        egui::Frame::NONE
            .fill(t.card)
            .stroke(egui::Stroke::new(1.0, t.chrome_line))
            .corner_radius(RADIUS)
            .shadow(egui::epaint::Shadow {
                offset: [0, 3],
                blur: 12,
                spread: 0,
                color: egui::Color32::from_black_alpha(if t.dark { 70 } else { 24 }),
            })
            .inner_margin(egui::Margin::same(26))
            .show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.with_layout(Layout::top_down(Align::Min), add);
            });
    });
}

/// The centre of the Bible mode.
pub(crate) fn view(app: &mut ScriptApp, ui: &mut Ui) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    for pane in 0..2 {
        ui.memory_mut(|mem| mem.surrender_focus(crate::canvas::canvas_id_for(pane)));
    }
    if !app.session.has_project() {
        return no_project(app, ui, &t);
    }
    let Some(bible) = super::loaded(app) else {
        let why = app.bible_ui.load_error.clone().unwrap_or_else(|| lang.text("Reading the bible…").to_string());
        ui.add_space(24.0);
        ui.vertical_centered(|ui| ui.label(soft(&t, why)));
        return;
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(22.0);
        if app.bible_ui.forms.create.is_some() {
            create_card(app, ui, &t);
            ui.add_space(14.0);
        }
        let sheet = app.bible_ui.selected.clone();
        match sheet {
            Some(r) if r.kind == EntityKind::Character && bible.character(&r.id).is_some() => character_sheet(app, ui, &t, &bible, &r.id),
            Some(r) if bible.location(&r.id).is_some() => location_sheet(app, ui, &t, &bible, &r.id),
            _ if app.bible_ui.forms.create.is_none() => empty(app, ui, &t),
            _ => {}
        }
        ui.add_space(14.0);
        problems(app, ui, &t, &bible);
        ui.add_space(22.0);
    });
}

/// A plain script has no bible: say so and offer the project that holds one.
fn no_project(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens) {
    let lang = app.prefs.appearance.language;
    ui.add_space(40.0);
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.set_max_width(460.0);
        egui::Frame::NONE.fill(t.card).stroke(egui::Stroke::new(1.0, t.chrome_line)).corner_radius(RADIUS).inner_margin(egui::Margin::same(18)).show(
            ui,
            |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new(lang.text("The bible needs a project")).size(16.0).strong());
                ui.add_space(4.0);
                ui.label(soft(
                    t,
                    lang.text(
                        "Characters, places and what is canon are kept in an enriched project, next to the script. This file is a plain script.",
                    ),
                ));
                ui.add_space(10.0);
                if ui.button(lang.text("Create Enriched Project…")).clicked() {
                    app.run("ui.createProject", json!({}));
                }
            },
        );
    });
}

/// Nothing is chosen: say what the Navigator offers.
fn empty(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens) {
    let lang = app.prefs.appearance.language;
    card(ui, t, |ui| {
        ui.label(RichText::new(lang.text("Story bible")).size(24.0).strong());
        ui.add_space(4.0);
        ui.label(soft(t, lang.text("Choose a character or a place in the Navigator, or create one.")));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(lang.text("New character")).clicked() {
                start_create(app, EntityKind::Character);
            }
            if ui.button(lang.text("New place")).clicked() {
                start_create(app, EntityKind::Location);
            }
        });
    });
}

fn create_card(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens) {
    let lang = app.prefs.appearance.language;
    let Some(mut form) = app.bible_ui.forms.create.take() else { return };
    let (mut done, mut cancel) = (false, false);
    card(ui, t, |ui| {
        let character = form.kind == EntityKind::Character;
        ui.label(RichText::new(lang.text(if character { "New character" } else { "New place" })).size(20.0).strong());
        notice(app, ui, t);
        ui.add_space(6.0);
        let name = hinted(ui, TextEdit::singleline(&mut form.name).id_salt("bible-create-name").desired_width(f32::INFINITY), lang.text("Name"));
        if character {
            ui.add_space(4.0);
            let edit = TextEdit::singleline(&mut form.aliases).id_salt("bible-create-aliases").desired_width(f32::INFINITY);
            hinted(ui, edit, lang.text("Aliases, separated by commas"));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let enter = name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(!form.name.trim().is_empty(), egui::Button::new(lang.text("Create"))).clicked() || enter {
                done = true;
            }
            if ui.button(lang.text("Cancel")).clicked() {
                cancel = true;
            }
        });
    });
    if cancel {
        return;
    }
    if done {
        let aliases: Vec<String> = form.aliases.split(',').map(str::trim).filter(|a| !a.is_empty()).map(str::to_string).collect();
        let id = mint_id(if form.kind == EntityKind::Character { "c" } else { "l" });
        let name = form.name.trim().to_string();
        let (made, kind) = (if form.kind == EntityKind::Character { EntityRef::character(&id) } else { EntityRef::location(&id) }, form.kind);
        let standing = typed_standing(app, false);
        let plan = |bible: &Bible| match kind {
            EntityKind::Character => {
                let mut c = Character::new(id, name);
                (c.aliases, c.standing) = (aliases, standing);
                bible.create_character(c)
            }
            EntityKind::Location => {
                let mut l = Location::new(id, name);
                l.standing = standing;
                bible.create_location(l)
            }
        };
        if act(app, plan, Some(made)) {
            return;
        }
    }
    app.bible_ui.forms.create = Some(form);
}

fn title_row(
    app: &mut ScriptApp,
    ui: &mut Ui,
    t: &Tokens,
    name: &str,
    kind: &str,
    standing: &Standing,
    actions: impl FnOnce(&mut ScriptApp, &mut Ui),
) {
    let lang = app.prefs.appearance.language;
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(28.0).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| actions(app, ui));
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(lang.text(kind)).size(13.0).monospace().color(t.text_soft));
        status_badge(ui, t, lang, standing);
    });
}

fn notice(app: &ScriptApp, ui: &mut Ui, t: &Tokens) {
    if let Some(why) = &app.bible_ui.notice {
        ui.add_space(8.0);
        egui::Frame::NONE.fill(t.warn_soft).corner_radius(RADIUS).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(why).size(12.5).color(t.warn));
        });
    }
}

fn character_sheet(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, bible: &Arc<Bible>, id: &str) {
    let Some(c) = bible.character(id).cloned() else { return };
    let lang = app.prefs.appearance.language;
    let me = EntityRef::character(id);
    card(ui, t, |ui| {
        title_row(app, ui, t, &c.name, "Character", &c.standing, |app, ui| {
            if ui.button(lang.text("Delete")).clicked() {
                let at = app.session.project_revision().unwrap_or(0);
                if act(app, |b| b.delete_character(id, at), None) {
                    select(app, None);
                }
            }
            if ui.button(lang.text("Rename…")).clicked() {
                app.bible_ui.rename = Some(super::rename::Dialog::new(id, &c.name));
            }
            promote_button(app, ui, EntryKind::Character, id, &c.standing);
        });
        notice(app, ui, t);

        section(ui, t, lang.text("Aliases"));
        let removable: Vec<String> = c.aliases.clone();
        if let Some(gone) = chips(ui, t, lang, &removable) {
            act(app, |b| b.remove_alias(id, &gone), None);
        }
        alias_form(app, ui, lang, |app, text| act(app, |b| b.add_alias(id, text), None));

        section(ui, t, lang.text("Identity"));
        labelled(ui, t, lang.text("Description"));
        field(app, ui, id, "description", &c.description, 3, lang.text("Who this character is"));
        labelled(ui, t, lang.text("Goals"));
        field(app, ui, id, "goals", &c.goals, 2, lang.text("What this character wants"));
        labelled(ui, t, lang.text("Voice"));
        field(app, ui, id, "voice", &c.voice, 2, lang.text("How this character speaks"));
        labelled(ui, t, lang.text("Arc"));
        field(app, ui, id, "arcs", &c.arcs.join("\n"), 2, lang.text("One step per line"));

        entries(app, ui, t, bible, &me);
        episode_sheets(app, ui, t, &c);
        legend(ui, t, lang);
    });
}

fn location_sheet(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, bible: &Arc<Bible>, id: &str) {
    let Some(l) = bible.location(id).cloned() else { return };
    let lang = app.prefs.appearance.language;
    let me = EntityRef::location(id);
    card(ui, t, |ui| {
        title_row(app, ui, t, &l.name, "Place", &l.standing, |app, ui| {
            if ui.button(lang.text("Delete")).clicked() {
                let at = app.session.project_revision().unwrap_or(0);
                if act(app, |b| b.retire(EntryKind::Location, id, at), None) {
                    select(app, None);
                }
            }
            promote_button(app, ui, EntryKind::Location, id, &l.standing);
        });
        notice(app, ui, t);

        section(ui, t, lang.text("Aliases"));
        if let Some(gone) = chips(ui, t, lang, &l.aliases) {
            act(app, |b| b.update_location(id, |x| x.aliases.retain(|a| *a != gone)), None);
        }
        alias_form(app, ui, lang, |app, text| act(app, |b| b.update_location(id, |x| x.aliases.push(text.to_string())), None));

        section(ui, t, lang.text("Identity"));
        labelled(ui, t, lang.text("Name"));
        field(app, ui, id, "name", &l.name, 1, lang.text("Name"));
        labelled(ui, t, lang.text("Kind of place"));
        field(app, ui, id, "place_type", &l.place_type, 1, lang.text("A garden, a cellar, a train"));
        labelled(ui, t, lang.text("Setting"));
        setting_picker(app, ui, lang, id, l.setting);
        labelled(ui, t, lang.text("Description"));
        field(app, ui, id, "description", &l.description, 3, lang.text("What this place looks like"));

        entries(app, ui, t, bible, &me);
        legend(ui, t, lang);
    });
}

fn labelled(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(12.5).strong().color(t.text_soft));
}

fn setting_picker(app: &mut ScriptApp, ui: &mut Ui, lang: Language, id: &str, current: Option<Setting>) {
    let name = |s: Option<Setting>| match s {
        None => lang.text("Not set"),
        Some(Setting::Interior) => lang.text("Interior"),
        Some(Setting::Exterior) => lang.text("Exterior"),
        Some(Setting::Both) => lang.text("Interior and exterior"),
    };
    let mut next = current;
    egui::ComboBox::from_id_salt(("bible-setting", id)).selected_text(name(current)).show_ui(ui, |ui| {
        for s in [None, Some(Setting::Interior), Some(Setting::Exterior), Some(Setting::Both)] {
            ui.selectable_value(&mut next, s, name(s));
        }
    });
    if next != current {
        act(app, |b| b.update_location(id, |l| l.setting = next), None);
    }
}

/// Alias chips with their cross; the one removed, if any.
fn chips(ui: &mut Ui, t: &Tokens, lang: Language, items: &[String]) -> Option<String> {
    let mut gone = None;
    ui.horizontal_wrapped(|ui| {
        for item in items {
            egui::Frame::NONE
                .fill(t.accent.gamma_multiply(if t.dark { 0.25 } else { 0.12 }))
                .corner_radius(11.0)
                .inner_margin(egui::Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(item).size(13.0).color(t.text));
                        let x = ui.add(egui::Label::new(RichText::new("×").size(13.0).color(t.accent)).sense(egui::Sense::click()));
                        if x.on_hover_text(lang.format("Remove the alias “{alias}”", &[("alias", item.clone())])).clicked() {
                            gone = Some(item.clone());
                        }
                    });
                });
        }
    });
    gone
}

fn alias_form(app: &mut ScriptApp, ui: &mut Ui, lang: Language, add: impl FnOnce(&mut ScriptApp, &str) -> bool) {
    let mut text = std::mem::take(&mut app.bible_ui.forms.alias);
    let mut submit = false;
    ui.horizontal(|ui| {
        let r = hinted(ui, TextEdit::singleline(&mut text).id_salt("bible-alias").desired_width(180.0), lang.text("Add an alias…"));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        submit = (ui.add_enabled(!text.trim().is_empty(), egui::Button::new(lang.text("Add alias"))).clicked() || enter) && !text.trim().is_empty();
    });
    if submit && add(app, text.trim()) {
        text.clear();
    }
    app.bible_ui.forms.alias = text;
}

/// « Confirmer au canon » on anything the author has not confirmed yet.
fn promote_button(app: &mut ScriptApp, ui: &mut Ui, kind: EntryKind, id: &str, standing: &Standing) {
    if standing.status == CanonStatus::Canonical {
        return;
    }
    let lang = app.prefs.appearance.language;
    if ui.button(lang.text("Confirm as canon")).on_hover_text(lang.text("Only you can make something canon")).clicked() {
        promote_to_canon(app, kind, id);
    }
}

/// The look of a hypothesis, for the legend.
fn hypothesis_standing() -> Standing {
    Standing { status: CanonStatus::Hypothesis, provenance: Provenance::Manual, confirmed_by: None }
}

/// The facts and the relations of a sheet, each with its provenance badge and its source.
fn entries(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, bible: &Arc<Bible>, me: &EntityRef) {
    let lang = app.prefs.appearance.language;
    let mut facts: Vec<Fact> = bible.facts_by_subject(me, None).into_iter().cloned().collect();
    facts.sort_by(|a, b| a.id.cmp(&b.id));
    section(ui, t, lang.text("Facts"));
    if facts.is_empty() {
        ui.label(soft(t, lang.text("No facts yet.")));
    }
    for f in &facts {
        row(app, ui, t, EntryKind::Fact, &f.id, &f.standing, &f.source, |ui| {
            ui.label(RichText::new(lang.format("{label}:", &[("label", f.predicate.clone())])).strong());
            ui.label(&f.value);
        });
    }
    fact_form(app, ui, lang, me);

    let mut relations: Vec<Relation> = bible.relations_of(me).into_iter().cloned().collect();
    relations.sort_by(|a, b| a.id.cmp(&b.id));
    section(ui, t, lang.text("Relations"));
    if relations.is_empty() {
        ui.label(soft(t, lang.text("No relations yet.")));
    }
    for r in &relations {
        let other = if r.from == *me { &r.to } else { &r.from };
        row(app, ui, t, EntryKind::Relation, &r.id, &r.standing, &r.source, |ui| {
            ui.label(RichText::new(entity_name(bible, other)).strong());
            ui.label(&r.nature);
        });
    }
    relation_form(app, ui, lang, bible, me);
}

/// One fact or relation: what it says, its badge, its source and the actions that fit its status.
fn row(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, kind: EntryKind, id: &str, standing: &Standing, source: &Source, says: impl FnOnce(&mut Ui)) {
    let lang = app.prefs.appearance.language;
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.chrome_line)).corner_radius(RADIUS).inner_margin(egui::Margin::symmetric(10, 6)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                says(ui);
                status_badge(ui, t, lang, standing);
                if let Some(src) = source_text(app, lang, source) {
                    let goto = source.scene.as_ref().and_then(|r| storycraft_bible::scene_index_of(&app.session.script, r));
                    match goto {
                        Some(index) => {
                            if ui.link(&src).clicked() {
                                app.run("scene.goto", json!({"index": index}));
                                crate::split::show_page(app);
                            }
                        }
                        None => {
                            ui.label(soft(t, src));
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(lang.text("Delete")).clicked() {
                        let at = app.session.project_revision().unwrap_or(0);
                        act(app, |b| b.retire(kind, id, at), None);
                    }
                    if standing.status == CanonStatus::Canonical {
                        if ui.small_button(lang.text("Mark as hypothesis")).clicked() {
                            act(app, |b| b.set_status(kind, id, CanonStatus::Hypothesis), None);
                        }
                    } else if ui.small_button(lang.text("Confirm as canon")).on_hover_text(lang.text("Only you can make something canon")).clicked() {
                        promote_to_canon(app, kind, id);
                    }
                });
            });
        },
    );
    ui.add_space(3.0);
}

fn fact_form(app: &mut ScriptApp, ui: &mut Ui, lang: Language, me: &EntityRef) {
    let mut form = std::mem::take(&mut app.bible_ui.forms.fact);
    let mut submit = false;
    ui.horizontal_wrapped(|ui| {
        hinted(ui, TextEdit::singleline(&mut form.predicate).id_salt("bible-fact-predicate").desired_width(130.0), lang.text("Fact, e.g. Age"));
        let value = hinted(ui, TextEdit::singleline(&mut form.value).id_salt("bible-fact-value").desired_width(150.0), lang.text("Value"));
        hinted(ui, TextEdit::singleline(&mut form.source).id_salt("bible-fact-source").desired_width(130.0), lang.text("Source (optional)"));
        ui.checkbox(&mut form.hypothesis, lang.text("Hypothesis"));
        let ready = !form.predicate.trim().is_empty() && !form.value.trim().is_empty();
        let enter = value.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        submit = (ui.add_enabled(ready, egui::Button::new(lang.text("Add fact"))).clicked() || enter) && ready;
    });
    if submit {
        let mut fact = Fact::new(mint_id("f"), me.clone(), form.predicate.trim(), form.value.trim());
        fact.standing = typed_standing(app, form.hypothesis);
        fact.source.reference = Some(form.source.trim().to_string()).filter(|s| !s.is_empty());
        if act(app, |b| b.create_fact(fact), None) {
            form = FactForm::default();
        }
    }
    app.bible_ui.forms.fact = form;
}

fn relation_form(app: &mut ScriptApp, ui: &mut Ui, lang: Language, bible: &Bible, me: &EntityRef) {
    let mut form = std::mem::take(&mut app.bible_ui.forms.relation);
    let mut submit = false;
    ui.horizontal_wrapped(|ui| {
        let shown = form.other.as_ref().map_or_else(|| lang.text("With…").to_string(), |o| entity_name(bible, o));
        egui::ComboBox::from_id_salt("bible-relation-other").selected_text(shown).show_ui(ui, |ui| {
            for c in sorted_characters(bible).into_iter().filter(|c| EntityRef::character(&c.id) != *me) {
                ui.selectable_value(&mut form.other, Some(EntityRef::character(&c.id)), &c.name);
            }
            for l in sorted_locations(bible).into_iter().filter(|l| EntityRef::location(&l.id) != *me) {
                ui.selectable_value(&mut form.other, Some(EntityRef::location(&l.id)), &l.name);
            }
        });
        let nature = hinted(
            ui,
            TextEdit::singleline(&mut form.nature).id_salt("bible-relation-nature").desired_width(150.0),
            lang.text("Link, e.g. former lover"),
        );
        hinted(ui, TextEdit::singleline(&mut form.source).id_salt("bible-relation-source").desired_width(130.0), lang.text("Source (optional)"));
        ui.checkbox(&mut form.hypothesis, lang.text("Hypothesis"));
        let ready = form.other.is_some() && !form.nature.trim().is_empty();
        let enter = nature.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        submit = (ui.add_enabled(ready, egui::Button::new(lang.text("Add relation"))).clicked() || enter) && ready;
    });
    if submit && let Some(other) = form.other.clone() {
        let mut relation = Relation::new(mint_id("r"), me.clone(), other, form.nature.trim());
        relation.standing = typed_standing(app, form.hypothesis);
        relation.source.reference = Some(form.source.trim().to_string()).filter(|s| !s.is_empty());
        if act(app, |b| b.create_relation(relation), None) {
            form = RelationForm::default();
        }
    }
    app.bible_ui.forms.relation = form;
}

/// Episode sheets that override this one: shown, with whether they follow the shared name.
fn episode_sheets(app: &ScriptApp, ui: &mut Ui, t: &Tokens, shared: &Character) {
    let lang = app.prefs.appearance.language;
    let mut sheets: Vec<&Character> = app.bible_ui.episodes.iter().filter(|s| s.overrides.as_deref() == Some(shared.id.as_str())).collect();
    if sheets.is_empty() {
        return;
    }
    sheets.sort_by(|a, b| a.id.cmp(&b.id));
    section(ui, t, lang.text("Episode sheets"));
    for s in sheets {
        let marker = if s.inherits_name_from(shared) { "Follows the shared name" } else { "Has its own name" };
        ui.label(format!("{} · {} · {}", s.scope.clone().unwrap_or_default(), s.name, lang.text(marker)));
    }
}

fn legend(ui: &mut Ui, t: &Tokens, lang: Language) {
    ui.add_space(16.0);
    ui.horizontal_wrapped(|ui| {
        let on = Standing::manual();
        let off = hypothesis_standing();
        status_badge(ui, t, lang, &on);
        ui.label(soft(t, lang.text("= confirmed by the author")));
        ui.label(soft(t, "·"));
        status_badge(ui, t, lang, &off);
        ui.label(soft(t, lang.text("= to confirm")));
    });
}

pub(crate) fn sorted_characters(bible: &Bible) -> Vec<&Character> {
    let mut v: Vec<&Character> = bible.characters().collect();
    v.sort_by_key(|c| (c.name.to_lowercase(), c.id.clone()));
    v
}

pub(crate) fn sorted_locations(bible: &Bible) -> Vec<&Location> {
    let mut v: Vec<&Location> = bible.locations().collect();
    v.sort_by_key(|l| (l.name.to_lowercase(), l.id.clone()));
    v
}

/// What the bible finds wrong with itself: dangling sources, contradictions, broken rows.
fn problems(app: &ScriptApp, ui: &mut Ui, t: &Tokens, bible: &Bible) {
    let lang = app.prefs.appearance.language;
    let script = &app.session.script;
    let mut lines: Vec<String> = Vec::new();
    for d in bible.dangling_scene_refs(script) {
        let what = match d.table {
            storycraft_bible::T_FACT => {
                bible.fact(&d.entry_id).map(|f| lang.format("{label}: {value}", &[("label", f.predicate.clone()), ("value", f.value.clone())]))
            }
            _ => bible.relation(&d.entry_id).map(|r| r.nature.clone()),
        };
        lines.push(lang.format("“{what}” points at a scene that is no longer in the script.", &[("what", what.unwrap_or(d.entry_id))]));
    }
    for c in bible.contradictions(None) {
        lines.push(lang.format(
            "Contradiction about {who}: {predicate} is “{a}” and “{b}”.",
            &[
                ("who", entity_name(bible, &c.first.subject)),
                ("predicate", c.first.predicate.clone()),
                ("a", c.first.value.clone()),
                ("b", c.second.value.clone()),
            ],
        ));
    }
    lines.extend(bible.problems());
    if lines.is_empty() {
        return;
    }
    card(ui, t, |ui| {
        ui.label(RichText::new(lang.format("To check ({n})", &[("n", lines.len().to_string())])).size(16.0).strong());
        ui.add_space(4.0);
        for l in &lines {
            ui.label(RichText::new(l).size(12.5));
        }
    });
}
