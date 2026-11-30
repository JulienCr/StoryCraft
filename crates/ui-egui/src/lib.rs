//! ScriptCraft's egui front end: a Final Draft-style window with a menu bar, a toolbar with the
//! element picker, a scene navigator, the page view, index cards, reports and a status bar.
//!
//! The UI is thin: every action goes through [`ScriptApp::execute`], which runs `ui.*` commands
//! here and everything else through the engine's command registry.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod ai_ui;
#[cfg(not(target_arch = "wasm32"))]
pub mod annotation_media;
pub mod annotation_ui;
pub mod annotations;
pub mod beatboard;
pub mod bible_ui;
pub mod bookmarks;
mod canvas;
pub mod cards;
mod chrome;
pub mod collab_ui;
pub mod control;
pub mod drafts;
pub mod export_ui;
pub mod focus;
pub mod fountain_dialogs;
mod fuzzy;
pub mod i18n;
pub mod icons;
pub mod import_ui;
pub mod links_ui;
pub mod outline;
pub mod palette;
pub mod persist;
pub mod printing;
pub mod production;
pub mod project_ui;
pub mod reorder;
mod report_text;
mod reports;
pub mod restore_ui;
pub mod save_report;
pub mod scene_sheet;
pub mod sections_ui;
pub mod shell;
pub mod speech;
pub mod split;
pub mod storymap;
pub mod theatre_ui;
pub mod theme;
pub mod versions_ui;

use std::sync::mpsc::Receiver;

use scriptcraft_engine::{CmdError, Session};
use serde_json::{Value, json};

pub use control::ControlRequest;

/// Files without a file system (the browser): the host opens a picker and delivers the chosen
/// file to [`ScriptApp::inbox`], and saves by handing bytes to the user (a download).
pub trait FileHost {
    /// Ask the user for a script file; deliver `(name, bytes)` to the inbox when chosen.
    fn open(&self, inbox: Inbox);
    /// Give the user a file.
    fn save(&self, name: &str, bytes: Vec<u8>);
}

/// Files that arrived asynchronously: `(name, bytes)`.
pub type Inbox = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;

/// The main view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Page,
    Cards,
    Reports,
    /// Acts, sequences and sections with their scenes.
    Outline,
    /// Free canvas of beat cards.
    BeatBoard,
}

impl View {
    pub fn id(self) -> &'static str {
        match self {
            View::Page => "page",
            View::Cards => "cards",
            View::Reports => "reports",
            View::Outline => "outline",
            View::BeatBoard => "beats",
        }
    }
    pub fn parse(s: &str) -> Option<View> {
        match s.trim() {
            "page" => Some(View::Page),
            "cards" => Some(View::Cards),
            "reports" => Some(View::Reports),
            "beats" | "beatBoard" => Some(View::BeatBoard),
            "outline" => Some(View::Outline),
            _ => None,
        }
    }
}

/// UI-only commands (`ui.*`): id, label, menu location, shortcut.
pub const UI_COMMANDS: &[(&str, &str, &str, &str)] = &[
    ("ui.language", "Language", "View", ""),
    ("ui.palette", "Command Palette…", "View", "Mod+K"),
    ("ui.view.page", "Page View", "View", "Mod+Alt+1"),
    ("ui.view.cards", "Index Cards", "View", "Mod+Alt+2"),
    ("ui.view.reports", "Reports", "View", "Mod+Alt+3"),
    ("ui.view.outline", "Outline", "View", "Mod+Alt+5"),
    ("ui.toggleStoryMap", "Story Map", "View", "Mod+Alt+M"),
    ("ui.theatre.ribbon", "Act and Scene Ribbon", "View", ""),
    ("ui.theatre.cast", "Cast Column", "View", ""),
    ("ui.theatre.stage", "Who Is on Stage?", "View", ""),
    ("ui.toggleNavigator", "Navigator", "View", "Mod+Alt+N"),
    ("ui.toggleInspector", "Inspector", "View", "Mod+Alt+I"),
    ("ui.distractionFree", "Distraction-Free Mode", "View", "Mod+Alt+F"),
    ("ui.mode", "Workspace", "View", ""),
    ("ui.theme.toggle", "Dark Mode", "View", "Mod+Alt+D"),
    ("ui.theme.dark", "Dark Theme", "View", ""),
    ("ui.theme.light", "Light Theme", "View", ""),
    ("ui.zoomIn", "Zoom In", "View", "Mod+="),
    ("ui.zoomOut", "Zoom Out", "View", "Mod+-"),
    ("ui.zoomReset", "Actual Size", "View", "Mod+0"),
    ("ui.zoomFit", "Fit Page Width", "View", "Mod+9"),
    ("ui.view.speed", "Speed View", "View", "Mod+Alt+4"),
    ("ui.view.beats", "Beat Board", "View", "Mod+Alt+6"),
    ("ui.split", "Split Screen", "View", "Mod+Alt+S"),
    ("ui.splitView", "View in Pane", "View", ""),
    ("ui.focusPane", "Focus Pane", "View", ""),
    ("ui.editBeat", "Edit Beat…", "View", ""),
    ("ui.bookmarks", "Show Bookmarks", "Edit", ""),
    ("ui.find", "Find…", "Edit", "Mod+F"),
    ("ui.toggleSpelling", "Check Spelling as You Type", "Tools", ""),
    ("ui.spellDefault", "Default Spelling Language", "Tools", ""),
    ("ui.toggleEnterPicker", "Element List on Enter in an Empty Paragraph", "Format", ""),
    ("ui.titlePage", "Title Page…", "Document", ""),
    ("ui.pageSetup", "Page Setup…", "Document", ""),
    ("ui.revisions", "Revisions…", "Document", ""),
    ("ui.elementSettings", "Element Settings…", "Format", ""),
    ("ui.open", "Open…", "File", "Mod+O"),
    ("ui.import", "Import…", "File", ""),
    ("ui.openProject", "Open Project…", "File", ""),
    ("ui.createProject", "Create Enriched Project…", "File", ""),
    ("ui.closeProject", "Close Project", "File", ""),
    ("ui.restoreBackup", "Restore a Project Backup…", "File", ""),
    ("ui.save", "Save", "File", "Mod+S"),
    ("ui.saveAs", "Save As…", "File", "Mod+Shift+S"),
    ("ui.print", "Print…", "File", "Mod+P"),
    ("ui.printNow", "Print Now", "File", ""),
    ("ui.exportPdf", "Export PDF…", "File", ""),
    ("ui.exportFdx", "Export Final Draft (FDX)…", "File", ""),
    ("ui.exportFountain", "Export Fountain…", "File", ""),
    ("ui.about", "About StoryCraft", "Help", ""),
    ("ui.quit", "Quit StoryCraft", "File", "Mod+Q"),
    ("ui.openRecent", "Open Recent", "File", ""),
    ("ui.clearRecent", "Clear Recent Files", "File", ""),
    ("ui.notes", "Show Script Notes", "Tools", ""),
    ("ui.addNote", "Add Script Note…", "Tools", ""),
    ("ui.alternates", "Alternate Lines…", "Tools", ""),
    ("ui.toggleTags", "Highlight Tagged Items", "Tools", ""),
    ("ui.breakdown", "Breakdown Report", "Tools", ""),
    ("ui.exportBreakdown", "Export Breakdown (CSV)…", "Tools", ""),
    ("ui.collaborate", "Collaborate…", "File", ""),
    ("ui.readAloud", "Read Aloud…", "Tools", ""),
    ("ui.dictation", "Dictation…", "Tools", ""),
    ("ui.trackChanges", "Show Changes…", "Tools › Track Changes", ""),
    ("ui.compare", "Compare with Draft…", "Tools", ""),
    ("ui.compareWindow", "Compare Drafts Window", "Tools", ""),
    ("ui.versions", "Versions", "View", ""),
    ("ui.ai.ask", "Ask the Assistant…", "Tools", ""),
    ("ui.ai.settings", "AI Settings…", "Tools", ""),
    ("ui.ai.cancel", "Cancel AI Request", "Tools", ""),
    ("ui.ai.provenance", "Show AI-Written Text", "View", ""),
];

