//! The AI assistant in the window (SC-019c, ADR-005): settings, consent, requests, and proposals reviewed as a diff
//! in the page and listed in the Inspector.
//!
//! The assistant only proposes. A proposal changes the script through one command, `ai.proposal.accept`, which
//! is for the person at the keyboard and which only the Accept button runs. The window keeps nothing that a
//! project must carry: the settings and the consents live in the application's `config.toml`.

#[cfg(not(target_arch = "wasm32"))]
mod card;
#[cfg(not(target_arch = "wasm32"))]
mod dialogs;
#[cfg(not(target_arch = "wasm32"))]
mod menu;
#[cfg(not(target_arch = "wasm32"))]
mod pack;
#[cfg(not(target_arch = "wasm32"))]
mod panel;
#[cfg(not(target_arch = "wasm32"))]
pub mod proposals;
#[cfg(not(target_arch = "wasm32"))]
mod runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod settings;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::mpsc::Receiver;

    use egui::{Color32, Rect, Ui};
    use scriptcraft_engine::{CmdError, cmd::ai::is_stale};
    use serde_json::{Value, json};

    use super::proposals::{self, Anchor, Proposal, Standing};
    use super::runtime::{self, InFlight, Job, Runtime};
    use super::{card, dialogs as windows, menu, panel, settings};
    use crate::ScriptApp;

    /// One proposal with what the live script says about it.
    #[derive(Clone, Debug)]
    pub struct Entry {
        pub proposal: Proposal,
        pub anchor: Anchor,
        pub standing: Standing,
    }

    /// The request window.
    #[derive(Default)]
    pub struct Composer {
        pub analysis: bool,
        pub text: String,
        pub error: Option<String>,
        pub focus_pending: bool,
    }

    /// A request waiting for the author's consent: nothing has reached the provider.
    pub struct Consent {
        pub job: Job,
        pub missing: Vec<storycraft_ai::pack::Scope>,
        pub remember: bool,
    }

    /// A destructive action on the audit journal, waiting for the author's confirmation.
    pub enum EraseAsk {
        /// Texts older than `days`; `previous` is the retention setting to restore on cancel.
        Older {
            days: u32,
            previous: (crate::persist::Retention, u32),
            count: usize,
        },
        Texts {
            count: usize,
        },
        Journal {
            count: usize,
        },
    }

    /// What the assistant keeps between frames.
    #[derive(Default)]
    pub struct State {
        pub(crate) runtime: Option<Runtime>,
        pub(crate) inflight: Vec<InFlight>,
        pub(crate) composer: Option<Composer>,
        pub(crate) consent: Option<Consent>,
        pub(crate) settings_open: bool,
        /// The retention days being dragged: written to the settings only when the drag is released.
        pub(crate) retention_draft: Option<u32>,
        pub(crate) confirm_erase: Option<EraseAsk>,
        /// Highlight the text of accepted proposals in the page (★8). Off by default; never written to the file.
        pub(crate) provenance: bool,
        pub(crate) provider_status: settings::Status,
        detect_rx: Option<Receiver<settings::Status>>,
        pub(crate) view: Vec<Entry>,
        view_key: Option<(Option<std::path::PathBuf>, u64, u64, u64, u64, bool)>,
        pub(crate) view_gen: u64,
        pub(crate) rebased: BTreeMap<String, Anchor>,
        rebased_gen: u64,
        /// The variant each group shows, and the groups collapsed to a tab.
        pub(crate) shown: BTreeMap<String, usize>,
        pub(crate) collapsed: BTreeSet<String>,
        pub(crate) focus: Option<String>,
        pub(crate) marks: Vec<(usize, usize, usize)>,
        pub(crate) ctx: Option<egui::Context>,
        pub(crate) seq: u64,
        /// A provider that replaces the configured one (tests use the crate's simulated provider).
        #[cfg(feature = "test-hooks")]
        #[doc(hidden)]
        pub provider_override: Option<std::sync::Arc<dyn storycraft_ai::provider::AiProvider>>,
        /// Seconds added to the clock that picks the budget day.
        #[cfg(feature = "test-hooks")]
        #[doc(hidden)]
        pub day_shift_secs: i64,
    }

    impl State {
        /// The proposals on screen, oldest first.
        #[doc(hidden)]
        pub fn entries(&self) -> &[Entry] {
            &self.view
        }

        /// The ranges the provenance view highlights: `(paragraph, start, end)`.
        pub fn provenance_marks(&self) -> &[(usize, usize, usize)] {
            &self.marks
        }

        pub fn provenance_on(&self) -> bool {
            self.provenance
        }

        pub fn in_flight(&self) -> usize {
            self.inflight.len()
        }

        pub fn consent_pending(&self) -> bool {
            self.consent.is_some()
        }

        pub fn ceiling(&self) -> Option<storycraft_ai::settings::AiCeiling> {
            self.runtime.as_ref().map(|r| r.ceiling)
        }

        /// The proposal the Inspector shows.
        #[cfg(feature = "test-hooks")]
        #[doc(hidden)]
        pub fn focused(&self) -> Option<&str> {
            self.focus.as_deref()
        }

        /// Replaces the budget of the open project's gateway.
        #[cfg(feature = "test-hooks")]
        #[doc(hidden)]
        pub fn set_budget(&self, budget: storycraft_ai::budget::Budget) {
            if let Some(rt) = &self.runtime {
                rt.gateway.set_budget(Some(budget));
            }
        }

        /// The audit journal of the open project, oldest first.
        pub fn audit(&self) -> Vec<storycraft_ai::audit::AuditEntry> {
            self.runtime.as_ref().map(|r| r.gateway.audit_snapshot()).unwrap_or_default()
        }
    }

    /// What a click on a proposal asks for.
    pub enum Act {
        Accept(String),
        Refuse(String),
        Next(String),
        Rebase(String),
        Focus(String),
        /// Put the caret on a block: a cited source.
        Goto(String),
        Collapse(String),
        Cancel(String),
        Ask,
        Settings,
    }

    /// Pending proposals the Inspector tab counts.
    pub fn badge(app: &ScriptApp) -> usize {
        app.ai.view.iter().filter(|e| e.standing == Standing::Pending).count()
    }

    fn effective(app: &ScriptApp, p: &Proposal) -> Anchor {
        app.ai.rebased.get(&p.id).cloned().unwrap_or_else(|| p.recorded_anchor())
    }

    fn refresh_view(app: &mut ScriptApp) {
        let epoch = app.session.project.as_ref().map_or(0, |l| l.side_epoch());
        let key = (app.session.project_root(), epoch, app.ai.view_gen, app.session.revision(), app.ai.rebased_gen, app.ai.provenance);
        if app.ai.view_key.as_ref() == Some(&key) {
            return;
        }
        let all = proposals::load(&app.session);
        app.ai.view = all
            .into_iter()
            .map(|proposal| {
                let anchor = effective(app, &proposal);
                let standing = proposals::standing(&proposal, &app.session.script, &anchor);
                Entry { proposal, anchor, standing }
            })
            .collect();
        let decided: Vec<Proposal> = app.ai.view.iter().map(|e| e.proposal.clone()).collect();
        app.ai.marks = if app.ai.provenance { proposals::accepted_marks(&app.session.script, &decided) } else { Vec::new() };
        app.ai.view_key = Some(key);
    }

    /// Per frame, before the panels: the project's assistant, answers, caches.
    pub fn tick(app: &mut ScriptApp, ctx: &egui::Context) {
        if app.ai.ctx.is_none() {
            app.ai.ctx = Some(ctx.clone());
        }
        runtime::ensure(app);
        runtime::apply_retention(app, false);
        runtime::poll(app);
        if let Some(rx) = &app.ai.detect_rx
            && let Ok(status) = rx.try_recv()
        {
            app.ai.provider_status = status;
            app.ai.detect_rx = None;
        }
        refresh_view(app);
    }

    pub fn after_command(app: &mut ScriptApp, id: &str) {
        if id == "ai.ceiling.set" {
            runtime::refresh_ceiling(app);
        }
    }

    /// Starts probing the CLI (`--version`, `--help`); the answer shows in the settings.
    pub(crate) fn probe(app: &mut ScriptApp) {
        if !settings::built_with_claude_cli() {
            app.ai.provider_status = settings::Status::NotBuilt;
            return;
        }
        app.ai.provider_status = settings::Status::Unknown;
        app.ai.detect_rx = Some(settings::detect_in_background(app.prefs.ai.clone()));
    }

    /// The `ui.ai.*` commands: they open windows and toggle a view; none sends, applies or changes a setting.
    pub fn command(app: &mut ScriptApp, id: &str, p: &Value) -> Result<Value, CmdError> {
        match id {
            "ui.ai.ask" => app.ai.composer = Some(Default::default()),
            "ui.ai.settings" => {
                app.ai.settings_open = p.get("open").and_then(Value::as_bool).unwrap_or(!app.ai.settings_open);
                if app.ai.settings_open {
                    probe(app);
                }
            }
            "ui.ai.cancel" => runtime::cancel_all(app),
            "ui.ai.provenance" => app.ai.provenance = p.get("on").and_then(Value::as_bool).unwrap_or(!app.ai.provenance),
            other => return Err(CmdError::Unknown(other.to_string())),
        }
        Ok(json!({"provenance": app.ai.provenance, "inFlight": app.ai.inflight.len()}))
    }

    /// Sends a request from the composer, or asks for consent first.
    pub(crate) fn submit(app: &mut ScriptApp, analysis: bool, instruction: &str) -> Result<(), String> {
        let task = if analysis { storycraft_ai::provider::TaskKind::Analysis } else { storycraft_ai::provider::TaskKind::Rewrite };
        let job = runtime::prepare(app, task, instruction)?;
        let missing = runtime::missing_consent(app, &job);
        if missing.is_empty() {
            runtime::start(app, job);
        } else {
            app.ai.consent = Some(Consent { job, missing, remember: true });
        }
        Ok(())
    }

    fn accept(app: &mut ScriptApp, id: &str) {
        let lang = app.prefs.appearance.language;
        let Some(e) = app.ai.view.iter().find(|e| e.proposal.id == id).cloned() else { return };
        let r = &e.proposal.row;
        let params = json!({
            "proposalId": id, "blockId": r.block_id, "blockHash": e.anchor.block_hash, "start": e.anchor.start, "end": e.anchor.end,
            "expected": r.expected, "replacement": r.replacement, "rebased": e.anchor.rebased,
        });
        match app.execute("ai.proposal.accept", params) {
            Ok(_) => {
                app.ai.rebased.remove(id);
                app.ai.view_gen += 1;
                app.set_status(lang.text("Proposal accepted. Undo brings the previous text back."));
            }
            Err(e) if is_stale(&e) => {
                app.set_status(lang.text("The passage changed since the request: the proposal is stale. Rebase it from the AI tab."))
            }
            Err(_) => {}
        }
    }

    /// Runs what a click asked for. Accept and Refuse go through the engine's human-only commands.
    pub(crate) fn apply(app: &mut ScriptApp, act: Act) {
        match act {
            Act::Accept(id) => accept(app, &id),
            Act::Refuse(id) => {
                if app.execute("ai.proposal.refuse", json!({"proposalId": id})).is_ok() {
                    app.ai.rebased.remove(&id);
                    app.ai.view_gen += 1;
                }
            }
            Act::Next(group) => {
                *app.ai.shown.entry(group.clone()).or_insert(0) += 1;
                let all = app.ai.view.clone();
                if let Some((_, members)) = card::groups(&all).into_iter().find(|(g, _)| *g == group) {
                    app.ai.focus = Some(card::shown(app, &group, &members).1.proposal.id.clone());
                }
            }
            Act::Rebase(id) => {
                let found = app.ai.view.iter().find(|e| e.proposal.id == id).and_then(|e| proposals::rebase(&e.proposal, &app.session.script));
                let lang = app.prefs.appearance.language;
                match found {
                    Some(anchor) => {
                        app.ai.rebased.insert(id.clone(), anchor);
                        app.ai.rebased_gen += 1;
                        app.ai.focus = Some(id);
                        app.set_status(lang.text("Relocated. Check the diff in the page, then accept."));
                    }
                    None => app.set_status(lang.text("The passage cannot be found again, or occurs more than once: nothing was relocated.")),
                }
            }
            Act::Focus(id) => {
                if let Some(e) = app.ai.view.iter().find(|e| e.proposal.id == id)
                    && let Ok(bid) = e.proposal.row.block_id.parse::<scriptcraft_doc::BlockId>()
                    && let Some(pos) = app.session.resolve(bid)
                {
                    app.run("caret.set", json!({"para": pos.para, "off": 0}));
                    app.canvas.scroll_to_caret = true;
                }
                app.ai.focus = Some(id);
            }
            Act::Goto(block) => {
                if let Ok(bid) = block.parse::<scriptcraft_doc::BlockId>()
                    && let Some(pos) = app.session.resolve(bid)
                {
                    app.run("caret.set", json!({"para": pos.para, "off": 0}));
                    app.canvas.scroll_to_caret = true;
                }
            }
            Act::Collapse(group) => {
                if !app.ai.collapsed.remove(&group) {
                    app.ai.collapsed.insert(group);
                }
            }
            Act::Cancel(request) => {
                if let Some(f) = app.ai.inflight.iter().find(|f| f.request_id == request) {
                    f.cancel.cancel();
                }
            }
            Act::Ask => app.ai.composer = Some(Default::default()),
            Act::Settings => {
                app.ai.settings_open = true;
                probe(app);
            }
        }
    }

    /// The windows of the assistant: request, consent, settings.
    pub fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
        windows::show(app, ctx);
    }

    /// The Inspector's AI tab.
    pub fn inspector_tab(app: &mut ScriptApp, ui: &mut Ui) {
        panel::show(app, ui);
    }

    /// Cards under the lines of the page that have a proposal.
    pub fn paint_cards(app: &mut ScriptApp, ui: &mut Ui, layout: &scriptcraft_layout::Layout, rects: &[Rect]) {
        card::paint_cards(app, ui, layout, rects);
    }

    /// The provenance highlight behind the text of accepted proposals (off unless the view is on).
    pub fn paint_provenance(app: &ScriptApp, p: &egui::Painter, line: &scriptcraft_layout::Line, pr: Rect, z: f32) {
        let Some(para) = line.para else { return };
        let col = |off: usize| line.text.get(..off.clamp(line.start, line.end) - line.start).map_or(0, |t| t.chars().count());
        for &(_, a, b) in app.ai.marks.iter().filter(|m| m.0 == para && m.2 > line.start && m.1 < line.end) {
            let (x0, x1) = (line.x + col(a) as f32 * scriptcraft_geom::CHAR_W, line.x + col(b) as f32 * scriptcraft_geom::CHAR_W);
            let r = Rect::from_min_max(pr.min + egui::vec2(x0 * z, line.y * z), pr.min + egui::vec2(x1 * z, (line.y + scriptcraft_geom::LINE_H) * z));
            p.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(0x58, 0x60, 0xe0, 46));
        }
    }

    pub fn tools_menu(app: &mut ScriptApp, ui: &mut Ui) {
        menu::tools(app, ui);
    }

    pub fn view_menu(app: &mut ScriptApp, ui: &mut Ui) {
        menu::view(app, ui);
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::*;

/// The browser build has no project package, so no assistant: the same entry points, doing nothing.
#[cfg(target_arch = "wasm32")]
mod web {
    use egui::{Rect, Ui};
    use scriptcraft_engine::CmdError;
    use serde_json::Value;

    use crate::ScriptApp;

    #[derive(Default)]
    pub struct State;

    pub fn badge(_app: &ScriptApp) -> usize {
        0
    }
    pub fn tick(_app: &mut ScriptApp, _ctx: &egui::Context) {}
    pub fn after_command(_app: &mut ScriptApp, _id: &str) {}
    pub fn command(_app: &mut ScriptApp, id: &str, _p: &Value) -> Result<Value, CmdError> {
        Err(CmdError::Unknown(id.to_string()))
    }
    pub fn dialogs(_app: &mut ScriptApp, _ctx: &egui::Context) {}
    pub fn inspector_tab(app: &mut ScriptApp, ui: &mut Ui) {
        let lang = app.prefs.appearance.language;
        ui.label(lang.text("The assistant needs a project, and the browser build has none."));
    }
    pub fn paint_cards(_app: &mut ScriptApp, _ui: &mut Ui, _layout: &scriptcraft_layout::Layout, _rects: &[Rect]) {}
    pub fn paint_provenance(_app: &ScriptApp, _p: &egui::Painter, _line: &scriptcraft_layout::Line, _pr: Rect, _z: f32) {}
    pub fn tools_menu(_app: &mut ScriptApp, _ui: &mut Ui) {}
    pub fn view_menu(_app: &mut ScriptApp, _ui: &mut Ui) {}
}
