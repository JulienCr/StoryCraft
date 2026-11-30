//! Opening and saving Fountain through the real commands (ADR-002 sections 6 to 8, SC-007b).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use scriptcraft_doc::Pos;
use serde_json::{Value, json};

use crate::fountain_file::Pending;
use crate::{CmdError, Selection, Session};

const NIGHT: &str = "Title: Night Shift\nAuthor: Jo\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee. /* check the mug */\n\n\
/* Cut scene:\n\nINT. GARAGE - DAY\n\nNobody is here.\n*/\n\nMARTA\n(tired)\nIs it morning yet?\n\nDAN\nNot yet.\n\n\
EXT. STREET - DAWN\n\nThe sun rises.\n";

static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("storycraft-fountain-it-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, bytes).unwrap();
        p
    }
    fn pristine(&self) -> PathBuf {
        self.0.join("pristine")
    }
    fn session(&self) -> Session {
        let mut s = Session::new(scriptcraft_doc::Script::new());
        s.pristine_dir = Some(self.pristine());
        s
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn path_str(p: &Path) -> String {
    p.display().to_string()
}

fn open(s: &mut Session, p: &Path) -> Value {
    run(s, "file.open", json!({"path": path_str(p)}))
}

fn save(s: &mut Session, extra: Value) -> Result<Value, CmdError> {
    s.run("file.save", &extra)
}

/// Type `text` at the end of the first paragraph that contains `needle`.
fn append(s: &mut Session, needle: &str, text: &str) {
    let i = s.script.paras.iter().position(|p| p.text.contains(needle)).unwrap_or_else(|| panic!("no paragraph contains {needle:?}"));
    s.sel = Selection::caret(Pos::new(i, s.script.paras[i].text.len()));
    run(s, "text.insert", json!({"text": text}));
}

fn pending(s: &Session) -> &Pending {
    s.pending.as_ref().expect("a pending state")
}

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

/// Make the file look old, so that a rewrite (even of identical bytes) shows in its mtime.
fn age(p: &Path) -> SystemTime {
    let t = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    fs::metadata(p).unwrap().modified().unwrap()
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).unwrap().modified().unwrap()
}

fn stored_originals_path(dir: &Dir, original: &Path) -> PathBuf {
    storycraft_fs::PristineStore::new(dir.pristine()).original_path(original)
}

fn stored_originals(dir: &Dir) -> Vec<PathBuf> {
    storycraft_fs::PristineStore::new(dir.pristine()).list().unwrap().into_iter().map(|e| e.copy).collect()
}

#[test]
fn unmodified_fountain_is_not_rewritten() {
    for (label, bytes) in [("lf", NIGHT.as_bytes().to_vec()), ("crlf+bom", [b"\xEF\xBB\xBF".as_slice(), crlf(NIGHT).as_bytes()].concat())] {
        let d = Dir::new();
        let p = d.file("night.fountain", &bytes);
        let before = age(&p);
        let mut s = d.session();
        open(&mut s, &p);
        let r = save(&mut s, json!({})).unwrap();
        assert_eq!(r["written"], false, "{label}");
        assert_eq!(fs::read(&p).unwrap(), bytes, "{label}");
        assert_eq!(mtime(&p), before, "{label}: the file was touched");
        // An edit that is undone leaves nothing to write either.
        append(&mut s, "Not yet", " Really.");
        assert!(s.dirty);
        assert!(s.undo());
        save(&mut s, json!({})).unwrap();
        assert_eq!(mtime(&p), before, "{label}: undo then save touched the file");
        assert!(!s.dirty, "{label}");
        assert!(stored_originals(&d).is_empty(), "{label}");
    }
}

#[test]
fn edit_one_line_patches_only_that_block() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "Not yet", " Soon.");
    let r = save(&mut s, json!({})).unwrap();
    assert_eq!(r["outcome"], "patch");
    assert_eq!(r["rewrittenBlocks"], 1);
    let out = fs::read_to_string(&p).unwrap();
    assert_eq!(out, NIGHT.replace("Not yet.", "Not yet. Soon."), "everything but the edited line must stay byte for byte");
    assert!(!s.dirty);
    // The refreshed source makes the next save a patch again.
    append(&mut s, "sun rises", " Slowly.");
    save(&mut s, json!({})).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), NIGHT.replace("Not yet.", "Not yet. Soon.").replace("rises.", "rises. Slowly."));
}