/// The application state.
pub struct ScriptApp {
    pub session: Session,
    pub view: View,
    pub dark: bool,
    pub navigator: bool,
    /// Which navigator tab: 0 scenes, 1 characters, 2 notes, 3 bookmarks.
    pub nav_tab: usize,
    /// The Inspector on the right is shown.
    pub inspector: bool,
    /// Which inspector tab: 0 scene, 1 character, 2 notes, 3 AI.
    pub inspector_tab: usize,
    /// What the Navigator's search box holds; it narrows the Scenes tab and switches its drag off.
    pub nav_search: String,
    /// The Inspector's synopsis being typed: (scene id, text). One `scene.setSummary` runs when editing ends.
    pub(crate) summary_draft: Option<(String, String)>,
    /// Bible or Rehearsal: a placeholder screen replaces the views until another view is chosen.
    pub placeholder: Option<shell::Mode>,
    /// Split screen: the second pane and which pane has focus.
    pub split: split::Split,
    /// The beat board's pan, zoom, selection and Beat window.
    pub board: beatboard::BoardState,
    /// A bookmark being renamed in the navigator: (paragraph, new name).
    pub bookmark_edit: Option<(usize, String)>,
    /// The script note being written or edited.
    pub note_editor: Option<annotations::NoteEditor>,
    /// The Alternate Lines window is open.
    pub alt_window: bool,
    /// Highlight production-tagged items on the page.
    pub show_tags: bool,
    /// Show the story map strip at the bottom of the window.
    pub story_map: bool,
    /// The custom category field of the Tag Selection As menu.
    pub custom_category: String,
    pub canvas: canvas::CanvasState,
    pub find: Option<FindBar>,
    pub title_dialog: bool,
    pub element_dialog: bool,
    /// Page Setup, Print and Revisions dialogs.
    pub production: production::Dialogs,
    /// The Collaborate window (real-time collaboration).
    pub collab: collab_ui::CollabDialog,
    /// Track Changes and Compare Drafts windows.
    pub drafts: drafts::DraftsUi,
    /// What the Plan board's filter holds; a narrowed board does not rearrange.
    pub board_filter: cards::Filter,
    /// The offer to turn `##` sections into scenes.
    pub sections_offer: sections_ui::State,
    /// Screen rectangles of the index cards last drawn (for demos and agents).
    pub card_rects: Vec<egui::Rect>,
    /// The tags field of an index card's menu: (scene id, text).
    pub tag_edit: Option<(String, String)>,
    pub about: bool,
    /// Native file dialogs are allowed (off in tests and headless screenshots).
    pub dialogs: bool,
    /// Ask before closing with unsaved changes.
    pub confirm_close: bool,
    pub quit_requested: bool,
    /// Quit was chosen (menu, Mod+Q, control channel): the host asks the window to close, which
    /// goes through [`ScriptApp::close_requested`] like the close button.
    pub close_wanted: bool,
    /// Underline misspelled words.
    pub spelling: bool,
    /// Enter in an empty paragraph shows the element list (otherwise it changes the element).
    pub enter_picker: bool,
    /// The data folder (recovery, backups, user dictionary); `None` in tests and when isolated.
    pub state_dir: Option<std::path::PathBuf>,
    /// Where settings and data live and which rule chose them (craft-settings folder rules).
    pub folders: Option<scriptcraft_control_key::Folders>,
    /// Settings kept between runs (theme, zoom, spelling, recent files, autosave, backups).
    pub prefs: persist::Prefs,
    /// The `config.toml` store (craft-settings); saves during use. Not on the web yet.
    #[cfg(not(target_arch = "wasm32"))]
    settings: Option<craft_settings::SettingsStore<persist::Prefs>>,
    /// An autosaved script found at start-up, offered for recovery.
    pub recovery_offer: Option<persist::Recovery>,
    /// The folder the offered recovery copy came from (the data folder, or the legacy folder).
    pub recovery_dir: Option<std::path::PathBuf>,
    /// Where files are opened from and saved to when there is no file system (the web build).
    pub host: Option<Box<dyn FileHost>>,
    /// Files delivered by the host or dropped on the window.
    pub inbox: Inbox,
    /// Text to speech (and speech to text) from the host: system voices natively, the browser's
    /// speech synthesis on the web; `None` in tests and headless runs.
    pub speaker: Option<Box<dyn speech::SpeechHost>>,
    /// Printing from the host: CUPS or the Windows print action natively, the browser's print
    /// window on the web; `None` in tests and headless runs (File › Print then writes a PDF).
    pub printer: Option<Box<dyn printing::PrintHost>>,
    /// Read Aloud: the window and what is being read.
    pub read_aloud: speech::ReadAloud,
    /// The Dictation window.
    pub dictation: speech::Dictation,
    /// Buttons of the open modal dialog this frame (label, screen rect), for `ui.inspect`.
    pub dialog_buttons: Vec<(String, egui::Rect)>,
    /// An open/new waiting for the user to save or discard unsaved changes.
    pub confirm_replace: Option<(String, Value)>,
    /// The lossless Fountain dialogs: encoding, losses, external change, native data.
    pub fountain: fountain_dialogs::State,
    /// The export windows (SC-017c).
    pub export_ui: export_ui::State,
    /// The notice shown before a converted file replaces the script (SC-017c).
    pub import_ui: import_ui::State,
    /// What the author answered "later" or "keep it" to in the project dialogs.
    pub project_ui: project_ui::State,
    /// The window that restores the project database from a backup (issue #170).
    pub restore_ui: restore_ui::State,
    /// The Ctrl+K command palette.
    pub palette: palette::Palette,
    /// Every `(command, params)` that [`ScriptApp::run`] received, when a test turns recording on.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub run_log: Option<Vec<(String, Value)>>,
    /// The links-to-check window (SC-005b).
    pub links_ui: links_ui::State,
    /// The notes of the project: list, editor, margin markers (SC-015b).
    pub annotation_ui: annotation_ui::State,
    /// The theatre views of a play (SC-012c).
    pub theatre_ui: theatre_ui::State,
    /// The story bible screens (SC-013b).
    pub bible_ui: bible_ui::State,
    /// The scene sheet of the Inspector (SC-014).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) scene_sheet: scene_sheet::State,
    /// The AI assistant (SC-019c).
    pub ai: ai_ui::State,
    /// The versions panel and the comparison (SC-034b).
    pub versions_ui: versions_ui::State,
    /// When the script was last autosaved (seconds of UI time).
    last_autosave: f64,
    /// Status-bar message and when it was set (seconds since start).
    status: Option<(String, f64)>,
    control: Option<Receiver<ControlRequest>>,
    /// Synthetic input from the control channel, fed in by `raw_input_hook`.
    pub synthetic: Vec<egui::Event>,
    pending_shots: Vec<(Option<String>, std::sync::mpsc::Sender<Value>)>,
    fonts_installed: bool,
    /// Frames since the fonts were installed (they take effect on the next frame).
    fonts_frames: u8,
    sent_title: String,
}

