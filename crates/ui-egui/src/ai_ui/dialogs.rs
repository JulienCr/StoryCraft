//! The three windows of the assistant: the request, the consent, the settings.

use egui::{Color32, Id, RichText};
use storycraft_ai::consent::{Grants, ProviderKey};
use storycraft_ai::pack::{ContextPack, Scope};
use storycraft_ai::provider::Locality;

use super::runtime;
use super::settings::{self, Status};
use super::{Consent, EraseAsk};
use crate::ScriptApp;
use crate::i18n::Language;
use crate::persist::Retention;

/// The predefined requests of spec 03: label (catalogue key), analysis or rewrite, the instruction sent.
const PRESETS: &[(&str, bool, &str)] = &[
    ("Tighten", false, "Rewrite the target passage so it is tighter and shorter. Keep every fact and the character's voice."),
    ("Sharpen the conflict", false, "Rewrite the target passage so the conflict is sharper and the tension higher. Change no fact."),
    ("More subtext", false, "Rewrite the target passage with more subtext: say less outright, imply more. Change no fact."),
    ("Make it clearer", false, "Rewrite the target passage so it is clearer and simpler. Keep the meaning and the voice."),
    ("Script doctor", true, "Analyse the target passage and its scene: goal, conflict, stakes, rhythm, credibility. Do not rewrite anything."),
    (
        "Continuity check",
        true,
        "List possible contradictions between the target passage and the other passages, the canon and the notes. Say what is certain and what is only possible. Do not rewrite anything.",
    ),
];

/// What the author asked, as the window shows it: a predefined request reads in the interface language.
pub fn instruction_text(lang: Language, instruction: &str) -> String {
    PRESETS.iter().find(|(_, _, text)| *text == instruction).map_or_else(|| instruction.to_string(), |(label, _, _)| lang.text(label).to_string())
}

pub fn show(app: &mut ScriptApp, ctx: &egui::Context) {
    composer(app, ctx);
    consent(app, ctx);
    settings_window(app, ctx);
    confirm_erase(app, ctx);
}

fn scope_label(lang: Language, s: Scope) -> &'static str {
    match s {
        Scope::Selection => lang.text("The passage you selected"),
        Scope::Scene => lang.text("The rest of the scene"),
        Scope::Work => lang.text("A wider extent of the work"),
        Scope::Bible => lang.text("Canonical bible facts of the characters in the scene"),
        Scope::Notes => lang.text("Project notes that are not private"),
        Scope::PrivateNotes => lang.text(
            "Your notes (in the text and of the project): private notes, sent as the author's own notes, labelled as such, never as manuscript text",
        ),
    }
}