#[test]
fn crlf_file_stays_crlf_after_an_edit() {
    let d = Dir::new();
    let p = d.file("night.fountain", crlf(NIGHT).as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "Is it morning", " Or not.");
    save(&mut s, json!({})).unwrap();
    let out = fs::read(&p).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), crlf(&NIGHT.replace("yet?", "yet? Or not.")));
}

#[test]
fn bom_is_kept_after_an_edit() {
    let d = Dir::new();
    let bytes = [b"\xEF\xBB\xBF".as_slice(), NIGHT.as_bytes()].concat();
    let p = d.file("night.fountain", &bytes);
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "sun rises", " Slowly.");
    save(&mut s, json!({})).unwrap();
    let out = fs::read(&p).unwrap();
    assert!(out.starts_with(b"\xEF\xBB\xBF"), "the BOM was dropped");
    assert!(!out[3..].starts_with(b"\xEF\xBB\xBF"));
    assert_eq!(&out[3..], NIGHT.replace("rises.", "rises. Slowly.").as_bytes());
}

#[test]
fn bom_file_opens_with_its_title_page() {
    let d = Dir::new();
    let p = d.file("night.fountain", &[b"\xEF\xBB\xBF".as_slice(), NIGHT.as_bytes()].concat());
    let mut s = d.session();
    open(&mut s, &p);
    assert_eq!(s.script.title.title, "Night Shift");
    assert_eq!(s.script.title.author, "Jo");
    // Text that carries the BOM as a character (an agent, a browser) reads the same.
    run(&mut s, "document.setFountain", json!({"text": format!("\u{feff}{NIGHT}")}));
    assert_eq!(s.script.title.title, "Night Shift");
}

#[test]
fn boneyard_survives_save_through_the_app() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "pours coffee", " Slowly.");
    append(&mut s, "sun rises", " Slowly.");
    save(&mut s, json!({})).unwrap();
    let out = fs::read_to_string(&p).unwrap();
    assert!(out.contains("/* Cut scene:\n\nINT. GARAGE - DAY\n\nNobody is here.\n*/"), "the commented-out scene vanished:\n{out}");
    assert!(out.contains("check the mug"), "the inline comment vanished:\n{out}");
    assert!(out.contains("Slowly."));
}

#[test]
fn unclosed_boneyard_warns_on_open_and_tail_survives_save() {
    let src = "INT. A - DAY\n\nOne.\n\nTwo /* oops\n\nThree.\n\nFour.\n";
    let d = Dir::new();
    let p = d.file("a.fountain", src.as_bytes());
    let mut s = d.session();
    let r = open(&mut s, &p);
    assert_eq!(r["warnings"][0], json!({"kind": "unclosedRegion", "region": "boneyard", "line": 5}));
    assert!(s.status.contains("line 5") && s.status.contains("never closed"), "{}", s.status);
    append(&mut s, "One", " edited");
    save(&mut s, json!({})).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), src.replace("One.", "One. edited"));
    // Editing the paragraph that holds the opener would drop the tail: it must ask first.
    append(&mut s, "Two", " more");
    let e = save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::Fallback { losses, .. } if losses.unclosed_regions.len() == 1), "{e}");
    assert_eq!(fs::read_to_string(&p).unwrap(), src.replace("One.", "One. edited"), "nothing may be written before the confirmation");
}

#[test]
fn misaligned_or_title_edit_requires_confirmation_and_writes_pristine_copy_first() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "title.set", json!({"field": "author", "value": "Someone Else"}));
    let e = save(&mut s, json!({})).unwrap_err();
    let Pending::Fallback { losses, reason, .. } = pending(&s) else { panic!("{:?}", s.pending) };
    assert!(losses.boneyards >= 2, "{losses:?}");
    assert!(reason.contains("title page"), "{reason}");
    assert!(e.to_string().contains("allowLossy"), "{e}");
    assert_eq!(fs::read(&p).unwrap(), NIGHT.as_bytes(), "refused: nothing is written");
    assert!(s.dirty);
    assert!(stored_originals(&d).is_empty());

    // The copy exists before the file is replaced: crash right before the rename.
    let crash = storycraft_fs::fault::crash_after_on(storycraft_fs::Stage::TempSynced, "night.fountain");
    assert!(save(&mut s, json!({"allowLossy": true})).is_err());
    drop(crash);
    assert_eq!(fs::read(&p).unwrap(), NIGHT.as_bytes());
    assert_eq!(fs::read(&stored_originals(&d)[0]).unwrap(), NIGHT.as_bytes());

    let r = save(&mut s, json!({"allowLossy": true})).unwrap();
    assert_eq!(r["outcome"], "fallback");
    assert!(!fs::read_to_string(&p).unwrap().contains("check the mug"), "the full rewrite drops comments");
    assert_eq!(fs::read(&stored_originals(&d)[0]).unwrap(), NIGHT.as_bytes());
}