/// The find/replace bar.
#[derive(Default, Clone)]
pub struct FindBar {
    pub find: String,
    pub replace: String,
    pub match_case: bool,
    pub focus: bool,
}

#[cfg(not(target_arch = "wasm32"))]
const MIGRATION_COPIED: &str = "Your ScriptCraft settings and data were copied to StoryCraft. The ScriptCraft folder was left untouched.";
#[cfg(not(target_arch = "wasm32"))]
const MIGRATION_FAILED: &str = "Could not copy your ScriptCraft folder ({e}). It is used as it is for this session.";

impl ScriptApp {
    // The browser build has unit-struct states here that the desktop build fills with fields.
    #[cfg_attr(target_arch = "wasm32", allow(clippy::default_constructed_unit_structs))]
    pub fn new(session: Session) -> Self {
        ScriptApp {
            session,
            view: View::Page,
            dark: false,
            navigator: true,
            nav_tab: 0,
            inspector: true,
            inspector_tab: 0,
            nav_search: String::new(),
            summary_draft: None,
            placeholder: None,
            split: split::Split::default(),
            board: beatboard::BoardState::default(),
            bookmark_edit: None,
            note_editor: None,
            alt_window: false,
            show_tags: false,
            story_map: false,
            custom_category: String::new(),
            canvas: canvas::CanvasState::default(),
            find: None,
            title_dialog: false,
            element_dialog: false,
            production: production::Dialogs::default(),
            collab: collab_ui::CollabDialog::default(),
            drafts: drafts::DraftsUi::default(),
            board_filter: cards::Filter::default(),
            sections_offer: sections_ui::State::default(),
            card_rects: Vec::new(),
            tag_edit: None,
            about: false,
            dialogs: true,
            confirm_close: false,
            quit_requested: false,
            close_wanted: false,
            spelling: true,
            enter_picker: true,
            state_dir: None,
            folders: None,
            // Headless and browser runs keep the catalogue keys; a saved profile decides for the desktop app.
            prefs: persist::Prefs {
                appearance: persist::Appearance { language: i18n::Language::English, ..Default::default() },
                ..Default::default()
            },
            #[cfg(not(target_arch = "wasm32"))]
            settings: None,
            recovery_offer: None,
            recovery_dir: None,
            last_autosave: 0.0,
            confirm_replace: None,
            fountain: fountain_dialogs::State::default(),
            export_ui: export_ui::State::default(),
            import_ui: import_ui::State::default(),
            project_ui: project_ui::State::default(),
            restore_ui: restore_ui::State::default(),
            palette: palette::Palette::default(),
            #[cfg(feature = "test-hooks")]
            run_log: None,
            links_ui: links_ui::State::default(),
            annotation_ui: annotation_ui::State::default(),
            theatre_ui: theatre_ui::State::default(),
            bible_ui: bible_ui::State::default(),
            scene_sheet: scene_sheet::State::default(),
            ai: ai_ui::State::default(),
            versions_ui: versions_ui::State::default(),
            dialog_buttons: Vec::new(),
            host: None,
            inbox: Inbox::default(),
            speaker: None,
            printer: None,
            read_aloud: speech::ReadAloud::default(),
            dictation: speech::Dictation::default(),
            status: None,
            control: None,
            synthetic: Vec::new(),
            pending_shots: Vec::new(),
            fonts_installed: false,
            fonts_frames: 0,
            sent_title: String::new(),
        }
    }

    /// Use ScriptCraft's folders (see [`scriptcraft_control_key::folders`]): open the settings
    /// store (`config.toml`, importing the old `prefs.json` once), load the user dictionary and
    /// offer an autosaved script left by a run that did not end cleanly. Data left in the legacy
    /// folder by ScriptCraft 0.2 is still found.
    pub fn with_folders(mut self, f: scriptcraft_control_key::Folders) -> Self {
        self.use_folders(f);
        self
    }

