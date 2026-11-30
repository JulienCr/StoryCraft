//! `cargo xtask dist-windows`: the portable zip (a folder with `storycraft.exe` and its notices).
//!
//! No installer: unzip anywhere to install, delete the folder to uninstall. The zip never carries
//! a `portable` marker, so the app keeps its settings in the per-user folders.

use flate2::{Compression, Crc, write::DeflateEncoder};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Top-level folder inside the zip.
const FOLDER: &str = "StoryCraft";

/// Files copied from the repository root, as `(zip name, path under the root)`.
const NOTICES: &[(&str, &str)] = &[
    ("LISEZMOI.txt", "dist/windows/LISEZMOI.txt"),
    ("LICENSE-MIT", "LICENSE-MIT"),
    ("LICENSE-APACHE", "LICENSE-APACHE"),
    ("NOTICE", "NOTICE"),
    ("ATTRIBUTION.md", "ATTRIBUTION.md"),
    ("licences/OFL.txt", "crates/fonts/fonts/OFL.txt"),
    ("licences/OFL-NotoEmoji.txt", "crates/fonts/fonts/OFL-NotoEmoji.txt"),
    ("licences/OFL-SourceSerif4.txt", "crates/fonts/fonts/OFL-SourceSerif4.txt"),
];

/// One file of the zip: its name inside the archive and where its bytes come from.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub source: PathBuf,
}

/// The app version: the app crate's own `version`, else the workspace one it inherits.
pub fn app_version(root: &Path) -> Result<String, String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let find = |toml: &str| toml.lines().find_map(|l| l.trim().strip_prefix("version = \"").and_then(|r| r.split('"').next()).map(str::to_string));
    if let Some(v) = find(&read("apps/scriptcraft/Cargo.toml")?) {
        return Ok(v);
    }
    find(&read("Cargo.toml")?).ok_or_else(|| "no version found in Cargo.toml".to_string())
}

/// The archive's file name for `version`.
pub fn zip_name(version: &str) -> String {
    format!("{FOLDER}-{version}-windows-x64.zip")
}

/// The zip's content in a fixed order; fails naming every required file that is missing.
pub fn entries(root: &Path, exe: &Path) -> Result<Vec<Entry>, String> {
    let mut all = vec![Entry { name: format!("{FOLDER}/storycraft.exe"), source: exe.to_path_buf() }];
    all.extend(NOTICES.iter().map(|(n, p)| Entry { name: format!("{FOLDER}/{n}"), source: root.join(p) }));
    let missing: Vec<String> = all.iter().filter(|e| !e.source.is_file()).map(|e| e.source.display().to_string()).collect();
    if missing.is_empty() { Ok(all) } else { Err(format!("required files are missing:\n  {}", missing.join("\n  "))) }
}

/// Writes `entries` as a zip (deflate, fixed timestamp, so the same input gives the same bytes).
pub fn write_zip(entries: &[Entry], out: &Path) -> Result<(), String> {
    const DOS_DATE_1980: u16 = 0x21;
    let mut buf: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for e in entries {
        let data = std::fs::read(&e.source).map_err(|x| format!("{}: {x}", e.source.display()))?;
        let mut crc = Crc::new();
        crc.update(&data);
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&data).map_err(|x| x.to_string())?;
        let packed = enc.finish().map_err(|x| x.to_string())?;
        let too_big = |n: usize| u32::try_from(n).map_err(|_| format!("{} is too large for a zip", e.name));
        let (csize, usize_, offset) = (too_big(packed.len())?, too_big(data.len())?, too_big(buf.len())?);
        let name_len = u16::try_from(e.name.len()).map_err(|_| format!("{} is too long", e.name))?;
        // version needed 20, flags 0x0800 (UTF-8 names), method 8 (deflate), time 0.
        let common = |v: &mut Vec<u8>| {
            v.extend_from_slice(&[20, 0, 0x00, 0x08, 8, 0, 0, 0]);
            v.extend_from_slice(&DOS_DATE_1980.to_le_bytes());
            v.extend_from_slice(&crc.sum().to_le_bytes());
            v.extend_from_slice(&csize.to_le_bytes());
            v.extend_from_slice(&usize_.to_le_bytes());
            v.extend_from_slice(&name_len.to_le_bytes());
        };
        buf.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common(&mut buf);
        buf.extend_from_slice(&[0, 0]);
        buf.extend_from_slice(e.name.as_bytes());
        buf.extend_from_slice(&packed);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&[20, 0]);
        common(&mut central);
        // extra, comment, disk, internal attributes (2 bytes each), external attributes (4 bytes).
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(e.name.as_bytes());
    }
    let count = u16::try_from(entries.len()).map_err(|_| "too many entries".to_string())?;
    let central_len = u32::try_from(central.len()).map_err(|_| "zip too large".to_string())?;
    let central_at = u32::try_from(buf.len()).map_err(|_| "zip too large".to_string())?;
    buf.extend_from_slice(&central);
    buf.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    buf.extend_from_slice(&[0; 4]);
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&central_len.to_le_bytes());
    buf.extend_from_slice(&central_at.to_le_bytes());
    buf.extend_from_slice(&[0, 0]);
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(out, buf).map_err(|e| format!("{}: {e}", out.display()))
}

