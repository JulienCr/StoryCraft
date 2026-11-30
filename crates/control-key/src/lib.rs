//! Where ScriptCraft keeps things on disk, with the Craft suite's folder rules from
//! [`craft-settings`](https://github.com/storytold/craft-libs/tree/main/crates/settings)
//! (storytold/craft-libs#22). One rule set for the app (which writes) and the MCP bridge (which
//! reads the control key).
//!
//! - **Config folder** (`config.toml`): the first match of a `--config-dir` override,
//!   `SCRIPTCRAFT_CONFIG_DIR` (set but empty = isolated: nothing is read or written), a
//!   `portable` marker next to the executable (folder `config/` beside it), then the platform
//!   folder (`~/Library/Application Support/scriptcraft`, `%APPDATA%\scriptcraft`,
//!   `~/.config/scriptcraft`).
//! - **Data folder** (autosave recovery, backups, user dictionary, control key): not settings,
//!   so a settings reset never loses them. The platform data folder by default; `data/` inside
//!   the config folder when that was chosen by an override, the variable or portable mode, so
//!   everything moves together. None when isolated.
//! - **Legacy folder**: where ScriptCraft 0.2 kept everything (`prefs.json`, …), read once for
//!   the import and never modified.
//! - **Previous folders**: StoryCraft keeps its platform folders under `storycraft`; the ones the app
//!   used while it was called ScriptCraft are copied there once ([`adopt_previous`]), never moved.
//!
//! The key file pattern is adapted from WordCraft (MIT OR Apache-2.0; see NOTICE).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::{Path, PathBuf};

/// The Craft-suite application id (lowercase on every platform, craft-libs#12). It names the
/// environment variables (`SCRIPTCRAFT_CONFIG_DIR`) and the folders of the app's earlier name.
pub const APP_ID: &str = "scriptcraft";

/// The folder name StoryCraft uses inside the platform config and data folders.
pub const FOLDER_NAME: &str = "storycraft";

/// The folders ScriptCraft uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    /// Where `config.toml` lives; `None` when isolated or in memory.
    pub config: Option<PathBuf>,
    /// Where recovery, backups, the dictionary and the control key live; `None` when isolated.
    pub data: Option<PathBuf>,
    /// Which rule chose them, for the About box and `ui.inspect`.
    pub rule: String,
    /// The pre-craft-settings folder, for importing old files.
    pub legacy: Option<PathBuf>,
    /// The folders used under the app's earlier name, set only on the platform default.
    pub previous: Previous,
    /// What [`adopt_previous`] did.
    pub migration: Migration,
}

/// The platform folders from before the rename.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Previous {
    pub config: Option<PathBuf>,
    pub data: Option<PathBuf>,
}

/// The outcome of copying the previous folders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Migration {
    /// Nothing to do (or not attempted).
    #[default]
    None,
    /// The previous folders were copied into the StoryCraft ones.
    Copied,
    /// A copy failed: the previous folder is used for this session. Holds the reason.
    Failed(String),
}

/// The folders for this process: `config_dir` is a `--config-dir` override.
#[cfg(not(target_arch = "wasm32"))]
pub fn folders(config_dir: Option<PathBuf>) -> Folders {
    let location = config_dir.map_or(craft_settings::Location::Auto, craft_settings::Location::Dir);
    folders_with(
        &location,
        &craft_settings::Probe::default(),
        craft_settings::paths::data_dir(FOLDER_NAME),
        craft_settings::paths::data_dir(APP_ID),
        legacy_settings_dir(),
    )
}

/// [`folders`], then copy the previous folders in when the StoryCraft ones do not exist yet.
#[cfg(not(target_arch = "wasm32"))]
pub fn folders_migrated(config_dir: Option<PathBuf>) -> Folders {
    adopt_previous(folders(config_dir))
}