#[test]
fn pristine_copy_survives_more_than_five_saves() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "title.set", json!({"field": "author", "value": "Someone Else"}));
    save(&mut s, json!({"allowLossy": true})).unwrap();
    for i in 0..8 {
        append(&mut s, "sun rises", &format!(" {i}"));
        save(&mut s, json!({})).unwrap();
    }
    // A second lossy save must not replace the copy with the file that is already normalized.
    run(&mut s, "title.set", json!({"field": "author", "value": "Third Name"}));
    save(&mut s, json!({"allowLossy": true})).unwrap();
    let copies = stored_originals(&d);
    assert_eq!(copies.len(), 1);
    assert_eq!(fs::read(&copies[0]).unwrap(), NIGHT.as_bytes());
}

#[test]
fn pending_tracked_changes_are_not_accepted_by_a_fountain_save() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "track.toggle", json!({"on": true}));
    append(&mut s, "Not yet", " Soon.");
    let changes = |s: &Session| s.script.paras.iter().map(|p| p.changes.len()).sum::<usize>();
    assert!(changes(&s) > 0);
    let e = save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::NativeFields { native, .. } if native.pending_changes > 0), "{e}");
    assert_eq!(fs::read(&p).unwrap(), NIGHT.as_bytes());
    save(&mut s, json!({"allowNative": true})).unwrap();
    assert!(changes(&s) > 0, "a Fountain save must not accept or reject tracked changes");
    assert!(fs::read_to_string(&p).unwrap().contains("Not yet. Soon."));
}

#[test]
fn native_fields_warn_before_a_fountain_save() {
    let d = Dir::new();
    let mut s = Session::new(crate::sample::script());
    s.pristine_dir = Some(d.pristine());
    s.script.paras[1].page_lock = vec!["12".into()];
    let target = d.0.join("out.fountain");
    let e = s.run("file.saveAs", &json!({"path": path_str(&target)})).unwrap_err();
    assert!(matches!(pending(&s), Pending::NativeFields { native, .. } if native.locked_pages == 1), "{e}");
    assert!(!target.exists());
    run(&mut s, "file.saveAs", json!({"path": path_str(&target), "allowNative": true}));
    assert!(target.exists());
}

#[test]
fn invalid_utf8_is_never_reinterpreted_silently() {
    let d = Dir::new();
    // Valid UTF-8 text, then one isolated Latin-1 byte: a Latin-1 reading would turn every
    // "é" before it into "Ã©".
    let bytes = [NIGHT.as_bytes(), "Ok é and ".as_bytes(), b"bad \xE9\n"].concat();
    let p = d.file("mixed.fountain", &bytes);
    let mut s = Session::sample();
    let before = s.script.clone();
    let e = s.run("file.open", &json!({"path": path_str(&p)})).unwrap_err();
    assert!(e.to_string().contains("not valid UTF-8"), "{e}");
    assert!(matches!(pending(&s), Pending::Encoding { byte: 0xE9, .. }));
    assert_eq!(s.script, before, "a refused open leaves the open script alone");
    // The browser and drop path refuses too.
    let e = s.run("file.load", &json!({"name": "mixed.fountain", "data": crate::b64::encode(&bytes)})).unwrap_err();
    assert!(e.to_string().contains("not valid UTF-8"), "{e}");
    assert_eq!(s.script, before);
}

