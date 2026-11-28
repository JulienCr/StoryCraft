//! The Inspector's AI tab: what is running, the proposal in focus with its sources, the history of proposals,
//! and the audit journal of what left the machine.

use egui::{RichText, Ui};
use storycraft_ai::audit::{AuditEntry, AuditResult};
use storycraft_ai::settings::AiCeiling;

use super::card;
use super::proposals::{Cite, CiteKind, Kind, Standing, block_text};
use super::{Act, Entry};
use crate::ScriptApp;
use crate::i18n::Language;
use crate::theme::Tokens;

pub fn show(app: &mut ScriptApp, ui: &mut Ui) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    if !app.session.has_project() {
        ui.label(RichText::new(lang.text("The assistant needs a project: create or open one first.")).color(t.text_soft));
        return;
    }
    let mut acts = Vec::new();
    header(app, ui, &t, lang, &mut acts);
    running(app, ui, &t, lang, &mut acts);
    focus_block(app, ui, &t, lang, &mut acts);
    history(app, ui, &t, lang, &mut acts);
    journal(app, ui, &t, lang);
    for a in acts {
        super::apply(app, a);
    }
}

fn section(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(12.0).strong());
    ui.add_space(2.0);
}

fn header(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, acts: &mut Vec<Act>) {
    let mode = match app.ai.ceiling() {
        Some(AiCeiling::Allowed) => "Allowed",
        Some(AiCeiling::LocalOnly) => "Local only",
        _ => "Off",
    };
    ui.label(RichText::new(lang.format("Project AI mode: {mode}", &[("mode", lang.text(mode).to_string())])).size(12.0).color(t.text_soft));
    let provider = app.prefs.ai.settings.provider.provider_id.clone().unwrap_or_else(|| lang.text("none").to_string());
    ui.label(RichText::new(lang.format("Provider: {p}", &[("p", provider)])).size(12.0).color(t.text_soft));
    ui.horizontal(|ui| {
        if ui.button(lang.text("Ask the Assistant…")).clicked() {
            acts.push(Act::Ask);
        }
        if ui.button(lang.text("AI Settings…")).clicked() {
            acts.push(Act::Settings);
        }
    });
}

fn running(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, acts: &mut Vec<Act>) {
    if app.ai.inflight.is_empty() {
        return;
    }
    section(ui, lang.text("Running"));
    for f in &app.ai.inflight {
        ui.horizontal(|ui| {
            ui.spinner();
            let text = lang.format("{heading} · {s} s", &[("heading", f.heading.clone()), ("s", f.started.elapsed().as_secs().to_string())]);
            ui.label(RichText::new(text).size(12.0).color(t.text));
            if ui.small_button(lang.text("Cancel")).clicked() {
                acts.push(Act::Cancel(f.request_id.clone()));
            }
        });
    }
}

fn pick_focus<'a>(app: &'a ScriptApp, entries: &'a [Entry]) -> Option<&'a Entry> {
    let by_focus = app.ai.focus.as_ref().and_then(|id| entries.iter().find(|e| &e.proposal.id == id));
    by_focus.or_else(|| entries.iter().rev().find(|e| e.standing == Standing::Pending))
}

fn standing_label(lang: Language, s: Standing) -> &'static str {
    match s {
        Standing::Pending => lang.text("Pending"),
        Standing::Stale => lang.text("Stale"),
        Standing::Accepted => lang.text("Accepted"),
        Standing::Refused => lang.text("Refused"),
    }
}

fn focus_section(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, e: &Entry, acts: &mut Vec<Act>) {
    let groups = card::groups(&app.ai.view);
    let group = e.proposal.group();
    let siblings = groups.iter().find(|(g, _)| *g == group).map_or(1, |(_, v)| v.len());
    section(ui, lang.text("Proposal"));
    let kind = if e.proposal.row.kind == Kind::Analysis { lang.text("Analysis") } else { lang.text("Rewrite") };
    ui.label(RichText::new(format!("{kind} · {}", standing_label(lang, e.standing))).size(12.0).color(t.accent));
    ui.label(RichText::new(super::dialogs::instruction_text(lang, &e.proposal.row.instruction)).size(11.5).italics().color(t.text_soft));
    ui.add_space(2.0);
    ui.label(RichText::new(lang.text("No change is applied to the text until you accept.")).size(11.0).color(t.accent));
    if e.proposal.row.kind == Kind::Rewrite && e.standing == Standing::Pending {
        ui.add_space(2.0);
        ui.label(card::diff_of(ui, t, e, &app.session.script));
    }
    ui.add_space(2.0);
    card::rationale(ui, t, lang, &e.proposal);
    sources(app, ui, t, lang, &e.proposal.row.citations, acts);
    ui.add_space(4.0);
    match (e.standing, e.proposal.row.kind) {
        (Standing::Pending, Kind::Rewrite) => {
            if let Some(a) = card::buttons(ui, t, lang, &e.proposal.id, &group, siblings, e.anchor.rebased) {
                acts.push(a);
            }
        }
        (Standing::Pending, Kind::Analysis) => {
            if ui.button(lang.text("Dismiss")).clicked() {
                acts.push(Act::Refuse(e.proposal.id.clone()));
            }
        }
        (Standing::Stale, _) => {
            ui.label(RichText::new(lang.text("The passage changed since the request. Nothing was applied.")).size(11.5).color(t.warn));
            ui.horizontal(|ui| {
                if ui.button(lang.text("Rebase")).clicked() {
                    acts.push(Act::Rebase(e.proposal.id.clone()));
                }
                if ui.button(lang.text("Refuse")).clicked() {
                    acts.push(Act::Refuse(e.proposal.id.clone()));
                }
            });
        }
        _ => {}
    }
    context_line(app, ui, t, lang, &e.proposal.row.request_id);
}