/// [`folders`] with every input supplied (tests). `platform_data` and `previous_data` are the
/// platform data folders under the new and the earlier name. Performs no I/O besides the probe.
#[cfg(not(target_arch = "wasm32"))]
pub fn folders_with(
    location: &craft_settings::Location,
    probe: &craft_settings::Probe,
    platform_data: Option<PathBuf>,
    previous_data: Option<PathBuf>,
    legacy: Option<PathBuf>,
) -> Folders {
    use craft_settings::Rule;
    // Resolved under the old id so the environment variable keeps its name; on the platform rule
    // the folder is then renamed.
    let r = craft_settings::paths::resolve(APP_ID, &craft_settings::Portable::DEFAULT, location, probe);
    let platform = r.rule == Rule::Platform;
    let previous = Previous { config: r.dir.clone().filter(|_| platform), data: previous_data.filter(|_| platform) };
    let config = if platform { r.dir.as_ref().and_then(|d| d.parent()).map(|p| p.join(FOLDER_NAME)) } else { r.dir.clone() };
    let data = match (&r.rule, &r.dir) {
        (Rule::Isolated(_) | Rule::Memory, _) | (_, None) => None,
        (Rule::Platform, Some(_)) => platform_data.or_else(|| config.clone()),
        (_, Some(dir)) => Some(dir.join("data")),
    };
    // The old folder is the platform default's predecessor: import from it only when the platform
    // default is used, so a redirected or portable run never reads the user's real profile.
    let legacy = if r.rule == Rule::Platform { legacy } else { None };
    Folders { config, data, rule: r.rule.to_string(), legacy, previous, migration: Migration::None }
}

/// Copy each previous folder into its StoryCraft folder when only the previous one exists.
///
/// The copy goes to a temporary sibling that is renamed into place, so a StoryCraft folder is
/// either complete or absent. The previous folder is only read. If a copy fails, the partial
/// copy is deleted and that folder keeps pointing at the previous one for this session.
#[cfg(not(target_arch = "wasm32"))]
pub fn adopt_previous(f: Folders) -> Folders {
    adopt_previous_with(f, &|from, to| std::fs::copy(from, to).map(drop))
}

/// [`adopt_previous`] with the file copier supplied (tests inject failures).
#[cfg(not(target_arch = "wasm32"))]
fn adopt_previous_with(mut f: Folders, copier: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Folders {
    let mut copied = false;
    for (target, old) in [(&mut f.config, f.previous.config.clone()), (&mut f.data, f.previous.data.clone())] {
        let (Some(new_dir), Some(old_dir)) = (target.clone(), old) else { continue };
        if new_dir.exists() || !old_dir.is_dir() {
            continue;
        }
        match copy_into_place(&old_dir, &new_dir, copier) {
            Ok(()) => copied = true,
            Err(e) => {
                f.migration = Migration::Failed(format!("{}: {e}", old_dir.display()));
                *target = Some(old_dir);
            }
        }
    }
    if copied && f.migration == Migration::None {
        f.migration = Migration::Copied;
    }
    f
}

#[cfg(not(target_arch = "wasm32"))]
fn copy_into_place(old: &Path, new: &Path, copier: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> std::io::Result<()> {
    let name = new.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = new.with_file_name(format!("{name}.migrating-{}", std::process::id()));
    // Per-process staging: a concurrent first start must never delete another's copy.
    if let Ok(meta) = std::fs::symlink_metadata(&temp) {
        if meta.is_dir() {
            std::fs::remove_dir_all(&temp)?;
        } else {
            std::fs::remove_file(&temp)?;
        }
    }
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let result = copy_tree(old, &temp, copier).and_then(|()| std::fs::rename(&temp, new));
    // Losing the publication race to another instance is a success: its folder is complete.
    let result = if result.is_err() && new.is_dir() { Ok(()) } else { result };
    if temp.exists() {
        let _ = std::fs::remove_dir_all(&temp);
    }
    result
}

#[cfg(not(target_arch = "wasm32"))]
fn copy_tree(from: &Path, to: &Path, copier: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> std::io::Result<()> {
    make_dir_like(from, to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_tree(&src, &dst, copier)?;
        } else if src.is_file() {
            copier(&src, &dst)?;
        }
    }
    copy_dir_permissions(from, to)
}

/// Creates `to` as private as `from` already is, so files never land in a broader folder.
#[cfg(unix)]
fn make_dir_like(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let mode = std::fs::metadata(from)?.permissions().mode() & 0o7777;
    std::fs::DirBuilder::new().recursive(true).mode(mode | 0o700).create(to)
}

#[cfg(all(not(unix), not(target_arch = "wasm32")))]
fn make_dir_like(_from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)
}

/// Applies the source's exact mode once the contents are in (it may be read-only).
#[cfg(unix)]
fn copy_dir_permissions(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::set_permissions(to, std::fs::metadata(from)?.permissions())
}

#[cfg(all(not(unix), not(target_arch = "wasm32")))]
fn copy_dir_permissions(_from: &Path, _to: &Path) -> std::io::Result<()> {
    Ok(())
}

/// The folders for the browser build: nothing is stored yet.
#[cfg(target_arch = "wasm32")]
pub fn folders(_config_dir: Option<PathBuf>) -> Folders {
    Folders {
        config: None,
        data: None,
        rule: "browser: settings are not stored".into(),
        legacy: None,
        previous: Previous::default(),
        migration: Migration::None,
    }
}

/// Where ScriptCraft 0.2 kept its settings: macOS `~/Library/Application Support/ScriptCraft`,
/// Windows `%APPDATA%\ScriptCraft`, otherwise `$XDG_CONFIG_HOME/scriptcraft` or
/// `~/.config/scriptcraft`.
pub fn legacy_settings_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/ScriptCraft"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("ScriptCraft"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|c| c.join("scriptcraft"))
    }
}