#[test]
fn latin1_file_keeps_its_encoding_or_asks() {
    let d = Dir::new();
    let src = "INT. CAFE - JOUR\n\nLe caf\u{e9} est ferm\u{e9}.\n\nMARTA\nBonjour.\n";
    let bytes: Vec<u8> = src.chars().map(|c| c as u8).collect();
    let p = d.file("cafe.fountain", &bytes);
    let mut s = d.session();
    let e = s.run("file.open", &json!({"path": path_str(&p)})).unwrap_err();
    assert!(e.to_string().contains("encoding"), "{e}");
    run(&mut s, "file.open", json!({"path": path_str(&p), "encoding": "latin1"}));
    assert!(s.script.paras.iter().any(|p| p.text.contains("caf\u{e9}")));

    append(&mut s, "Bonjour", " \u{e0} tous.");
    save(&mut s, json!({})).unwrap();
    let expected: Vec<u8> = src.replace("Bonjour.", "Bonjour. \u{e0} tous.").chars().map(|c| c as u8).collect();
    assert_eq!(fs::read(&p).unwrap(), expected, "the file must stay Latin-1");

    // A character Latin-1 cannot hold: ask, never write.
    append(&mut s, "Bonjour", " \u{20ac}");
    save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::EncodingConvert { unrepresentable, .. } if unrepresentable == &vec!['\u{20ac}']));
    assert_eq!(fs::read(&p).unwrap(), expected);
    let r = save(&mut s, json!({"convertTo": "utf-8"})).unwrap();
    assert_eq!(r["outcome"], "patch");
    assert!(fs::read_to_string(&p).unwrap().contains("Bonjour. \u{e0} tous. \u{20ac}"));
    assert_eq!(fs::read(&stored_originals(&d)[0]).unwrap(), expected, "the Latin-1 original is kept");
}

#[test]
fn external_change_is_detected_before_overwrite() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    let theirs = NIGHT.replace("The sun rises.", "The sun rises. (added elsewhere)");
    fs::write(&p, &theirs).unwrap();
    append(&mut s, "Not yet", " Soon.");
    let e = save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::ExternalChange { .. }), "{e}");
    assert_eq!(fs::read_to_string(&p).unwrap(), theirs, "last writer must not win silently");
    assert!(s.dirty);

    run(&mut s, "file.save", json!({"overwriteExternal": true}));
    let out = fs::read_to_string(&p).unwrap();
    assert!(out.contains("Not yet. Soon."));
    let kept: Vec<_> = fs::read_dir(d.pristine()).unwrap().flatten().flat_map(|e| fs::read_dir(e.path()).unwrap().flatten()).collect();
    let external = kept.iter().find(|e| e.file_name().to_string_lossy().starts_with("external-")).expect("the other version is kept");
    assert_eq!(fs::read_to_string(external.path()).unwrap(), theirs);
}

#[test]
fn crash_between_tmp_write_and_rename_leaves_the_original_intact() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "Not yet", " Soon.");
    for stage in [storycraft_fs::Stage::TempWritten, storycraft_fs::Stage::TempSynced] {
        let crash = storycraft_fs::fault::crash_after(stage);
        assert!(save(&mut s, json!({})).is_err(), "{stage:?}");
        drop(crash);
        assert_eq!(fs::read(&p).unwrap(), NIGHT.as_bytes(), "{stage:?}");
        assert!(s.dirty, "{stage:?}: a failed save must not clear the dirty flag");
    }
    // The session recovers: the same save now succeeds from the unchanged source.
    save(&mut s, json!({})).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), NIGHT.replace("Not yet.", "Not yet. Soon."));
}

#[test]
fn set_fountain_replacement_yields_a_patch_not_a_full_rewrite() {
    let d = Dir::new();
    let bytes = [b"\xEF\xBB\xBF".as_slice(), crlf(NIGHT).as_bytes()].concat();
    let p = d.file("night.fountain", &bytes);
    let mut s = d.session();
    open(&mut s, &p);
    let text = run(&mut s, "document.fountain", json!({}))["text"].as_str().unwrap().to_string();
    assert!(!text.contains("check the mug"), "the exported text has no comments: an agent round-trips without them");
    run(&mut s, "document.setFountain", json!({"text": text.replace("Not yet.", "Not yet, not at all.")}));
    let r = save(&mut s, json!({})).unwrap();
    assert_eq!(r["outcome"], "patch");
    let out = fs::read(&p).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), format!("\u{feff}{}", crlf(&NIGHT.replace("Not yet.", "Not yet, not at all."))));
}

#[test]
fn set_fountain_text_is_the_source_when_there_is_none() {
    let d = Dir::new();
    let mut s = d.session();
    let text = "INT. A - DAY\n\nOne. /* keep */\n\nTwo.\n";
    run(&mut s, "document.setFountain", json!({"text": text}));
    let target = d.0.join("a.fountain");
    let r = run(&mut s, "file.saveAs", json!({"path": path_str(&target)}));
    assert_eq!(r["written"], true);
    assert_eq!(fs::read_to_string(&target).unwrap(), text, "an unedited agent text is saved as given");
}