fn focus_block(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, acts: &mut Vec<Act>) {
    let entries = app.ai.view.clone();
    match pick_focus(app, &entries) {
        Some(e) => focus_section(app, ui, t, lang, e, acts),
        None => {
            ui.add_space(8.0);
            ui.label(RichText::new(lang.text("No proposal yet. Select a passage and ask the assistant.")).color(t.text_soft));
        }
    }
}

fn sources(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, cites: &[Cite], acts: &mut Vec<Act>) {
    section(ui, lang.text("Cited sources"));
    for c in cites {
        let label = match c.kind {
            CiteKind::Bible => lang.text("Bible (canon)").to_string(),
            CiteKind::Note => lang.text("Note").to_string(),
            CiteKind::Script => match c.block_id.parse::<scriptcraft_doc::BlockId>().ok().and_then(|id| app.session.resolve(id)) {
                Some(pos) => {
                    let scene = app.session.script.scene_of(pos.para).map_or(0, |i| i + 1);
                    lang.format(
                        "Scene {n} · {line}",
                        &[("n", scene.to_string()), ("line", short(block_text(&app.session.script, &c.block_id).unwrap_or_default(), 30))],
                    )
                }
                None => lang.text("A passage that no longer exists").to_string(),
            },
        };
        ui.horizontal_wrapped(|ui| {
            let found = c.block_id.parse::<scriptcraft_doc::BlockId>().ok().and_then(|id| app.session.resolve(id));
            let clickable = c.kind != CiteKind::Bible && found.is_some();
            if ui.add_enabled(clickable, egui::Button::new(RichText::new(label).size(12.0)).small()).clicked() {
                acts.push(Act::Goto(c.block_id.clone()));
            }
            ui.label(RichText::new(format!("« {} »", short(&c.quote, 60))).size(11.5).italics().color(t.text_soft));
        });
    }
}

fn short(s: &str, n: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= n { one } else { format!("{}…", one.chars().take(n).collect::<String>()) }
}

fn context_line(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, request_id: &str) {
    let Some(a) = app.ai.audit().into_iter().find(|a| a.request_id == request_id) else { return };
    let text = lang.format(
        "Context sent: {bytes} bytes (about {tokens} tokens) · {provider} {model}",
        &[("bytes", a.bytes.to_string()), ("tokens", a.estimated_tokens.to_string()), ("provider", a.provider_id), ("model", a.model)],
    );
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.0).color(t.text_soft));
}

fn history(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, acts: &mut Vec<Act>) {
    if app.ai.view.is_empty() {
        return;
    }
    section(ui, lang.text("History"));
    let focus = app.ai.focus.clone();
    for e in app.ai.view.iter().rev().take(30) {
        let text = if e.proposal.row.kind == Kind::Rewrite { short(&e.proposal.row.replacement, 34) } else { short(&e.proposal.row.rationale, 34) };
        let label = format!("{} · {}", standing_label(lang, e.standing), text);
        if ui.selectable_label(focus.as_deref() == Some(e.proposal.id.as_str()), RichText::new(label).size(12.0)).clicked() {
            acts.push(Act::Focus(e.proposal.id.clone()));
        }
    }
    let _ = t;
}

fn when(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

fn result_text(lang: Language, r: &AuditResult) -> String {
    match r {
        AuditResult::Refused(why) => lang.format("Refused: {why}", &[("why", why.clone())]),
        AuditResult::Sent => lang.text("Sent").into(),
        AuditResult::Done { accepted, rejected } => {
            lang.format("{a} proposals, {r} rejected", &[("a", accepted.to_string()), ("r", rejected.to_string())])
        }
        AuditResult::Failed(why) => lang.format("Failed: {why}", &[("why", why.clone())]),
    }
}

fn journal(app: &ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language) {
    let entries: Vec<AuditEntry> = app.ai.audit();
    if entries.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(RichText::new(lang.format("Audit journal ({n})", &[("n", entries.len().to_string())])).size(12.0).strong())
        .id_salt("ai-journal")
        .show(ui, |ui| {
            for a in entries.iter().rev().take(20) {
                let text = format!("{} · {} · {} {} · {}", when(a.at), a.provider_id, a.bytes, lang.text("bytes"), result_text(lang, &a.result));
                ui.label(RichText::new(text).size(11.0).color(t.text_soft));
            }
        });
}
