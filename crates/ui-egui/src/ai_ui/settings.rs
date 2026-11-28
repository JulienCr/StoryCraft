//! The provider the author chose: whether this build has it, whether it runs, and the object that talks to it.
//!
//! `claude -p` exists only in a build with the `claude-cli` feature (personal use, ADR-005 decision 14). Detection
//! runs `--version` and `--help` and nothing else: no prompt is ever sent from here.

use std::sync::Arc;

use storycraft_ai::provider::AiProvider;

use crate::persist::AiPrefs;

/// Provider id stored in the settings, and the one `ClaudeCli::info` reports.
pub const CLAUDE_CLI: &str = "claude-cli";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Not probed yet.
    #[default]
    Unknown,
    /// This binary was built without the `claude-cli` feature.
    NotBuilt,
    Available(String),
    Missing,
    Shim,
    NotRunnable(String),
    MissingFlags(Vec<String>),
}

impl Status {
    pub fn usable(&self) -> bool {
        matches!(self, Status::Available(_))
    }
}

/// Whether the `claude -p` adapter is in this build.
pub const fn built_with_claude_cli() -> bool {
    cfg!(feature = "claude-cli")
}

/// The provider to preselect in the settings: `claude -p` when it was detected and nothing is chosen yet.
/// A suggestion only: enabling is the author's click (ADR-005 star 3).
pub fn suggested(status: &Status, prefs: &AiPrefs) -> Option<&'static str> {
    (prefs.settings.provider.provider_id.is_none() && status.usable()).then_some(CLAUDE_CLI)
}

#[cfg(feature = "claude-cli")]
fn cli(prefs: &AiPrefs) -> storycraft_ai::claude_cli::ClaudeCli {
    let program = if prefs.claude_path.trim().is_empty() { "claude".to_string() } else { prefs.claude_path.trim().to_string() };
    storycraft_ai::claude_cli::ClaudeCli::new(storycraft_ai::claude_cli::ClaudeCliConfig {
        program: program.into(),
        model: prefs.settings.provider.model.clone().filter(|m| !m.is_empty()),
        scratch_root: std::env::temp_dir(),
        parent_env: std::env::vars_os().collect(),
        extra_env: Vec::new(),
    })
}

/// Probes the CLI (`--version`, `--help`). Blocking: run it off the UI thread.
pub fn detect(prefs: &AiPrefs) -> Status {
    #[cfg(feature = "claude-cli")]
    {
        use storycraft_ai::claude_cli::Availability;
        match cli(prefs).detect() {
            Availability::Available { version } => Status::Available(version),
            Availability::Missing => Status::Missing,
            Availability::UnsupportedShim => Status::Shim,
            Availability::NotRunnable(why) => Status::NotRunnable(why),
            Availability::MissingFlags(flags) => Status::MissingFlags(flags),
        }
    }
    #[cfg(not(feature = "claude-cli"))]
    {
        let _ = prefs;
        Status::NotBuilt
    }
}

/// Probes in a thread; the answer arrives on the receiver.
pub fn detect_in_background(prefs: AiPrefs) -> std::sync::mpsc::Receiver<Status> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(detect(&prefs));
    });
    rx
}

/// A model name that may reach the command line (the adapter validates again).
pub fn valid_model(name: &str) -> bool {
    #[cfg(feature = "claude-cli")]
    {
        name.is_empty() || storycraft_ai::claude_cli::valid_model_name(name)
    }
    #[cfg(not(feature = "claude-cli"))]
    {
        name.is_empty()
    }
}

/// The provider the settings name, or why there is none.
pub fn provider(prefs: &AiPrefs) -> Result<Arc<dyn AiProvider>, &'static str> {
    match prefs.settings.provider.provider_id.as_deref() {
        None | Some("") => Err("Choose a provider in the AI settings first."),
        #[cfg(feature = "claude-cli")]
        Some(CLAUDE_CLI) => Ok(Arc::new(cli(prefs))),
        Some(_) => Err("The chosen provider is not available in this build."),
    }
}