#[test]
fn save_as_a_new_fountain_patches_from_the_open_source() {
    let d = Dir::new();
    let p = d.file("night.fountain", crlf(NIGHT).as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "Not yet", " Soon.");
    let copy = d.0.join("copy.fountain");
    let r = run(&mut s, "file.saveAs", json!({"path": path_str(&copy)}));
    assert_eq!(r["outcome"], "patch");
    assert_eq!(fs::read_to_string(&copy).unwrap(), crlf(&NIGHT.replace("Not yet.", "Not yet. Soon.")));
    assert_eq!(fs::read(&p).unwrap(), crlf(NIGHT).as_bytes(), "the original is not touched by a Save As");
    assert_eq!(s.path.as_deref(), Some(copy.as_path()));
    // Unedited, the copy is the source bytes.
    let again = d.0.join("again.fountain");
    run(&mut s, "file.saveAs", json!({"path": path_str(&again)}));
    assert_eq!(fs::read(&again).unwrap(), fs::read(&copy).unwrap());
}

#[test]
fn a_new_script_saves_normalized_then_patches() {
    let d = Dir::new();
    let mut s = d.session();
    run(&mut s, "file.sample", json!({}));
    let target = d.0.join("sample.fountain");
    s.app_spell_lang = "en".into();
    let r = run(&mut s, "file.saveAs", json!({"path": path_str(&target)}));
    assert_eq!(r["outcome"], "new");
    assert!(r["report"].is_object());
    let first = fs::read(&target).unwrap();
    let t = age(&target);
    save(&mut s, json!({})).unwrap();
    assert_eq!(mtime(&target), t, "the second save has nothing to write");
    assert_eq!(fs::read(&target).unwrap(), first);
}

#[test]
fn a_recovered_script_is_patched_onto_the_file_on_disk() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    let mut recovered = s.script.clone();
    let i = recovered.paras.iter().position(|p| p.text.contains("Not yet")).unwrap();
    recovered.paras[i].text.push_str(" Soon.");
    // What the app does when it offers a recovery copy.
    s.replace_script(recovered);
    s.path = Some(p.clone());
    s.dirty = true;
    assert!(s.source.is_none());
    save(&mut s, json!({})).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), NIGHT.replace("Not yet.", "Not yet. Soon."));
}

fn kind_count(report: &serde_json::Value, kind: &str) -> u64 {
    report["items"].as_array().unwrap().iter().find(|i| i["kind"] == kind).map_or(0, |i| i["count"].as_u64().unwrap())
}

#[test]
fn export_fountain_reports_what_is_not_included() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    s.script.paras[2].page_lock = vec!["3".into()];
    let out = d.0.join("export.fountain");
    let dry = run(&mut s, "file.exportFountain", json!({"path": path_str(&out), "dryRun": true}));
    assert_eq!(kind_count(&dry["report"], "lockedPagesDropped"), 1);
    assert!(!out.exists(), "a dry run writes nothing");
    let r = run(&mut s, "file.exportFountain", json!({"path": path_str(&out)}));
    assert_eq!(kind_count(&r["report"], "lockedPagesDropped"), 1);
    let text = fs::read_to_string(&out).unwrap();
    assert!(!text.contains("check the mug") && !text.contains('\r'), "an export is the canonical write");
    assert_eq!(fs::read(&p).unwrap(), NIGHT.as_bytes());
    assert!(s.has_source_for(&p), "an export does not move the session to the exported file");
}

#[test]
fn exporting_over_the_open_file_keeps_its_original_first() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    let dry = run(&mut s, "file.exportFountain", json!({"path": path_str(&p), "dryRun": true}));
    let kept = stored_originals_path(&d, &p);
    assert_eq!(dry["willKeep"], json!([path_str(&kept)]), "the dialog can say where the original goes");
    assert!(!d.pristine().exists(), "a dry run creates nothing");
    let r = run(&mut s, "file.exportFountain", json!({"path": path_str(&p)}));
    assert!(!fs::read_to_string(&p).unwrap().contains("check the mug"));
    assert_eq!(fs::read(&stored_originals(&d)[0]).unwrap(), NIGHT.as_bytes());
    assert_eq!(r["pristine"], path_str(&kept), "an export that keeps a copy says where");
    assert!(s.status.contains(&path_str(&kept)), "{}", s.status);
}