/// `<data>/control-key.local-<port>`.
pub fn key_path(data: &Path, port: u16) -> PathBuf {
    data.join(format!("control-key.local-{port}"))
}

/// The key file's contents: the key, then the app's process id.
pub fn key_file_contents(key: &str, pid: u32) -> String {
    format!("{key}\n{pid}\n")
}

/// Parse a key file: (key, process id if recorded). Older files hold only the key.
pub fn parse_key_file(text: &str) -> Option<(String, Option<u32>)> {
    let mut lines = text.lines();
    let key = lines.next()?.trim().to_string();
    if key.is_empty() {
        return None;
    }
    let pid = lines.next().and_then(|l| l.trim().parse().ok());
    Some((key, pid))
}

/// Whether process `pid` is running (Unix: `kill -0`; elsewhere assumed running).
pub fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(true)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// The key for `port`: `SCRIPTCRAFT_CONTROL_KEY` when set, else the app's key file in the data
/// folder (the same rules the app used, so set `SCRIPTCRAFT_CONFIG_DIR` the same way for both).
/// A key file left by an app that is no longer running is reported as stale.
pub fn find_key(port: u16) -> Result<String, String> {
    if let Some(k) = std::env::var("SCRIPTCRAFT_CONTROL_KEY").ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        return Ok(k);
    }
    let f = folders(None);
    let dir = f.data.ok_or_else(|| format!("no data folder ({}): set SCRIPTCRAFT_CONTROL_KEY", f.rule))?;
    let mut path = key_path(&dir, port);
    // An app that could not copy its old folder runs from it for that session.
    if !path.exists()
        && let Some(old) = f.previous.data.map(|d| key_path(&d, port)).filter(|p| p.exists())
    {
        path = old;
    }
    match std::fs::read_to_string(&path).ok().as_deref().and_then(parse_key_file) {
        Some((_, Some(pid))) if !process_alive(pid) => Err(format!(
            "stale control key in {} (the app that wrote it, process {pid}, is not running): start the app with --control {port}",
            path.display()
        )),
        Some((k, _)) => Ok(k),
        None => Err(format!("no control key: set SCRIPTCRAFT_CONTROL_KEY, or start the app with --control {port} (it writes {})", path.display())),
    }
}