/// Explicit target: it overrides `build.target` in the user's cargo config.
const TRIPLE: &str = "x86_64-pc-windows-msvc";

fn build_args(jobs: Option<&str>) -> Vec<&str> {
    let mut args = vec!["build", "--release", "-p", "scriptcraft", "--features", "claude-cli", "--target", TRIPLE];
    args.push("--message-format=json-render-diagnostics");
    if let Some(j) = jobs {
        args.extend(["-j", j]);
    }
    args
}

/// The `storycraft` executable path reported by cargo's JSON `compiler-artifact` messages.
fn exe_from_cargo_json(stdout: &str) -> Result<PathBuf, String> {
    stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|m| m["reason"] == "compiler-artifact" && m["target"]["name"] == "storycraft")
        .filter(|m| m["target"]["kind"].as_array().is_some_and(|k| k.iter().any(|x| x == "bin")))
        .find_map(|m| m["executable"].as_str().map(PathBuf::from))
        .ok_or_else(|| "cargo reported no `storycraft` executable artifact".to_string())
}

fn build_exe(root: &Path, jobs: Option<&str>) -> Result<PathBuf, String> {
    let args = build_args(jobs);
    eprintln!("$ cargo {}", args.join(" "));
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out =
        std::process::Command::new(cargo).args(&args).current_dir(root).stderr(std::process::Stdio::inherit()).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("cargo {} failed", args.join(" ")));
    }
    exe_from_cargo_json(&String::from_utf8_lossy(&out.stdout))
}