#[test]
fn exporting_onto_an_externally_changed_open_file_is_refused() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    let theirs = NIGHT.replace("The sun rises.", "The sun rises. (added elsewhere)");
    fs::write(&p, &theirs).unwrap();
    let e = s.run("file.exportFountain", &json!({"path": path_str(&p)})).unwrap_err();
    assert!(matches!(pending(&s), Pending::ExternalChange { .. }), "{e}");
    assert_eq!(fs::read_to_string(&p).unwrap(), theirs, "their version must survive a refused export");
    assert!(stored_originals(&d).is_empty());

    let r = run(&mut s, "file.exportFountain", json!({"path": path_str(&p), "overwriteExternal": true}));
    assert!(!fs::read_to_string(&p).unwrap().contains("added elsewhere"));
    let external: Vec<_> = fs::read_dir(d.pristine()).unwrap().flatten().flat_map(|e| fs::read_dir(e.path()).unwrap().flatten()).collect();
    let theirs_copy = external.iter().find(|e| e.file_name().to_string_lossy().starts_with("external-")).expect("their version is kept");
    assert_eq!(fs::read_to_string(theirs_copy.path()).unwrap(), theirs);
    assert!(r["pristine"].is_string());
}

#[test]
fn overwriting_an_external_change_with_an_unchanged_script_still_writes_and_keeps_theirs() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    let theirs = NIGHT.replace("The sun rises.", "The sun rises. (added elsewhere)");
    fs::write(&p, &theirs).unwrap();
    save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::ExternalChange { .. }));
    let r = run(&mut s, "file.save", json!({"overwriteExternal": true}));
    assert_eq!(r["written"], true);
    assert_eq!(fs::read_to_string(&p).unwrap(), NIGHT, "the session's version is on disk, not reported as saved");
    let kept: Vec<_> = fs::read_dir(d.pristine()).unwrap().flatten().flat_map(|e| fs::read_dir(e.path()).unwrap().flatten()).collect();
    let external = kept.iter().find(|e| e.file_name().to_string_lossy().starts_with("external-")).expect("their version is kept");
    assert_eq!(fs::read_to_string(external.path()).unwrap(), theirs);
}

#[test]
fn saving_an_unchanged_script_recreates_a_deleted_file() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    fs::remove_file(&p).unwrap();
    let r = save(&mut s, json!({})).unwrap();
    assert_eq!(r["written"], true);
    assert_eq!(fs::read_to_string(&p).unwrap(), NIGHT);
    assert!(!s.dirty);
}

#[test]
fn a_save_after_exporting_over_the_open_file_is_not_an_external_change() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "file.exportFountain", json!({"path": path_str(&p)}));
    let exported = fs::read_to_string(&p).unwrap();
    assert!(!exported.contains("check the mug"));
    append(&mut s, "Not yet", " Soon.");
    let r = run(&mut s, "file.save", json!({}));
    assert_eq!(r["written"], true);
    let out = fs::read_to_string(&p).unwrap();
    assert!(out.contains("Not yet. Soon."));
    assert!(!out.contains("check the mug"), "the export's removals are not patched back from the old bytes");
}

#[test]
fn a_refused_lossy_save_says_where_the_original_will_go() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "title.set", json!({"field": "author", "value": "Someone Else"}));
    let e = save(&mut s, json!({})).unwrap_err();
    assert!(e.to_string().contains(&path_str(&stored_originals_path(&d, &p))), "{e}");
    assert!(!d.pristine().exists(), "refusing creates nothing");
}

#[test]
fn save_as_over_another_file_keeps_what_it_held() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let other = d.file(
        "other.fountain",
        b"Something else entirely.
",
    );
    let mut s = d.session();
    open(&mut s, &p);
    let r = run(&mut s, "file.saveAs", json!({"path": path_str(&other)}));
    assert!(r["pristine"].is_string());
    let kept: Vec<_> = fs::read_dir(d.pristine()).unwrap().flatten().flat_map(|e| fs::read_dir(e.path()).unwrap().flatten()).collect();
    assert_eq!(
        fs::read(kept[0].path()).unwrap(),
        b"Something else entirely.
"
    );
}

#[test]
fn file_load_keeps_the_dropped_bytes_as_the_source() {
    let d = Dir::new();
    let mut s = d.session();
    let r = run(&mut s, "file.load", json!({"name": "night.fountain", "data": crate::b64::encode(crlf(NIGHT).as_bytes())}));
    assert_eq!(r["paragraphs"].as_u64().unwrap() as usize, s.script.paras.len());
    let target = d.0.join("dropped.fountain");
    run(&mut s, "file.saveAs", json!({"path": path_str(&target)}));
    assert_eq!(fs::read(&target).unwrap(), crlf(NIGHT).as_bytes());
}