/// Compare keys in time independent of where they differ; an empty key never matches.
pub fn keys_match(given: &str, key: &str) -> bool {
    let (a, b) = (given.as_bytes(), key.as_bytes());
    !b.is_empty() && a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_matching() {
        assert_eq!(key_path(Path::new("/s"), 7990), Path::new("/s/control-key.local-7990"));
        assert!(keys_match("abc", "abc"));
        assert!(!keys_match("abd", "abc"));
        assert!(!keys_match("", ""));
        assert!(!keys_match("ab", "abc"));
    }

    #[test]
    fn key_files_record_the_process() {
        let t = key_file_contents("abc", 42);
        assert_eq!(parse_key_file(&t), Some(("abc".into(), Some(42))));
        assert_eq!(parse_key_file("abc\n"), Some(("abc".into(), None)));
        assert_eq!(parse_key_file(""), None);
        assert!(process_alive(std::process::id()));
        #[cfg(unix)]
        assert!(!process_alive(u32::MAX / 2));
    }

    fn probe(var: Option<&'static str>, exe: Option<PathBuf>) -> craft_settings::Probe {
        craft_settings::Probe {
            env: Box::new(move |name| (name == "SCRIPTCRAFT_CONFIG_DIR").then_some(var).flatten().map(Into::into)),
            exe_dir: exe,
            platform_config_dir: Some(PathBuf::from("/home/u/.config")),
        }
    }

    #[test]
    fn folder_rules() {
        use craft_settings::Location;
        let data = Some(PathBuf::from("/home/u/.local/share/scriptcraft"));
        // Platform default: config and data in their platform folders, lowercase id.
        let f = folders_with(&Location::Auto, &probe(None, None), data.clone(), None, None);
        assert_eq!(f.config, Some(PathBuf::from("/home/u/.config").join("storycraft")));
        assert_eq!(f.previous.config, Some(PathBuf::from("/home/u/.config").join("scriptcraft")));
        assert_eq!(f.data, data);
        let old = Some(PathBuf::from("/home/u/.config/ScriptCraft-old"));
        assert_eq!(folders_with(&Location::Auto, &probe(None, None), data.clone(), None, old.clone()).legacy, old);
        // The variable moves everything together, and never reads the real old profile.
        let f = folders_with(&Location::Auto, &probe(Some("/tmp/sc"), None), data.clone(), None, old.clone());
        assert_eq!(f.legacy, None);
        assert_eq!(f.config, Some(PathBuf::from("/tmp/sc")));
        assert_eq!(f.data, Some(PathBuf::from("/tmp/sc").join("data")));
        assert!(f.rule.contains("SCRIPTCRAFT_CONFIG_DIR"));
        // Set but empty: isolated, nothing anywhere.
        let f = folders_with(&Location::Auto, &probe(Some(""), None), data.clone(), None, None);
        assert_eq!((f.config, f.data), (None, None));
        assert!(f.rule.contains("isolated"));
        // --config-dir wins over the variable.
        let f = folders_with(&Location::Dir("/x".into()), &probe(Some("/tmp/sc"), None), data.clone(), None, None);
        assert_eq!((f.config, f.data), (Some(PathBuf::from("/x")), Some(PathBuf::from("/x").join("data"))));
        // Memory: nothing.
        let f = folders_with(&Location::Memory, &probe(None, None), data.clone(), None, None);
        assert_eq!(f.data, None);
        // Portable marker next to the executable.
        let exe = std::env::temp_dir().join(format!("sc-portable-{}", std::process::id()));
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::write(exe.join("portable"), b"").unwrap();
        let f = folders_with(&Location::Auto, &probe(None, Some(exe.clone())), data, None, None);
        assert_eq!(f.config, Some(exe.join("config")));
        assert_eq!(f.data, Some(exe.join("config").join("data")));
        let _ = std::fs::remove_dir_all(&exe);
    }

    /// The portable zip ships no marker: every folder the app writes to is outside its own.
    #[test]
    fn an_exe_folder_without_a_marker_is_never_written_to() {
        let root = std::env::temp_dir().join(format!("sc-zip-{}", std::process::id()));
        let (exe, user) = (root.join("StoryCraft"), root.join("profile"));
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::write(exe.join("storycraft.exe"), b"").unwrap();
        let probe = craft_settings::Probe { env: Box::new(|_| None), exe_dir: Some(exe.clone()), platform_config_dir: Some(user.join("roaming")) };
        let data = |n: &str| Some(user.join("local").join(n));
        let f = folders_with(&craft_settings::Location::Auto, &probe, data("storycraft"), data("scriptcraft"), None);
        let written = [f.config.clone(), f.data.clone(), f.previous.config.clone(), f.previous.data.clone()];
        for dir in written.into_iter().flatten() {
            assert!(!dir.starts_with(&exe), "{} is inside the program folder", dir.display());
        }
        assert_eq!(f.config, Some(user.join("roaming").join("storycraft")));
        assert_eq!(f.data, data("storycraft"));
        let _ = std::fs::remove_dir_all(&root);
    }

    struct Sandbox(PathBuf);
    impl Sandbox {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("sc-migrate-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Sandbox(d)
        }
        fn folders(&self) -> Folders {
            let probe = craft_settings::Probe { env: Box::new(|_| None), exe_dir: None, platform_config_dir: Some(self.0.join("config")) };
            let data = |n: &str| Some(self.0.join("data").join(n));
            folders_with(&craft_settings::Location::Auto, &probe, data("storycraft"), data("scriptcraft"), None)
        }
        /// An old config folder with a nested file and an old data folder with a binary file.
        fn seed_old(&self) {
            let f = self.folders();
            let (cfg, data) = (f.previous.config.unwrap(), f.previous.data.unwrap());
            std::fs::create_dir_all(cfg.join("nested")).unwrap();
            std::fs::write(cfg.join("config.toml"), "[appearance]\nlanguage = \"en\"\n").unwrap();
            std::fs::write(cfg.join("nested").join("deep.txt"), "deep").unwrap();
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(data.join("recovery.json"), [0u8, 1, 2, 255, 254]).unwrap();
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    out.push((p.strip_prefix(dir).unwrap().to_path_buf(), std::fs::read(&p).unwrap()));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn previous_folders_are_copied_and_left_untouched() {
        let sb = Sandbox::new("copy");
        sb.seed_old();
        let f = sb.folders();
        let (old_cfg, old_data) = (f.previous.config.clone().unwrap(), f.previous.data.clone().unwrap());
        let before = (tree(&old_cfg), tree(&old_data));
        let got = adopt_previous(f);
        assert_eq!(got.migration, Migration::Copied);
        let (new_cfg, new_data) = (got.config.unwrap(), got.data.unwrap());
        assert!(new_cfg.ends_with("storycraft") && new_data.ends_with("storycraft"));
        assert_eq!(tree(&new_cfg), before.0);
        assert_eq!(tree(&new_data), before.1);
        assert_eq!((tree(&old_cfg), tree(&old_data)), before);
        assert_eq!(staging_leftovers(&new_cfg), 0);
    }

    fn staging_leftovers(new: &Path) -> usize {
        std::fs::read_dir(new.parent().unwrap())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("storycraft.migrating"))
            .count()
    }

    #[test]
    fn another_instances_staging_is_left_alone_and_losing_the_race_succeeds() {
        let sb = Sandbox::new("race");
        sb.seed_old();
        let f = sb.folders();
        let new_cfg = f.config.clone().unwrap();
        let other = new_cfg.with_file_name("storycraft.migrating-other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("half.txt"), b"in progress").unwrap();
        let winner = new_cfg.clone();
        let racing = move |from: &Path, to: &Path| {
            std::fs::create_dir_all(&winner).ok();
            std::fs::write(winner.join("config.toml"), b"winner").ok();
            std::fs::copy(from, to).map(drop)
        };
        let got = adopt_previous_with(f, &racing);
        assert_eq!(got.migration, Migration::Copied);
        assert_eq!(std::fs::read_to_string(new_cfg.join("config.toml")).unwrap(), "winner");
        assert!(other.join("half.txt").is_file());
        assert_eq!(staging_leftovers(&new_cfg), 1);
    }

    #[cfg(unix)]
    #[test]
    fn private_directories_stay_private() {
        use std::os::unix::fs::PermissionsExt;
        let sb = Sandbox::new("private");
        sb.seed_old();
        let f = sb.folders();
        let old_cfg = f.previous.config.clone().unwrap();
        let nested = old_cfg.join("secret");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("a.txt"), b"x").unwrap();
        for d in [&nested, &old_cfg] {
            std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let got = adopt_previous(f);
        let new_cfg = got.config.unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&new_cfg), 0o700);
        assert_eq!(mode(&new_cfg.join("secret")), 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_symlink_in_the_old_folder_is_copied_through() {
        let sb = Sandbox::new("dirlink");
        sb.seed_old();
        let f = sb.folders();
        let old_cfg = f.previous.config.clone().unwrap();
        let elsewhere = sb.0.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("b.bak"), b"backup").unwrap();
        std::os::unix::fs::symlink(&elsewhere, old_cfg.join("backups")).unwrap();
        let got = adopt_previous(f);
        assert_eq!(std::fs::read(got.config.unwrap().join("backups/b.bak")).unwrap(), b"backup");
    }

    #[test]
    fn a_stale_migrating_file_is_removed_and_the_copy_proceeds() {
        let sb = Sandbox::new("stale-file");
        sb.seed_old();
        let f = sb.folders();
        let new_cfg = f.config.clone().unwrap();
        std::fs::create_dir_all(new_cfg.parent().unwrap()).unwrap();
        std::fs::write(new_cfg.with_file_name(format!("storycraft.migrating-{}", std::process::id())), b"stale").unwrap();
        let got = adopt_previous(f);
        assert_eq!(got.migration, Migration::Copied);
        assert!(new_cfg.is_dir());
        assert_eq!(staging_leftovers(&new_cfg), 0);
    }

    #[test]
    fn a_second_start_does_not_copy_again() {
        let sb = Sandbox::new("twice");
        sb.seed_old();
        assert_eq!(adopt_previous(sb.folders()).migration, Migration::Copied);
        let new_cfg = sb.folders().config.unwrap();
        std::fs::write(new_cfg.join("config.toml"), "edited in StoryCraft").unwrap();
        std::fs::write(sb.folders().previous.config.unwrap().join("later.txt"), "added to the old folder").unwrap();
        let again = adopt_previous(sb.folders());
        assert_eq!(again.migration, Migration::None);
        assert_eq!(std::fs::read_to_string(new_cfg.join("config.toml")).unwrap(), "edited in StoryCraft");
        assert!(!new_cfg.join("later.txt").exists());
    }

    #[test]
    fn an_existing_storycraft_folder_is_never_overwritten() {
        let sb = Sandbox::new("existing");
        sb.seed_old();
        let f = sb.folders();
        let new_cfg = f.config.clone().unwrap();
        std::fs::create_dir_all(&new_cfg).unwrap();
        std::fs::write(new_cfg.join("config.toml"), "mine").unwrap();
        let got = adopt_previous(f);
        assert_eq!(std::fs::read_to_string(new_cfg.join("config.toml")).unwrap(), "mine");
        assert!(!new_cfg.join("nested").exists());
        // The data folder did not exist, so it is still copied.
        assert!(got.data.unwrap().join("recovery.json").is_file());
    }

    #[test]
    fn a_failed_copy_leaves_no_partial_folder_and_uses_the_old_one() {
        let sb = Sandbox::new("fail");
        sb.seed_old();
        let f = sb.folders();
        let (old_cfg, new_cfg) = (f.previous.config.clone().unwrap(), f.config.clone().unwrap());
        let before = tree(&old_cfg);
        let calls = std::cell::Cell::new(0);
        let flaky = |from: &Path, to: &Path| {
            calls.set(calls.get() + 1);
            if calls.get() > 1 { Err(std::io::Error::other("disk full")) } else { std::fs::copy(from, to).map(drop) }
        };
        let got = adopt_previous_with(f, &flaky);
        assert!(calls.get() > 1, "the failure must happen mid-copy");
        assert!(matches!(got.migration, Migration::Failed(_)));
        assert_eq!(got.config, Some(old_cfg.clone()));
        assert!(!new_cfg.exists() && staging_leftovers(&new_cfg) == 0);
        assert_eq!(tree(&old_cfg), before);
    }

    #[test]
    fn redirected_runs_never_touch_the_previous_folders() {
        let sb = Sandbox::new("redirect");
        sb.seed_old();
        let mut f = sb.folders();
        f.previous = Previous::default();
        assert_eq!(adopt_previous(f).migration, Migration::None);
    }

    #[test]
    fn legacy_folder_is_the_apps_old_folder() {
        if let Some(d) = legacy_settings_dir() {
            let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
            assert!(name == "scriptcraft" || name == "ScriptCraft", "{}", d.display());
        }
    }
}