fn composer(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut c) = app.ai.composer.take() else { return };
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let mut open = true;
    let mut send = false;
    let mut settings = false;
    let selection = super::pack::selection(&app.session);
    egui::Window::new(lang.text("Ask the Assistant"))
        .id(Id::new("ai-composer"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            match &selection {
                Ok(sel) => {
                    let line = lang.format(
                        "Scene {heading}: {n} paragraph(s) selected.",
                        &[("heading", sel.heading.clone()), ("n", sel.targets.len().to_string())],
                    );
                    ui.label(RichText::new(line).size(12.5));
                }
                Err(why) => {
                    ui.label(RichText::new(why.message(lang)).color(t.warn));
                }
            }
            let provider = app.prefs.ai.settings.provider.provider_id.clone();
            ui.horizontal(|ui| {
                let text = match provider {
                    Some(p) => lang.format("Provider: {p}", &[("p", p)]),
                    None => lang.text("No provider chosen.").to_string(),
                };
                ui.label(RichText::new(text).size(12.0).color(t.text_soft));
                if ui.small_button(lang.text("AI Settings…")).clicked() {
                    settings = true;
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(lang.text("Requests")).strong().size(12.0));
            ui.horizontal_wrapped(|ui| {
                for (label, analysis, instruction) in PRESETS {
                    if ui.button(lang.text(label)).clicked() {
                        c.analysis = *analysis;
                        c.text = (*instruction).to_string();
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.radio_value(&mut c.analysis, false, lang.text("Rewrite (proposes a diff)"));
                ui.radio_value(&mut c.analysis, true, lang.text("Analyse (no change proposed)"));
            });
            let edit = egui::TextEdit::multiline(&mut c.text)
                .id_salt("ai-instruction")
                .hint_text(lang.text("Or write your own request…"))
                .desired_width(f32::INFINITY)
                .desired_rows(4);
            let field = ui.add(edit);
            if !c.focus_pending {
                field.request_focus();
                c.focus_pending = true;
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(lang.text(
                    "The selected paragraphs and their scene go to the provider, after your consent. Nothing is changed until you accept a proposal.",
                ))
                .size(11.0)
                .color(t.text_soft),
            );
            if let Some(e) = &c.error {
                ui.label(RichText::new(e).color(t.warn));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(selection.is_ok(), egui::Button::new(RichText::new(lang.text("Send")).color(Color32::WHITE)).fill(t.accent_fill))
                    .clicked()
                {
                    send = true;
                }
            });
        });
    if settings {
        super::apply(app, super::Act::Settings);
    }
    if send {
        match super::submit(app, c.analysis, &c.text) {
            Ok(()) => open = false,
            Err(why) => c.error = Some(why),
        }
    }
    if open {
        app.ai.composer = Some(c);
    }
}

/// Bytes and passage count of each scope of a pack.
fn scope_rows(pack: &ContextPack) -> Vec<(Scope, usize, usize)> {
    pack.scopes()
        .into_iter()
        .map(|s| (s, pack.spans.iter().filter(|x| x.scope == s).count(), pack.spans.iter().filter(|x| x.scope == s).map(|x| x.text.len()).sum()))
        .collect()
}

fn consent(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut c) = app.ai.consent.take() else { return };
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let mut decision: Option<bool> = None;
    let info = c.job.info.clone();
    let pack = c.job.request.pack.clone();
    egui::Window::new(lang.text("Send to the provider?"))
        .id(Id::new("ai-consent"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(480.0)
        .show(ctx, |ui| {
            ui.label(RichText::new(lang.text("Recipient")).strong());
            let place = if info.locality == Locality::Local { lang.text("stays on this machine") } else { lang.text("leaves this machine") };
            let endpoint = info.endpoint.clone().unwrap_or_else(|| lang.text("via the installed program").to_string());
            ui.label(lang.format(
                "{provider} · model {model} · {endpoint} — {place}",
                &[("provider", info.provider_id.clone()), ("model", info.model.clone()), ("endpoint", endpoint), ("place", place.to_string())],
            ));
            ui.add_space(6.0);
            ui.label(RichText::new(lang.text("What would be sent")).strong());
            for (scope, n, bytes) in scope_rows(&pack) {
                let asked = if c.missing.contains(&scope) { "" } else { " ✓" };
                ui.label(format!(
                    "• {} — {} · {}{asked}",
                    scope_label(lang, scope),
                    lang.count(n, "{n} passage", "{n} passages"),
                    lang.format("{b} bytes", &[("b", bytes.to_string())])
                ));
            }
            if !pack.scopes().contains(&Scope::PrivateNotes) {
                ui.label(RichText::new(lang.text("• Private notes: none in this scene.")).color(t.text_soft));
            }
            ui.label(lang.format(
                "Total: {b} bytes, about {t} tokens (an estimate).",
                &[("b", pack.total_bytes().to_string()), ("t", pack.estimated_tokens().to_string())],
            ));
            if !pack.warnings.is_empty() {
                let n: usize = pack.warnings.iter().map(|w| w.stripped_chars).sum();
                ui.label(
                    RichText::new(
                        lang.format(
                            "{n} hidden characters were removed from the copy that is sent. Your text is not changed.",
                            &[("n", n.to_string())],
                        ),
                    )
                    .color(t.warn),
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(lang.text("Retention by the provider: unknown to StoryCraft. See the provider's terms.")).size(11.5).color(t.text_soft),
            );
            ui.checkbox(&mut c.remember, lang.text("Remember this choice for this project on this machine"));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(lang.text("Allow and send")).color(Color32::WHITE)).fill(t.accent_fill)).clicked() {
                    decision = Some(true);
                }
                if ui.button(lang.text("Cancel")).clicked() {
                    decision = Some(false);
                }
            });
        });
    match decision {
        Some(true) => {
            let Consent { job, missing, remember } = c;
            runtime::grant(app, job.key(), missing, remember);
            runtime::start(app, job);
        }
        Some(false) => app.set_status(lang.text("Nothing was sent.")),
        None => app.ai.consent = Some(c),
    }
}

fn status_text(lang: Language, s: &Status) -> String {
    match s {
        Status::Unknown => lang.text("Checking…").into(),
        Status::NotBuilt => lang.text("Unavailable: this build does not include claude -p (personal builds only).").into(),
        Status::Available(v) => lang.format("Detected on this machine: {v}", &[("v", v.clone())]),
        Status::Missing => lang.text("Not found. Install the native Claude Code and sign in.").into(),
        Status::Shim => lang.text("An npm .cmd shim cannot be used. Install the native Claude Code.").into(),
        Status::NotRunnable(why) => lang.format("Could not run: {why}", &[("why", why.clone())]),
        Status::MissingFlags(_) => lang.text("This version of Claude Code lacks options the assistant needs. Update it.").into(),
    }
}