/// Issue #22: the placeholder paragraph of an empty document cannot carry a bookmark into a file.
#[test]
fn a_bookmark_on_an_empty_paragraph_asks_before_a_fountain_save() {
    let d = Dir::new();
    let p = d.file("empty.fountain", b"");
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "bookmark.add", json!({"name": "Fog"}));
    assert!(s.dirty);
    let e = save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::NativeFields { native, .. } if native.board_on_empty_paragraphs == 1), "{e}");
    assert!(s.dirty, "the bookmark is not saved: the document must stay dirty until the author decides");
    assert_eq!(fs::read(&p).unwrap(), b"");
}

fn copies_in_pristine(d: &Dir) -> Vec<PathBuf> {
    fs::read_dir(d.pristine()).unwrap().flatten().flat_map(|e| fs::read_dir(e.path()).unwrap().flatten()).map(|e| e.path()).collect()
}

#[test]
fn overwrite_external_reports_both_the_original_and_their_version() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "title.set", json!({"field": "author", "value": "Someone Else"}));
    let theirs = NIGHT.replace("The sun rises.", "The sun rises. (added elsewhere)");
    fs::write(&p, &theirs).unwrap();
    let r = run(&mut s, "file.save", json!({"overwriteExternal": true, "allowLossy": true}));
    let kept: Vec<String> = r["kept"].as_array().expect("every kept copy is listed").iter().map(|v| v.as_str().unwrap().to_string()).collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert!(kept.contains(&path_str(&stored_originals_path(&d, &p))));
    assert!(kept.iter().any(|k| fs::read_to_string(k).is_ok_and(|t| t == theirs)), "their version is named");
    assert_eq!(r["pristine"], path_str(&stored_originals_path(&d, &p)), "pristine stays the original copy");
    assert!(kept.iter().all(|k| s.status.contains(k.as_str())), "{}", s.status);
}

#[test]
fn exporting_over_another_existing_file_keeps_what_it_held() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let other = d.file("other.fountain", b"Something else entirely.\n");
    let mut s = d.session();
    open(&mut s, &p);
    let r = run(&mut s, "file.exportFountain", json!({"path": path_str(&other)}));
    let kept = r["kept"].as_array().expect("the kept copy is reported");
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(kept[0].as_str().unwrap()).unwrap(), b"Something else entirely.\n");
    assert!(kept[0].as_str().unwrap().contains("external-"));
    assert!(s.status.contains(kept[0].as_str().unwrap()), "{}", s.status);
    assert!(fs::read_to_string(&other).unwrap().contains("Not yet."));
    assert!(s.has_source_for(&p), "the session stays on the open file");
}

#[test]
fn exporting_over_another_file_dry_run_reports_what_would_be_kept_and_creates_nothing() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let other = d.file("other.fountain", b"Something else entirely.\n");
    let mut s = d.session();
    open(&mut s, &p);
    let dry = run(&mut s, "file.exportFountain", json!({"path": path_str(&other), "dryRun": true}));
    let would = dry["willKeep"].as_array().expect("the dry run lists the copies").clone();
    assert_eq!(would.len(), 1);
    assert!(!d.pristine().exists(), "a dry run creates nothing");
    assert_eq!(fs::read(&other).unwrap(), b"Something else entirely.\n");
    let r = run(&mut s, "file.exportFountain", json!({"path": path_str(&other)}));
    assert_eq!(r["kept"], json!(would), "the real run keeps exactly what the dry run announced");
    assert!(copies_in_pristine(&d).iter().any(|c| path_str(c) == would[0].as_str().unwrap()));
}

#[test]
fn export_dry_run_over_an_externally_changed_open_file_lists_what_the_real_run_keeps() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    fs::write(&p, NIGHT.replace("The sun rises.", "The sun rises. (added elsewhere)")).unwrap();
    let dry = run(&mut s, "file.exportFountain", json!({"path": path_str(&p), "overwriteExternal": true, "dryRun": true}));
    assert_eq!(dry["willKeep"].as_array().unwrap().len(), 2);
    assert!(!d.pristine().exists(), "a dry run creates nothing");
    let real = run(&mut s, "file.exportFountain", json!({"path": path_str(&p), "overwriteExternal": true}));
    assert_eq!(dry["willKeep"], real["kept"]);
}

/// Runs `edit` inside the window between the temp fsync and the rename of the next write.
fn in_write_window(edit: impl FnOnce(&Path) + 'static) {
    crate::fountain_file::IN_WRITE_WINDOW.with(|h| *h.borrow_mut() = Some(Box::new(edit)));
}