/// Builds the release binary, then the zip under `<target dir>/dist/`. `jobs` is passed to cargo.
pub fn dist_windows(root: &Path, jobs: Option<&str>) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("dist-windows builds storycraft.exe: run it on Windows".into());
    }
    let exe = build_exe(root, jobs)?;
    let list = entries(root, &exe)?;
    // Cargo resolves a relative CARGO_TARGET_DIR against its working directory, which is `root`.
    let target = root.join(std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into()));
    let out = target.join("dist").join(zip_name(&app_version(root)?));
    write_zip(&list, &out)?;
    let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    eprintln!("dist-windows: wrote {} ({size} bytes)", out.display());
    for e in &list {
        eprintln!("  {}", e.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_repo(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("xtask-dist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (_, p) in NOTICES {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, format!("notice {p}\n").repeat(50)).unwrap();
        }
        let exe = root.join("storycraft.exe");
        std::fs::write(&exe, b"MZ fake").unwrap();
        (root, exe)
    }

    /// Names in the zip's central directory, read back without any zip library.
    fn central_names(zip: &[u8]) -> Vec<String> {
        let u16_at = |i: usize| usize::from(u16::from_le_bytes([zip[i], zip[i + 1]]));
        let u32_at = |i: usize| u32::from_le_bytes([zip[i], zip[i + 1], zip[i + 2], zip[i + 3]]) as usize;
        let eocd = zip.len() - 22;
        assert_eq!(u32_at(eocd), 0x0605_4b50);
        let (count, mut at) = (u16_at(eocd + 10), u32_at(eocd + 16));
        let mut names = Vec::new();
        for _ in 0..count {
            assert_eq!(u32_at(at), 0x0201_4b50);
            let (n, extra, comment) = (u16_at(at + 28), u16_at(at + 30), u16_at(at + 32));
            names.push(String::from_utf8(zip[at + 46..at + 46 + n].to_vec()).unwrap());
            at += 46 + n + extra + comment;
        }
        names
    }

    #[test]
    fn the_zip_holds_the_exe_and_the_notices_in_one_folder_without_a_portable_marker() {
        let (root, exe) = fake_repo("layout");
        let out = root.join("out/z.zip");
        write_zip(&entries(&root, &exe).unwrap(), &out).unwrap();
        let names = central_names(&std::fs::read(&out).unwrap());
        assert_eq!(
            names,
            [
                "StoryCraft/storycraft.exe",
                "StoryCraft/LISEZMOI.txt",
                "StoryCraft/LICENSE-MIT",
                "StoryCraft/LICENSE-APACHE",
                "StoryCraft/NOTICE",
                "StoryCraft/ATTRIBUTION.md",
                "StoryCraft/licences/OFL.txt",
                "StoryCraft/licences/OFL-NotoEmoji.txt",
                "StoryCraft/licences/OFL-SourceSerif4.txt",
            ]
        );
        assert!(!names.iter().any(|n| n.ends_with("/portable")), "a portable marker would move the settings next to the exe");
        // Deterministic: the same input gives the same bytes.
        let again = root.join("out/z2.zip");
        write_zip(&entries(&root, &exe).unwrap(), &again).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&again).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_entry_inflates_back_to_its_source_with_matching_crc_and_sizes() {
        use flate2::read::DeflateDecoder;
        use std::io::Read;
        let (root, exe) = fake_repo("roundtrip");
        let list = entries(&root, &exe).unwrap();
        let out = root.join("out/rt.zip");
        write_zip(&list, &out).unwrap();
        let zip = std::fs::read(&out).unwrap();
        let u16_at = |i: usize| usize::from(u16::from_le_bytes([zip[i], zip[i + 1]]));
        let u32_at = |i: usize| u32::from_le_bytes([zip[i], zip[i + 1], zip[i + 2], zip[i + 3]]);
        let mut at = 0;
        for e in &list {
            assert_eq!(u32_at(at), 0x0403_4b50, "{}: local header signature", e.name);
            let (crc, csize, size) = (u32_at(at + 14), u32_at(at + 18) as usize, u32_at(at + 22) as usize);
            let data_at = at + 30 + u16_at(at + 26) + u16_at(at + 28);
            assert_eq!(&zip[at + 30..at + 30 + u16_at(at + 26)], e.name.as_bytes());
            let mut inflated = Vec::new();
            DeflateDecoder::new(&zip[data_at..data_at + csize]).read_to_end(&mut inflated).unwrap();
            assert_eq!(inflated, std::fs::read(&e.source).unwrap(), "{}: content", e.name);
            assert_eq!(inflated.len(), size, "{}: stored size", e.name);
            let mut sum = Crc::new();
            sum.update(&inflated);
            assert_eq!(sum.sum(), crc, "{}: stored CRC-32", e.name);
            at = data_at + csize;
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_exe_path_comes_from_the_storycraft_bin_artifact() {
        let json = [
            r#"{"reason":"compiler-artifact","target":{"name":"serde","kind":["lib"]},"executable":null}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"storycraft","kind":["bin"]},"executable":"C:/t/x86_64-pc-windows-msvc/release/storycraft.exe"}"#,
            r#"{"reason":"build-finished","success":true}"#,
        ]
        .join("
");
        assert_eq!(exe_from_cargo_json(&json).unwrap(), PathBuf::from("C:/t/x86_64-pc-windows-msvc/release/storycraft.exe"));
        let none = r#"{"reason":"compiler-artifact","target":{"name":"other","kind":["bin"]},"executable":"C:/o.exe"}"#;
        assert!(exe_from_cargo_json(none).unwrap_err().contains("storycraft"));
        assert!(exe_from_cargo_json("not json").is_err());
        let args = build_args(Some("4"));
        assert!(args.windows(2).any(|w| w == ["--target", TRIPLE]));
        assert!(args.contains(&"--message-format=json-render-diagnostics"));
    }

    #[test]
    fn a_missing_required_file_fails_and_names_it() {
        let (root, exe) = fake_repo("missing");
        std::fs::remove_file(root.join("NOTICE")).unwrap();
        let err = entries(&root, &exe).unwrap_err();
        assert!(err.contains("NOTICE"), "{err}");
        std::fs::remove_file(&exe).unwrap();
        assert!(entries(&root, &exe).unwrap_err().contains("storycraft.exe"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_version_comes_from_the_workspace_when_the_app_inherits_it() {
        let (root, _) = fake_repo("version");
        std::fs::create_dir_all(root.join("apps/scriptcraft")).unwrap();
        std::fs::write(root.join("apps/scriptcraft/Cargo.toml"), "[package]\nversion.workspace = true\n").unwrap();
        std::fs::write(root.join("Cargo.toml"), "[workspace.package]\nversion = \"1.2.3\"\n").unwrap();
        assert_eq!(app_version(&root).unwrap(), "1.2.3");
        std::fs::write(root.join("apps/scriptcraft/Cargo.toml"), "[package]\nversion = \"9.9.9\"\n").unwrap();
        assert_eq!(app_version(&root).unwrap(), "9.9.9");
        assert_eq!(zip_name("0.5.0"), "StoryCraft-0.5.0-windows-x64.zip");
        let _ = std::fs::remove_dir_all(&root);
    }
}