    /// [`ScriptApp::with_folders`] on an app that is already running.
    pub fn use_folders(&mut self, f: scriptcraft_control_key::Folders) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (store, report) = persist::open_settings(&f);
            if let Some(msg) = persist::load_problems(&report) {
                self.set_status(msg);
            }
            self.apply_prefs(store.get().clone().sanitized());
            self.settings = Some(store);
            let lang = self.prefs.appearance.language;
            match &f.migration {
                scriptcraft_control_key::Migration::None => {}
                scriptcraft_control_key::Migration::Copied => self.set_status(lang.text(MIGRATION_COPIED)),
                scriptcraft_control_key::Migration::Failed(e) => self.set_status(lang.format(MIGRATION_FAILED, &[("e", e.clone())])),
            }
        }
        if let Some(dir) = f.data.clone() {
            let mut words = persist::load_words(&dir);
            if words.is_empty()
                && let Some(old) = &f.legacy
            {
                words = persist::load_words(old);
            }
            self.session.user_words = words;
            let found = persist::read_recovery(&dir)
                .map(|r| (r, dir.clone()))
                .or_else(|| f.legacy.as_ref().and_then(|old| persist::read_recovery(old).map(|r| (r, old.clone()))));
            if let Some((r, from)) = found {
                self.recovery_offer = Some(r);
                self.recovery_dir = Some(from);
            }
            self.session.pristine_dir = Some(dir.join("pristine"));
            self.session.autosave_dir = Some(dir.clone());
            self.state_dir = Some(dir);
        }
        self.folders = Some(f);
    }

    /// Show what opening `path` before the window existed left to say: an encoding to choose, or
    /// warnings about the file.
    pub fn resume_open(&mut self, path: &str) {
        fountain_dialogs::capture(self, "file.open", &json!({"path": path}));
        fountain_dialogs::after_open(self);
    }

    /// Keep settings and data in one folder (tests, demos).
    pub fn with_state_dir(self, dir: std::path::PathBuf) -> Self {
        self.with_folders(scriptcraft_control_key::Folders {
            config: Some(dir.clone()),
            data: Some(dir),
            rule: "override".into(),
            legacy: None,
            ..Default::default()
        })
    }

    /// Show loaded settings.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn apply_prefs(&mut self, p: persist::Prefs) {
        match p.appearance.theme {
            persist::Theme::Dark => self.dark = true,
            persist::Theme::Light => self.dark = false,
            persist::Theme::System => {}
        }
        self.canvas.zoom = p.appearance.zoom as f32;
        self.spelling = p.editing.spelling;
        self.enter_picker = p.editing.element_list_on_enter;
        self.navigator = p.layout.navigator_open;
        self.inspector = p.layout.inspector_open;
        self.nav_tab = usize::from(p.layout.navigator_tab);
        self.inspector_tab = usize::from(p.layout.inspector_tab);
        self.prefs = p;
    }

    /// Copy the window's current choices into `prefs` and hand them to the store, which saves
    /// them half a second later (only when something changed).
    fn sync_prefs(&mut self) {
        self.prefs.appearance.zoom = (f64::from(self.canvas.zoom) * 100.0).round() / 100.0;
        self.prefs.editing.spelling = self.spelling;
        self.prefs.editing.element_list_on_enter = self.enter_picker;
        let layout = &mut self.prefs.layout;
        layout.navigator_open = self.navigator;
        layout.inspector_open = self.inspector;
        layout.navigator_tab = u8::try_from(self.nav_tab.min(3)).unwrap_or(0);
        layout.inspector_tab = u8::try_from(self.inspector_tab.min(3)).unwrap_or(0);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = self.settings.as_mut()
            && store.get() != &self.prefs
        {
            let p = self.prefs.clone();
            store.update(move |s| *s = p);
        }
    }

    /// Save settings now (exit, termination).
    fn flush_prefs(&mut self) {
        self.sync_prefs();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = self.settings.as_mut()
            && let Err(e) = store.flush()
        {
            eprintln!("storycraft: settings not saved: {e}");
        }
    }

    /// Per frame: let the store save pending changes and wake the window when it needs to.
    #[cfg(not(target_arch = "wasm32"))]
    fn tick_prefs(&mut self, ctx: &egui::Context) {
        self.sync_prefs();
        let Some(store) = self.settings.as_mut() else { return };
        let now = std::time::Instant::now();
        let r = store.tick(now);
        if let craft_settings::SaveStatus::Failed(e) = r.status {
            self.status = Some((self.prefs.appearance.language.format("Settings not saved, retrying: {e}", &[("e", (e).to_string())]), 0.0));
        }
        if let Some(d) = r.next_deadline {
            ctx.request_repaint_after(d.saturating_duration_since(now));
        }
    }

    /// Where settings live, for the About box and `ui.inspect`.
    pub fn settings_location(&self) -> Value {
        #[cfg(not(target_arch = "wasm32"))]
        let (file, persistent, read_only) =
            self.settings.as_ref().map_or((None, false, false), |s| (s.path().map(|p| p.display().to_string()), s.is_persistent(), s.is_read_only()));
        #[cfg(target_arch = "wasm32")]
        let (file, persistent, read_only): (Option<String>, bool, bool) = (None, false, false);
        json!({
            "file": file,
            "persistent": persistent,
            "readOnly": read_only,
            "rule": self.folders.as_ref().map(|f| f.rule.clone()),
            "data": self.state_dir.as_ref().map(|d| d.display().to_string()),
        })
    }

    /// Write settings (the app calls this on exit). A script with no unsaved changes, or one
    /// the user chose not to save, leaves no recovery file behind.
    pub fn on_exit(&mut self) {
        self.flush_drafts();
        self.flush_prefs();
        printing::cleanup(self);
        // "Don't save" gives the unsaved changes up: the project's autosave goes with them.
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(why) = self.session.close_project(self.quit_requested && self.session.dirty) {
            eprintln!("storycraft: {why}");
        }
        if !self.session.dirty || self.quit_requested {
            self.clear_recovery();
        }
    }

    /// Remove the recovery copy (and one left in the legacy folder that was offered).
    pub fn clear_recovery(&mut self) {
        if let Some(dir) = &self.state_dir {
            persist::clear_recovery(dir);
        }
        if let Some(dir) = self.recovery_dir.take() {
            persist::clear_recovery(&dir);
        }
    }

    /// The process is being terminated: keep unsaved changes as a recovery copy (offered at the
    /// next start) and save settings. Unlike [`ScriptApp::on_exit`] it never clears recovery.
    pub fn emergency_save(&mut self) {
        self.flush_drafts();
        if self.session.has_project() {
            if self.session.dirty {
                let _ = self.session.run("project.autosave", &json!({}));
            }
        } else if let Some(dir) = self.state_dir.clone()
            && self.session.dirty
        {
            let _ = persist::write_recovery(&dir, self.session.path.as_deref(), &self.session.script);
        }
        self.flush_prefs();
        printing::cleanup(self);
    }

    /// Before a save over an existing file: keep the old version in the backups folder.
    fn before_save(&mut self, id: &str, params: &Value) {
        let Some(dir) = self.state_dir.clone() else { return };
        if !matches!(id, "file.save" | "file.saveAs") {
            return;
        }
        let target = params.get("path").and_then(Value::as_str).map(std::path::PathBuf::from).or_else(|| self.session.path.clone());
        // A Fountain file we hold the source of is patched, not rewritten: no rotating copy.
        if let Some(t) = target
            && !self.session.has_source_for(&t)
            && let Err(e) = persist::backup(&dir, &t, self.prefs.files.backups_kept)
        {
            self.status = Some((format!("Backup failed: {e}"), 0.0));
        }
    }

    /// After a successful open or save: remember the file; a saved script needs no recovery copy.
    fn after_file(&mut self, id: &str) {
        if !matches!(id, "file.open" | "file.save" | "file.saveAs" | "project.create" | "project.save" | "project.restoreBackup") {
            return;
        }
        let remembered = self.session.project_root().or_else(|| self.session.path.clone());
        if let Some(p) = remembered.map(|p| p.display().to_string()) {
            self.prefs.touch_recent(&p);
        }
        if !self.session.dirty && self.state_dir.is_some() {
            self.clear_recovery();
            self.recovery_offer = None;
        }
    }

    /// Autosave a script with unsaved changes every `prefs.files.autosave_seconds`.
    fn autosave(&mut self, now: f64) {
        let Some(dir) = self.state_dir.clone() else { return };
        let every = f64::from(self.prefs.files.autosave_seconds);
        if every <= 0.0 || !self.session.dirty || self.recovery_offer.is_some() || now - self.last_autosave < every {
            return;
        }
        if self.session.has_project() {
            // The project's autosave lives in the data folder too, keyed by project; recovery.json is for standalone files.
            self.last_autosave = now;
            if let Err(e) = self.session.run("project.autosave", &json!({})) {
                self.status = Some((format!("Autosave failed: {e}"), 0.0));
            }
            return;
        }
        self.last_autosave = now;
        if let Err(e) = persist::write_recovery(&dir, self.session.path.as_deref(), &self.session.script) {
            self.status = Some((format!("Autosave failed: {e}"), 0.0));
        }
    }

    /// Accept control-channel requests from `rx`.
    pub fn with_control(mut self, rx: Receiver<ControlRequest>) -> Self {
        self.control = Some(rx);
        self
    }

    pub fn tokens(&self) -> theme::Tokens {
        theme::Tokens::get(self.dark)
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), 0.0));
    }

    /// The status bar's current message, if any.
    pub fn status_message(&self) -> Option<&str> {
        self.status.as_ref().map(|(s, _)| s.as_str())
    }

    /// Write what is still being typed (synopsis, bible fields) into the project, one undo step each.
    pub(crate) fn flush_drafts(&mut self) {
        self.flush_summary_draft();
        bible_ui::flush_drafts(self);
        scene_sheet::flush(self);
    }

    /// Write the synopsis being typed in the Inspector into the script, as one undo step.
    pub(crate) fn flush_summary_draft(&mut self) {
        if let Some((scene, summary)) = self.summary_draft.take()
            && let Some(index) = focus::index_of(self, &scene)
        {
            let _ = self.execute("scene.setSummary", json!({"index": index, "summary": summary}));
        }
    }

    /// Run a command: `ui.*` here, everything else in the engine. Errors go to the status bar.
    pub fn execute(&mut self, id: &str, params: Value) -> Result<Value, CmdError> {
        if id != "scene.setSummary" {
            self.flush_summary_draft();
        }
        let waiting_before = self.fountain.waiting.is_some();
        if id != "bible.apply" {
            bible_ui::flush_drafts(self);
        }
        if id != "scene.setSheet" {
            scene_sheet::flush(self);
        }
        // Replacing a script with unsaved changes asks first (interactive windows only).
        if self.dialogs
            && self.session.dirty
            && matches!(
                id,
                "file.new"
                    | "file.sample"
                    | "file.open"
                    | "file.import"
                    | "ui.open"
                    | "ui.import"
                    | "ui.openRecent"
                    | "ui.openProject"
                    | "ui.closeProject"
                    | "template.new"
            )
            && self.confirm_replace.is_none()
        {
            self.confirm_replace = Some((id.to_string(), params));
            return Ok(json!({"pending": "unsaved changes"}));
        }
        if !id.starts_with("ui.") {
            self.before_save(id, &params);
        }
        let r = if id.starts_with("ui.zoom") {
            split::with_focused_canvas(self, |app| app.ui_command(id, &params))
        } else if id.starts_with("ui.") {
            self.ui_command(id, &params)
        } else if let Some(r) = speech::command(self, id, &params) {
            r
        } else if let Some(r) = printing::command(self, id, &params) {
            r
        } else {
            if matches!(id, "file.open" | "file.load" | "file.import" | "file.new" | "file.sample" | "file.revert") {
                speech::stop(self);
            }
            self.session.run(id, &params)
        };
        let asked = r.is_err() && (fountain_dialogs::capture(self, id, &params) || (!waiting_before && self.fountain.waiting.is_some()));
        match &r {
            Ok(result) => {
                self.after_file(id);
                if matches!(id, "file.open" | "file.load") {
                    fountain_dialogs::after_open(self);
                }
                if id == "spell.addWord"
                    && let Some(dir) = &self.state_dir
                    && let Err(e) = persist::save_words(dir, &self.session.user_words)
                {
                    self.status = Some((self.prefs.appearance.language.format("Could not save the dictionary: {e}", &[("e", (e).to_string())]), 0.0));
                }
                if !id.starts_with("ui.") && !matches!(id, "document.inspect" | "document.stats" | "smarttype.suggest") && !id.starts_with("beat.") {
                    split::follow_caret(self);
                }
                if matches!(id, "file.new" | "file.sample" | "template.new") {
                    self.status = None;
                }
                if !self.session.status.is_empty() {
                    let s = std::mem::take(&mut self.session.status);
                    self.set_status(s);
                }
                save_report::announce(self, id, result);
                if matches!(id, "file.open" | "file.load" | "project.restoreBackup") {
                    links_ui::after_open(self);
                }
                bible_ui::after_command(self, id);
                scene_sheet::after_command(self, id);
                ai_ui::after_command(self, id);
                sections_ui::after_command(self, id, result);
            }
            Err(_) if asked => {}
            Err(e) => self.set_status(e.to_string()),
        }
        r
    }

    /// Run and ignore the result (menus, buttons).
    pub fn run(&mut self, id: &str, params: Value) {
        #[cfg(feature = "test-hooks")]
        if let Some(log) = &mut self.run_log {
            log.push((id.to_string(), params.clone()));
        }
        let _ = self.execute(id, params);
    }

    fn ui_command(&mut self, id: &str, p: &Value) -> Result<Value, CmdError> {
        let path = p.get("path").and_then(Value::as_str).map(str::to_string);
        match id {
            "ui.language" => {
                self.prefs.appearance.language = serde_json::from_value(p.get("language").cloned().unwrap_or(Value::Null))
                    .map_err(|_| CmdError::Params("unknown or missing language".into()))?;
            }
            "ui.view.page" => {
                split::set_view(self, View::Page);
                self.session.speed = false;
            }
            "ui.view.cards" => split::set_view(self, View::Cards),
            "ui.view.reports" => split::set_view(self, View::Reports),
            "ui.view.beats" => split::set_view(self, View::BeatBoard),
            "ui.view.outline" => split::set_view(self, View::Outline),
            "ui.toggleStoryMap" => self.story_map = p.get("on").and_then(Value::as_bool).unwrap_or(!self.story_map),
            "ui.versions" => versions_ui::toggle(self, p.get("on").and_then(Value::as_bool)),
            "ui.theatre.ribbon" | "ui.theatre.cast" | "ui.theatre.stage" => theatre_ui::toggle(self, id, p)?,
            "ui.split" => {
                let mode = match p.get("mode").and_then(Value::as_str) {
                    Some(m) => {
                        split::SplitMode::parse(m).ok_or_else(|| CmdError::Params(format!("unknown split mode `{m}` (off, side, stacked)")))?
                    }
                    None if self.split.on() => split::SplitMode::Off,
                    None => split::SplitMode::SideBySide,
                };
                if mode != split::SplitMode::Off && !self.split.on() {
                    // The second pane starts on the other main view, scrolled to the caret.
                    self.split.second = if self.view == View::Page { View::Cards } else { View::Page };
                    self.split.canvas.zoom = self.canvas.zoom;
                    self.split.canvas.scroll_to_caret = true;
                    self.split.focus = 0;
                }
                if mode == split::SplitMode::Off {
                    self.split.focus = 0;
                }
                self.split.mode = mode;
            }
            "ui.splitView" => {
                let v = p
                    .get("view")
                    .and_then(Value::as_str)
                    .ok_or_else(|| CmdError::Params("`view` (page, cards, reports, outline, beats) is required".into()))?;
                let v = View::parse(v).ok_or_else(|| CmdError::Params(format!("unknown view `{v}`")))?;
                match p.get("pane").and_then(Value::as_u64) {
                    Some(0) => {
                        self.view = v;
                        self.placeholder = None;
                    }
                    Some(1) => {
                        if !self.split.on() {
                            self.split.mode = split::SplitMode::SideBySide;
                        }
                        self.split.second = v;
                    }
                    Some(n) => return Err(CmdError::Params(format!("no pane {n} (0 or 1)"))),
                    None => split::set_view(self, v),
                }
                if v == View::Page {
                    self.session.speed = false;
                }
            }
            "ui.focusPane" => {
                let n = p.get("pane").and_then(Value::as_u64).ok_or_else(|| CmdError::Params("`pane` (0 or 1) is required".into()))?;
                if n > 1 || (n == 1 && !self.split.on()) {
                    return Err(CmdError::Params(format!("no pane {n}")));
                }
                self.split.focus = n as usize;
            }
            "ui.editBeat" => {
                let id = p.get("id").and_then(Value::as_u64).and_then(|i| u32::try_from(i).ok());
                if let Some(i) = id
                    && self.session.script.board.get(i).is_none()
                {
                    return Err(CmdError::Params(format!("no beat {i}")));
                }
                if self.board.editor.is_some() && p.get("open").and_then(Value::as_bool) == Some(false) {
                    self.board.editor = None;
                } else {
                    let at = self.session.script.board.free_spot();
                    beatboard::edit(self, id, at);
                }
            }
            "ui.bookmarks" => {
                self.navigator = true;
                self.nav_tab = 3;
            }
            "ui.toggleNavigator" => self.navigator = !self.navigator,
            "ui.toggleInspector" => self.inspector = !self.inspector,
            "ui.distractionFree" => {
                let hide = self.navigator || self.inspector;
                (self.navigator, self.inspector) = (!hide, !hide);
            }
            "ui.mode" => {
                let m = p.get("mode").and_then(Value::as_str).and_then(shell::Mode::parse);
                shell::set_mode(self, m.ok_or_else(|| CmdError::Params("`mode` (writing, plan, bible, rehearsal) is required".into()))?);
            }
            "ui.palette" => self.palette.open(),
            "ui.ai.ask" | "ui.ai.settings" | "ui.ai.cancel" | "ui.ai.provenance" => return ai_ui::command(self, id, p),
            "ui.theme.toggle" => {
                self.dark = !self.dark;
                self.prefs.appearance.theme = if self.dark { persist::Theme::Dark } else { persist::Theme::Light };
            }
            "ui.toggleSpelling" => self.spelling = !self.spelling,
            "ui.spellDefault" => {
                let code = p.get("lang").and_then(Value::as_str).and_then(scriptcraft_engine::cmd::spell::normalize_lang);
                self.prefs.editing.spell_lang = code.ok_or_else(|| CmdError::Params("`lang` must be \"fr\" or \"en\"".into()))?.into();
            }
            "ui.toggleEnterPicker" => self.enter_picker = !self.enter_picker,
            "ui.theme.dark" => {
                self.dark = true;
                self.prefs.appearance.theme = persist::Theme::Dark;
            }
            "ui.theme.light" => {
                self.dark = false;
                self.prefs.appearance.theme = persist::Theme::Light;
            }
            "ui.zoomIn" => self.canvas.zoom = (self.canvas.zoom * 1.1).min(3.0),
            "ui.zoomOut" => self.canvas.zoom = (self.canvas.zoom / 1.1).max(0.4),
            "ui.zoomReset" => self.canvas.zoom = 1.0,
            "ui.zoomFit" => {
                let w = self.canvas.canvas_rect.map_or(900.0, |r| r.width());
                let pw = self.session.layout().page_width();
                self.canvas.zoom = ((w - 2.0 * 28.0 - 16.0) / pw).clamp(0.4, 3.0);
            }
            "ui.view.speed" => {
                split::set_view(self, View::Page);
                return self.session.run("view.speed", p);
            }
            "ui.find" => {
                let mut f = self.find.take().unwrap_or_default();
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    f.find = t.to_string();
                }
                f.focus = true;
                self.find = Some(f);
            }
            "ui.titlePage" => self.title_dialog = !self.title_dialog,
            "ui.elementSettings" => self.element_dialog = !self.element_dialog,
            "ui.pageSetup" => self.production.page_setup = !self.production.page_setup,
            "ui.revisions" => self.production.revisions = !self.production.revisions,
            "ui.trackChanges" | "ui.compare" | "ui.compareWindow" => return drafts::command(self, id, p),
            "ui.print" => production::toggle_print(self),
            "ui.printNow" => return production::print_now(self, p),
            "ui.about" => self.about = true,
            "ui.quit" => self.close_wanted = true,
            "ui.openRecent" => {
                let path = path.or_else(|| self.prefs.files.recent.first().cloned()).ok_or_else(|| CmdError::Disabled("no recent files".into()))?;
                return import_ui::open(self, "file.open", path);
            }
            "ui.clearRecent" => {
                self.prefs.files.recent.clear();
            }
            "ui.notes" => {
                self.navigator = true;
                self.nav_tab = 2;
            }
            "ui.addNote" => annotations::open_new_note(self),
            "ui.alternates" => self.alt_window = p.get("open").and_then(Value::as_bool).unwrap_or(!self.alt_window),
            "ui.toggleTags" => self.show_tags = p.get("on").and_then(Value::as_bool).unwrap_or(!self.show_tags),
            "ui.breakdown" => split::set_view(self, View::Reports),
            "ui.collaborate" => collab_ui::toggle(self, p),
            "ui.readAloud" => self.read_aloud.window = p.get("open").and_then(Value::as_bool).unwrap_or(!self.read_aloud.window),
            "ui.dictation" => {
                self.dictation.window = p.get("open").and_then(Value::as_bool).unwrap_or(!self.dictation.window);
                self.dictation.focus = self.dictation.window;
            }
            "ui.exportBreakdown" if self.host.is_some() && path.is_none() => return self.host_save("csv"),
            "ui.exportBreakdown" => {
                let stem = self.session.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or("Untitled").to_string();
                let Some(path) = path.or_else(|| self.pick(true, "Export Breakdown", &["csv"], &format!("{stem} Breakdown.csv"))) else {
                    return Ok(json!({}));
                };
                return self.session.run("file.exportBreakdown", &json!({"path": path}));
            }
            "ui.open" | "ui.import" if self.host.is_some() && path.is_none() => {
                if let Some(h) = &self.host {
                    h.open(self.inbox.clone());
                }
            }
            "ui.save" | "ui.saveAs" if self.host.is_some() && path.is_none() => return self.host_save("fountain"),
            "ui.openProject" => {
                let Some(path) = path.or_else(|| self.pick_folder("Open Project")) else { return Ok(json!({})) };
                return self.execute("file.open", json!({"path": path}));
            }
            "ui.createProject" => {
                let stem = self.session.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or("Untitled").to_string();
                let Some(path) = path.or_else(|| self.pick(true, "Create Enriched Project", &["storycraft"], &format!("{stem}.storycraft"))) else {
                    return Ok(json!({}));
                };
                return self.execute("project.create", json!({"path": path}));
            }
            "ui.closeProject" => return self.execute("project.close", json!({"discardAutosave": true})),
            "ui.restoreBackup" => restore_ui::open(self),
            "ui.open" => {
                let Some(path) = path.or_else(|| self.pick(false, "Open Script", &scriptcraft_engine::io::OPEN_EXTENSIONS, "")) else {
                    return Ok(json!({}));
                };
                return import_ui::open(self, "file.open", path);
            }
            "ui.import" => {
                let Some(path) = path.or_else(|| self.pick(false, "Import from Word, Celtx or PDF", &scriptcraft_engine::io::IMPORT_EXTENSIONS, ""))
                else {
                    return Ok(json!({}));
                };
                return import_ui::open(self, "file.import", path);
            }
            "ui.save" => {
                if self.session.path.is_some() && path.is_none() {
                    return self.execute("file.save", json!({}));
                }
                return self.ui_command("ui.saveAs", p);
            }
            "ui.saveAs" => {
                let Some(path) = path.or_else(|| self.pick(true, "Save Script", &["fountain", "fdx"], "Untitled.fountain")) else {
                    return Ok(json!({}));
                };
                return self.execute("file.saveAs", json!({"path": path}));
            }
            "ui.exportPdf" | "ui.exportFdx" | "ui.exportFountain" => return export_ui::command(self, id, path),
            other => return Err(CmdError::Unknown(other.to_string())),
        }
        Ok(
            json!({"view": self.view.id(), "split": self.split.mode.id(), "second": self.split.second.id(), "focusPane": self.split.focus, "dark": self.dark, "zoom": self.canvas.zoom, "navigator": self.navigator, "inspector": self.inspector, "mode": shell::mode(self).id(), "showTags": self.show_tags, "alternates": self.alt_window, "language": self.prefs.appearance.language, "theatre": theatre_ui::report(self)}),
        )
    }

    /// Save through the host: export the script and hand the bytes over (a browser download).
    fn host_save(&mut self, format: &str) -> Result<Value, CmdError> {
        self.host_save_with(json!({"format": format}))
    }

    /// [`ScriptApp::host_save`] with the options of `document.export` (`params` holds the `format`).
    pub(crate) fn host_save_with(&mut self, params: Value) -> Result<Value, CmdError> {
        let format = params["format"].as_str().unwrap_or("fountain").to_string();
        let v = self.session.run("document.export", &params)?;
        let name = v["name"].as_str().unwrap_or("Untitled").to_string();
        let bytes = scriptcraft_engine::b64::decode(v["data"].as_str().unwrap_or("")).map_err(CmdError::Failed)?;
        if let Some(h) = &self.host {
            h.save(&name, bytes);
        }
        if format == "fountain" {
            self.session.dirty = false;
        }
        Ok(json!({"name": name}))
    }

    /// Open files that arrived from the host or were dropped on the window.
    fn drain_inbox(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        let dropped: Vec<(String, Vec<u8>)> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| {
                    let name = f.path().file_name()?.to_str()?.to_string();
                    let bytes = f.bytes().ok()?;
                    Some((name, bytes))
                })
                .collect()
        });
        // In the browser, files come through the host's picker instead.
        #[cfg(target_arch = "wasm32")]
        let dropped: Vec<(String, Vec<u8>)> = {
            let _ = ctx;
            Vec::new()
        };
        let mut files = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
        files.extend(dropped);
        for (name, bytes) in files {
            let data = scriptcraft_engine::b64::encode(&bytes);
            if std::mem::take(&mut self.drafts.compare_pending) {
                let _ = drafts::run_compare(self, json!({"name": name, "data": data}));
                continue;
            }
            let _ = import_ui::load(self, &name, &bytes);
        }
    }

    /// A native file dialog (none in tests, headless runs or the browser).
    fn pick(&self, save: bool, title: &str, exts: &[&str], name: &str) -> Option<String> {
        self.pick_in(save, title, exts, name, None)
    }

    /// [`ScriptApp::pick`] starting in `dir`, or its parent when `dir` does not exist yet.
    pub(crate) fn pick_in(&self, save: bool, title: &str, exts: &[&str], name: &str, dir: Option<&std::path::Path>) -> Option<String> {
        if !self.dialogs {
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut d = rfd::FileDialog::new()
                .set_title(self.prefs.appearance.language.text(title))
                .add_filter(self.prefs.appearance.language.text("Script"), exts);
            if let Some(start) = dir.and_then(export_ui::picker_start) {
                d = d.set_directory(start);
            }
            let r = if save { d.set_file_name(name).save_file() } else { d.pick_file() };
            r.map(|p| p.display().to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (save, title, exts, name, dir);
            None
        }
    }

    /// A native folder dialog (none in tests, headless runs or the browser).
    fn pick_folder(&self, title: &str) -> Option<String> {
        if !self.dialogs {
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            rfd::FileDialog::new().set_title(self.prefs.appearance.language.text(title)).pick_folder().map(|p| p.display().to_string())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = title;
            None
        }
    }

    /// Every command (engine and UI) with its enablement, for agents.
    pub fn describe_commands(&self) -> Value {
        let mut v = self.session.registry.describe(Some(&self.session));
        if let Some(a) = v.as_array_mut() {
            for (id, label, location, key) in UI_COMMANDS {
                let enabled = !theatre_ui::is_toggle(id) || theatre_ui::available(self);
                a.push(
                    json!({"id": id, "label": label, "location": location, "shortcut": key, "params": "{}", "mutates": false, "enabled": enabled}),
                );
            }
        }
        v
    }

    fn install_fonts(&mut self, ctx: &egui::Context) {
        if self.fonts_installed {
            return;
        }
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("courier-badi".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::REGULAR)));
        fonts.font_data.insert("courier-badi-bold".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::BOLD)));
        fonts.families.insert(egui::FontFamily::Name("courier".into()), vec!["courier-badi".into()]);
        fonts.font_data.insert("courier-badi-italic".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::ITALIC)));
        fonts.font_data.insert("courier-badi-bolditalic".into(), std::sync::Arc::new(egui::FontData::from_static(scriptcraft_fonts::BOLD_ITALIC)));
        fonts.families.insert(egui::FontFamily::Name("courier-bold".into()), vec!["courier-badi-bold".into()]);
        fonts.families.insert(egui::FontFamily::Name("courier-italic".into()), vec!["courier-badi-italic".into()]);
        fonts.families.insert(egui::FontFamily::Name("courier-bolditalic".into()), vec!["courier-badi-bolditalic".into()]);
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("courier-badi".into());
        }
        crate::theme::add_wordmark_font(&mut fonts);
        crate::theme::add_emoji_fallback(&mut fonts);
        ctx.set_fonts(fonts);
        self.fonts_installed = true;
    }

    /// Per-frame work before layout: control requests, screenshots, theme, title.
    pub fn logic(&mut self, ctx: &egui::Context) {
        self.install_fonts(ctx);
        // Cmd/Ctrl + =/- zoom the pages (our shortcuts), not the whole interface.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        ctx.set_visuals(self.tokens().visuals());
        let now = ctx.input(|i| i.time);
        self.autosave(now);
        if self.session.app_spell_lang != self.prefs.editing.spell_lang {
            self.session.app_spell_lang.clone_from(&self.prefs.editing.spell_lang);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.tick_prefs(ctx);
        self.drain_inbox(ctx);
        speech::tick(self, ctx);
        printing::tick(self, ctx);
        if let Some((_, t)) = &mut self.status
            && *t == 0.0
        {
            *t = now;
        }
        if self.status.as_ref().is_some_and(|(_, t)| now - *t > 6.0) {
            self.status = None;
        }
        // Finished screenshots.
        let shots: Vec<std::sync::Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events.iter().filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }).collect()
        });
        for img in shots {
            for (path, reply) in self.pending_shots.drain(..) {
                let _ = reply.send(control::encode_shot(&img, path.as_deref()));
            }
        }
        let reqs: Vec<ControlRequest> = self.control.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for req in reqs {
            if req.method == "ui.screenshot" {
                let path = req.params.get("path").and_then(Value::as_str).map(str::to_string);
                self.pending_shots.push((path, req.reply.clone()));
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                continue;
            }
            let v = control::handle(self, ctx, &req);
            let _ = req.reply.send(v);
        }
        if self.control.is_some() || !self.synthetic.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        collab_ui::tick(self, ctx);
        let name = self
            .session
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(self.prefs.appearance.language.text("Untitled"))
            .to_string();
        let title = format!("{name}{} — StoryCraft", if self.session.dirty { " •" } else { "" });
        if title != self.sent_title {
            // The browser backend has no window title.
            #[cfg(not(target_arch = "wasm32"))]
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.sent_title = title;
        }
    }

    /// Feed synthetic control-channel input into egui (one pointer event per frame).
    pub fn raw_input_hook(&mut self, raw: &mut egui::RawInput) {
        if self.synthetic.is_empty() {
            return;
        }
        let pointer = |e: &egui::Event| matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. });
        // A pointer move with the clicks that follow it arrives in one frame (so a double click
        // is one); keys and text arrive together up to the next pointer event.
        let n = match self.synthetic.first() {
            Some(e) if pointer(e) => self.synthetic.iter().position(|e| !pointer(e)).unwrap_or(self.synthetic.len()),
            _ => self.synthetic.iter().position(pointer).unwrap_or(self.synthetic.len()),
        };
        raw.events.extend(self.synthetic.drain(..n));
    }

    /// The close button was pressed: `true` to close now, `false` to ask first.
    pub fn close_requested(&mut self) -> bool {
        self.flush_drafts();
        if (self.session.dirty || scene_sheet::has_refused(self)) && !self.quit_requested {
            self.confirm_close = true;
            return false;
        }
        true
    }

    /// Lay out the window.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.fonts_frames < 2 {
            self.fonts_frames += 1;
            ctx.request_repaint();
            return;
        }
        palette::restore_focus(self, &ctx);
        palette::show(self, &ctx);
        chrome::global_shortcuts(self, &ctx);
        chrome::menu_bar(self, ui);
        shell::top_bar(self, ui);
        chrome::toolbar(self, ui);
        if self.find.is_some() {
            chrome::find_bar(self, ui);
        }
        let status = self.status.as_ref().map(|(s, _)| s.clone());
        chrome::status_bar(self, ui, status);
        annotation_ui::tick(self);
        links_ui::tick(self);
        bible_ui::tick(self);
        ai_ui::tick(self, &ctx);
        if self.navigator {
            chrome::navigator(self, ui);
        }
        if self.inspector {
            shell::inspector(self, ui);
        }
        if self.story_map {
            storymap::panel(self, ui);
        }
        versions_ui::panel(self, ui);
        sections_ui::banner(self, ui);
        let t = self.tokens();
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.desk)).show(ui, |ui| {
            if versions_ui::showing(self) {
                return versions_ui::view(self, ui);
            }
            match self.placeholder {
                Some(m) => shell::placeholder(self, ui, m),
                None => theatre_ui::central(self, ui),
            }
        });
        self.dialog_buttons.clear();
        chrome::dialogs(self, &ctx);
        annotations::dialogs(self, &ctx);
        beatboard::dialog(self, &ctx);
        collab_ui::window(self, &ctx);
        speech::windows(self, &ctx);
        drafts::dialogs(self, &ctx);
        versions_ui::dialogs(self, &ctx);
        restore_ui::dialogs(self, &ctx);
        ai_ui::dialogs(self, &ctx);
    }
}