fn no_temp_left(d: &Dir) {
    let left: Vec<_> = fs::read_dir(&d.0).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".sc-tmp")).collect();
    assert!(left.is_empty(), "temp files left: {left:?}");
}

const THEIRS: &[u8] = b"INT. THEIRS - DAY\n\nTheirs.\n";

#[test]
fn an_external_edit_inside_the_write_window_is_not_overwritten_by_a_save() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "Not yet", " Soon.");
    in_write_window(|path| fs::write(path, THEIRS).unwrap());
    save(&mut s, json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::ExternalChange { .. }));
    assert_eq!(fs::read(&p).unwrap(), THEIRS, "the external bytes survive");
    no_temp_left(&d);
    assert!(s.dirty, "nothing is marked saved");
}

#[test]
fn an_external_edit_inside_the_write_window_is_not_overwritten_by_an_export() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    in_write_window(|path| fs::write(path, THEIRS).unwrap());
    s.run("file.exportFountain", &json!({"path": path_str(&p)})).unwrap_err();
    assert!(matches!(pending(&s), Pending::ExternalChange { .. }));
    assert_eq!(fs::read(&p).unwrap(), THEIRS);
    no_temp_left(&d);
}

#[test]
fn an_external_edit_inside_the_write_window_is_not_overwritten_by_a_save_as_over_another_file() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let other = d.file("other.fountain", b"INT. OLD - DAY\n\nOld.\n");
    let mut s = d.session();
    open(&mut s, &p);
    in_write_window(|path| fs::write(path, THEIRS).unwrap());
    s.run("file.saveAs", &json!({"path": path_str(&other)})).unwrap_err();
    assert!(matches!(pending(&s), Pending::ExternalChange { .. }));
    assert_eq!(fs::read(&other).unwrap(), THEIRS);
    no_temp_left(&d);
}

#[test]
fn a_file_touched_without_change_in_the_window_does_not_block_the_save() {
    let d = Dir::new();
    let p = d.file("night.fountain", NIGHT.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    append(&mut s, "Not yet", " Soon.");
    in_write_window(|path| fs::write(path, NIGHT.as_bytes()).unwrap());
    save(&mut s, json!({})).unwrap();
    assert!(fs::read_to_string(&p).unwrap().contains("Not yet. Soon."));
    assert!(!s.dirty);
    no_temp_left(&d);
}

#[test]
fn a_fountain_save_lists_a_spelling_language_that_differs_from_the_application_default() {
    let d = Dir::new();
    let target = d.0.join("lang.fountain");
    let mut s = Session::new(crate::sample::script());
    s.pristine_dir = Some(d.pristine());
    s.app_spell_lang = "fr".into();
    let e = s.run("file.saveAs", &json!({"path": path_str(&target)})).unwrap_err();
    assert!(matches!(pending(&s), Pending::NativeFields { native, .. } if native.spell_lang), "{e}");
    assert!(crate::fountain_file::native_summary(&storycraft_fountain_src::native_fields(&s.script)).contains("spelling language"));
    assert!(!target.exists());
    s.app_spell_lang = "en".into();
    run(&mut s, "file.saveAs", json!({"path": path_str(&target)}));
    assert!(target.exists(), "a language equal to the application default is no loss");
}

const SECTIONS_ONLY: &str = "Title: Les Femmes\n\n# ACTE I.\n\n## SCÈNE I.\n\nARNOLPHE\nEh bien, nous voici.\n\n## SCÈNE II.\n\nAGNÈS\nMe voici.\n";

#[test]
fn converting_sections_to_scenes_patches_only_the_converted_lines() {
    let d = Dir::new();
    let p = d.file("play.fountain", SECTIONS_ONLY.as_bytes());
    let mut s = d.session();
    open(&mut s, &p);
    run(&mut s, "structure.sectionsToScenes", json!({}));
    let r = save(&mut s, json!({})).unwrap();
    assert_eq!(r["outcome"], "patch", "{r}");
    let out = fs::read_to_string(&p).unwrap();
    assert_eq!(out, SECTIONS_ONLY.replace("## SCÈNE", ".SCÈNE"), "only the two section lines change, byte for byte elsewhere");
    let back = scriptcraft_fountain::parse(&out);
    assert_eq!(back.scenes().len(), 2);
    assert_eq!(back.structure_count(), 1);
}