fn settings_window(app: &mut ScriptApp, ctx: &egui::Context) {
    if !app.ai.settings_open {
        return;
    }
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let mut open = true;
    let mut ask: Option<EraseAsk> = None;
    let mut commit_days: Option<u32> = None;
    let mut mode_to_purge = false;
    let draft_in = app.ai.retention_draft;
    let previous = (app.prefs.ai.retention, app.prefs.ai.retention_days);
    let mut draft_out = draft_in;
    let mut revoke: Option<ProviderKey> = None;
    let status = app.ai.provider_status.clone();
    let grants: Grants = app.ai.runtime.as_ref().map(|r| r.grants.clone()).unwrap_or_default();
    let granted: Vec<(ProviderKey, Vec<Scope>)> = grants_list(&grants);
    egui::Window::new(lang.text("AI Settings"))
        .id(Id::new("ai-settings"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.label(RichText::new(lang.text("Provider")).strong());
            let chosen = app.prefs.ai.settings.provider.provider_id.as_deref() == Some(settings::CLAUDE_CLI);
            ui.label(lang.text("Claude Code (claude -p)"));
            ui.label(RichText::new(status_text(lang, &status)).size(12.0).color(t.text_soft));
            ui.label(RichText::new(lang.text("Personal use only: this backend is not in distributed builds.")).size(11.0).color(t.text_soft));
            ui.horizontal(|ui| {
                if chosen {
                    ui.label(RichText::new(lang.text("In use.")).color(t.accent));
                    if ui.button(lang.text("Stop using")).clicked() {
                        app.prefs.ai.settings.provider.provider_id = None;
                    }
                } else {
                    let suggested = settings::suggested(&status, &app.prefs.ai) == Some(settings::CLAUDE_CLI);
                    let label = if suggested { lang.text("Use claude -p (suggested)") } else { lang.text("Use claude -p") };
                    if ui.add_enabled(status.usable(), egui::Button::new(label)).clicked() {
                        app.prefs.ai.settings.provider.provider_id = Some(settings::CLAUDE_CLI.to_string());
                    }
                }
                if ui.button(lang.text("Check again")).clicked() {
                    super::probe(app);
                }
            });
            ui.add_space(6.0);
            egui::Grid::new("ai-settings-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                let p = &mut app.prefs.ai.settings.provider;
                ui.label(lang.text("Model"));
                let mut model = p.model.clone().unwrap_or_default();
                if ui.add(egui::TextEdit::singleline(&mut model).hint_text(lang.text("default")).desired_width(220.0)).changed() {
                    p.model = (!model.is_empty()).then_some(model.clone());
                }
                ui.end_row();
                if !settings::valid_model(&model) {
                    ui.label("");
                    ui.label(RichText::new(lang.text("This model name is not accepted.")).color(t.warn));
                    ui.end_row();
                }
                ui.label(lang.text("Endpoint"));
                let mut endpoint = p.endpoint.clone().unwrap_or_default();
                if ui
                    .add(egui::TextEdit::singleline(&mut endpoint).hint_text(lang.text("for HTTP providers (not built yet)")).desired_width(220.0))
                    .changed()
                {
                    p.endpoint = (!endpoint.is_empty()).then_some(endpoint);
                }
                ui.end_row();
                ui.label(lang.text("Path of claude"));
                ui.add(egui::TextEdit::singleline(&mut app.prefs.ai.claude_path).hint_text(lang.text("on the PATH")).desired_width(220.0));
                ui.end_row();
                ui.label(lang.text("Time limit (seconds)"));
                ui.add(egui::DragValue::new(&mut app.prefs.ai.timeout_secs).range(10..=600));
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.label(RichText::new(lang.text("Audit journal: the exact text sent")).strong());
            let ai = &mut app.prefs.ai;
            let before = ai.retention;
            ui.radio_value(&mut ai.retention, Retention::Keep, lang.text("Keep it as long as the project exists"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut ai.retention, Retention::PurgeOlder, lang.text("Erase it when older than"));
                let mut days = draft_in.unwrap_or(ai.retention_days);
                let r = ui.add(egui::DragValue::new(&mut days).range(1..=3650).suffix(format!(" {}", lang.text("days"))));
                if r.changed() {
                    draft_out = Some(days);
                }
                if r.drag_stopped() || r.lost_focus() {
                    commit_days = Some(days);
                }
            });
            ui.radio_value(&mut ai.retention, Retention::ManifestOnly, lang.text("Keep only the manifest (never the text)"));
            mode_to_purge = before != Retention::PurgeOlder && ai.retention == Retention::PurgeOlder;
            ui.horizontal(|ui| {
                if ui.button(lang.text("Erase the exact texts now")).clicked() {
                    ask = Some(EraseAsk::Texts { count: runtime::kept_texts(app, None) });
                }
                let idle = app.ai.inflight.is_empty();
                let erase = egui::Button::new(lang.text("Erase the whole journal"));
                if ui.add_enabled(idle, erase).on_disabled_hover_text(lang.text("Wait for the running requests to finish.")).clicked() {
                    ask = Some(EraseAsk::Journal { count: runtime::journal_len(app) });
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(lang.text("Consents for this project")).strong());
            if granted.is_empty() {
                ui.label(RichText::new(lang.text("None given.")).color(t.text_soft));
            }
            for (key, scopes) in &granted {
                ui.horizontal(|ui| {
                    let names: Vec<&str> = scopes.iter().map(|s| scope_short(lang, *s)).collect();
                    ui.label(format!("{} · {} — {}", key.provider_id, key.model, names.join(", ")));
                    if ui.small_button(lang.text("Revoke")).clicked() {
                        revoke = Some(key.clone());
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(lang.text("The project's own mode (off, local only, allowed) is set in Tools › AI › Project AI Mode."))
                    .size(11.0)
                    .color(t.text_soft),
            );
        });
    if let Some(key) = revoke {
        runtime::revoke(app, &key);
    }
    app.ai.retention_draft = draft_out;
    if let Some(days) = commit_days.filter(|d| *d != app.prefs.ai.retention_days) {
        app.ai.retention_draft = None;
        app.prefs.ai.retention_days = days;
        if app.prefs.ai.retention == Retention::PurgeOlder {
            ask = ask_older(app, days, previous);
        }
    } else if mode_to_purge {
        ask = ask_older(app, app.prefs.ai.retention_days, previous);
    }
    if ask.is_some() {
        app.ai.confirm_erase = ask;
    }
    app.ai.settings_open = open;
}

/// The confirmation to ask before erasing texts older than `days`; none when nothing would be erased.
fn ask_older(app: &ScriptApp, days: u32, previous: (Retention, u32)) -> Option<EraseAsk> {
    let count = runtime::kept_texts(app, Some(days));
    (count > 0).then_some(EraseAsk::Older { days, previous, count })
}

/// Nothing on the audit journal is erased before the author confirms here.
fn confirm_erase(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(ask) = app.ai.confirm_erase.take() else { return };
    let lang = app.prefs.appearance.language;
    let text = match &ask {
        EraseAsk::Older { days, count, .. } => lang.format(
            "Erase the exact text of {n} audit entries older than {d} days? The manifests stay.",
            &[("n", count.to_string()), ("d", days.to_string())],
        ),
        EraseAsk::Texts { count } => lang.format("Erase the exact text of all {n} audit entries? The manifests stay.", &[("n", count.to_string())]),
        EraseAsk::Journal { count } => {
            lang.format("Erase the whole audit journal ({n} entries)? Your text and your canon are not touched.", &[("n", count.to_string())])
        }
    };
    let mut answer = None;
    egui::Window::new(lang.text("Confirm erasure"))
        .id(Id::new("ai-erase"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(text);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(lang.text("Erase")).clicked() {
                    answer = Some(true);
                }
                if ui.button(lang.text("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    match (answer, ask) {
        (None, ask) => app.ai.confirm_erase = Some(ask),
        (Some(true), EraseAsk::Older { days, .. }) => {
            let n = runtime::purge_older(app, days);
            app.set_status(lang.count(n, "{n} exact text erased.", "{n} exact texts erased."));
        }
        (Some(true), EraseAsk::Texts { .. }) => {
            let n = runtime::purge_sent_text(app);
            app.set_status(lang.count(n, "{n} exact text erased.", "{n} exact texts erased."));
        }
        (Some(true), EraseAsk::Journal { .. }) if app.ai.inflight.is_empty() => runtime::erase_audit(app),
        (Some(true), EraseAsk::Journal { .. }) => app.set_status(lang.text("Wait for the running requests to finish.")),
        (Some(false), EraseAsk::Older { previous, .. }) => (app.prefs.ai.retention, app.prefs.ai.retention_days) = previous,
        (Some(false), _) => {}
    }
}

fn scope_short(lang: Language, s: Scope) -> &'static str {
    match s {
        Scope::Selection => lang.text("selection"),
        Scope::Scene => lang.text("scene"),
        Scope::Work => lang.text("work"),
        Scope::Bible => lang.text("bible"),
        Scope::Notes => lang.text("notes"),
        Scope::PrivateNotes => lang.text("private notes"),
    }
}

/// The grants as `(key, scopes)`, read through their serialised form (the type keeps its map private).
fn grants_list(grants: &Grants) -> Vec<(ProviderKey, Vec<Scope>)> {
    #[derive(serde::Deserialize)]
    struct Record {
        key: ProviderKey,
        scopes: Vec<Scope>,
    }
    serde_json::to_value(grants)
        .ok()
        .and_then(|v| serde_json::from_value::<Vec<Record>>(v).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.key, r.scopes))
        .collect()
}
