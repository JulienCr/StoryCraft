//! Attachments of project notes (SC-015c): images stored once in the package, links kept as text,
//! one undo step each, the limits checked before anything is stored, and the suggestions for a
//! passage that moved.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use storycraft_annotation::{MAX_IMAGE_BYTES, MAX_MEDIA};

use crate::project_file::AnchorState;
use crate::tests_annotation::{NIGHT, block, create_in, create_on, project_with, reopen, row, run, view};
use crate::{CmdError, Session};

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    let body: Vec<u8> = kind.iter().chain(data).copied().collect();
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
    out
}

/// A real, decodable PNG of one colour (stored deflate blocks, no compressor needed).
pub(crate) fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut raw = Vec::new();
    for _ in 0..h {
        raw.extend(std::iter::once(0).chain((0..w).flat_map(|_| rgb)));
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        z.extend((b.len() as u16).to_le_bytes());
        z.extend((!(b.len() as u16)).to_le_bytes());
        z.extend(*b);
    }
    let (mut a, mut b2) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65_521;
        b2 = (b2 + a) % 65_521;
    }
    z.extend(((b2 << 16) | a).to_be_bytes());
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &z));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// A PNG that is only its signature and header, announcing `w` by `h` pixels.
fn png_header(w: u32, h: u32) -> Vec<u8> {
    png(1, 1, [0; 3]).into_iter().take(16).chain(w.to_be_bytes()).chain(h.to_be_bytes()).chain([8, 2, 0, 0, 0]).collect()
}

/// A JPEG that stops after its frame header.
fn jpeg_header(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 8];
    b.extend(h.to_be_bytes());
    b.extend(w.to_be_bytes());
    b.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_str().unwrap().to_string()
}

fn attach_image(s: &mut Session, id: &str, path: &str) -> Result<Value, CmdError> {
    s.run("annotation.attachMedia", &json!({"id": id, "kind": "image", "path": path, "caption": "Plan de la cuisine"}))
}

fn assets_on_disk(root: &Path) -> usize {
    fn count(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |d| d.flatten().map(|e| if e.path().is_dir() { count(&e.path()) } else { 1 }).sum())
    }
    count(&root.join("assets"))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest: PathBuf = to.join(e.file_name());
        if e.path().is_dir() { copy_dir(&e.path(), &dest) } else { std::fs::copy(e.path(), dest).map(|_| ()).unwrap() }
    }
}

fn media_of(s: &Session, id: &str) -> Vec<Value> {
    row(s, id).unwrap()["media"].as_array().cloned().unwrap_or_default()
}

#[test]
fn attach_image_stores_one_asset_for_two_notes_and_survives_copying_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let (a, b) = (create_on(&mut s, 1, "Look at the plan"), create_on(&mut s, 3, "Same plan"));
    let picture = file(dir.path(), "plan.png", &png(4, 3, [200, 30, 30]));
    run(&mut s, "annotation.attachMedia", json!({"id": a, "kind": "image", "path": picture, "caption": "Plan de la cuisine"}));
    run(&mut s, "annotation.attachMedia", json!({"id": b, "kind": "image", "path": picture}));

    let (ma, mb) = (media_of(&s, &a), media_of(&s, &b));
    assert_eq!((ma.len(), mb.len()), (1, 1));
    let sha = ma[0]["sha256"].as_str().unwrap().to_string();
    assert_eq!(mb[0]["sha256"], sha.as_str(), "one file, one hash");
    assert_eq!(
        (ma[0]["kind"].as_str(), ma[0]["mime"].as_str(), ma[0]["name"].as_str(), ma[0]["caption"].as_str(), ma[0]["w"].as_u64(), ma[0]["h"].as_u64()),
        (Some("image"), Some("image/png"), Some("plan.png"), Some("Plan de la cuisine"), Some(4), Some(3))
    );
    assert_eq!(assets_on_disk(&root), 1, "the second note reuses the stored file");

    let info = s.project.as_ref().unwrap().with_project(|p| p.asset(&sha)).unwrap().unwrap();
    assert_eq!(info.provenance, json!({"source": "file", "name": "plan.png"}));
    let there = dir.path().to_str().unwrap().replace('\\', "/");
    for text in [row(&s, &a).unwrap().to_string(), info.provenance.to_string(), format!("{:?}", info.original_name)] {
        assert!(!text.replace("\\\\", "/").contains(&there), "no absolute path is ever kept: {text}");
    }
    assert!(s.asset_file(&sha).unwrap().is_file());
    assert_eq!(s.asset_file("../../etc/passwd"), None, "only a hash names a file");

    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    let copy = dir.path().join("Elsewhere").join("Night.storycraft");
    copy_dir(&root, &copy);
    let again = reopen(dir.path(), &copy, json!({}));
    assert_eq!(media_of(&again, &b)[0]["sha256"], sha.as_str());
    let problems = again.project.as_ref().unwrap().with_project(|p| p.verify_assets()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(again.asset_file(&sha).unwrap().starts_with(&copy), "the copy reads its own assets");
}

#[test]
fn attach_and_detach_are_one_undo_step_each_and_human_only() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Look");
    let picture = file(dir.path(), "plan.png", &png(2, 2, [1, 2, 3]));

    let depth = s.undo_depth();
    run(&mut s, "annotation.attachMedia", json!({"id": id, "kind": "image", "path": picture}));
    run(&mut s, "annotation.attachMedia", json!({"id": id, "kind": "link", "url": "https://example.com/ref", "caption": "Reference"}));
    assert_eq!((s.undo_depth(), media_of(&s, &id).len()), (depth + 2, 2));
    assert_eq!(media_of(&s, &id)[1]["url"], "https://example.com/ref");

    run(&mut s, "annotation.detachMedia", json!({"id": id, "index": 0}));
    assert_eq!((s.undo_depth(), media_of(&s, &id).len()), (depth + 3, 1));
    assert_eq!(assets_on_disk(&root), 1, "removing an attachment keeps the file: another note may use it");

    assert!(s.undo());
    assert_eq!(media_of(&s, &id).len(), 2, "one undo puts the image back");
    assert!(s.undo());
    assert_eq!(media_of(&s, &id).len(), 1, "one undo removes the link");
    assert!(s.undo());
    assert!(media_of(&s, &id).is_empty());
    assert_eq!(assets_on_disk(&root), 1, "an undone attach leaves its file: assets are machine-added and never undone");
    assert!(s.redo() && s.redo() && s.redo());
    assert!(media_of(&s, &id).len() == 1 && media_of(&s, &id)[0]["kind"] == "link");

    let before = s.undo_depth();
    assert!(s.run("annotation.detachMedia", &json!({"id": id, "index": 5})).is_err());
    assert_eq!(s.undo_depth(), before, "a refused removal leaves no step");

    let registry = crate::cmd::registry().describe(None);
    for command in ["annotation.attachMedia", "annotation.detachMedia", "annotation.suggestAnchors"] {
        let spec = registry.as_array().unwrap().iter().find(|c| c["id"] == command).unwrap_or_else(|| panic!("{command} is not registered"));
        assert_eq!(spec["humanOnly"], true, "{command}");
        assert!(crate::cmd::is_human_only(command));
    }
}

#[test]
fn rejects_wrong_magic_oversize_and_header_bomb_and_stores_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Look");
    let depth = s.undo_depth();
    let failed = |s: &mut Session, name: &str, bytes: &[u8]| -> String {
        let path = file(dir.path(), name, bytes);
        match attach_image(s, &id, &path) {
            Err(CmdError::Failed(m)) => m,
            other => panic!("{name}: {other:?}"),
        }
    };
    assert!(failed(&mut s, "script.png", b"INT. KITCHEN - NIGHT\n").contains("PNG and JPEG"), "an extension does not make a PNG");
    assert!(failed(&mut s, "x.png", b"GIF89a\x01\0\x01\0\0\0\0").contains("PNG and JPEG"));
    assert!(failed(&mut s, "empty.png", b"").contains("empty"));
    assert!(failed(&mut s, "bomb.png", &png_header(16_385, 1)).contains("16384"));
    assert!(failed(&mut s, "bomb2.jpg", &jpeg_header(9000, 9000)).contains("megapixels"));
    assert!(failed(&mut s, "cut.png", &png(8, 8, [0; 3])[..20]).contains("damaged"));

    let big = dir.path().join("big.png");
    let f = std::fs::File::create(&big).unwrap();
    f.set_len(MAX_IMAGE_BYTES as u64 + 1).unwrap();
    drop(f);
    assert!(attach_image(&mut s, &id, big.to_str().unwrap()).unwrap_err().to_string().contains("larger than 20 MiB"));
    assert!(matches!(attach_image(&mut s, &id, dir.path().to_str().unwrap()), Err(CmdError::Failed(m)) if m.contains("not a file")));
    assert!(matches!(attach_image(&mut s, &id, dir.path().join("none.png").to_str().unwrap()), Err(CmdError::Failed(_))));

    assert_eq!((s.undo_depth(), assets_on_disk(&root), media_of(&s, &id).len()), (depth, 0, 0), "a refused file leaves no step, no file, no entry");
    let count = s.project.as_ref().unwrap().with_project(|p| p.verify_assets()).unwrap();
    assert!(count.is_empty());
}

#[test]
fn a_png_named_jpg_is_a_png_and_the_limits_hold_at_their_edges() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _root) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Look");
    let disguised = file(dir.path(), "photo.jpg", &png(3, 2, [9, 9, 9]));
    attach_image(&mut s, &id, &disguised).unwrap();
    let wrong_way = file(dir.path(), "scan.png", &jpeg_header(40, 30));
    attach_image(&mut s, &id, &wrong_way).unwrap();
    let m = media_of(&s, &id);
    assert_eq!((m[0]["mime"].as_str(), m[0]["name"].as_str()), (Some("image/png"), Some("photo.jpg")), "the bytes decide, not the extension");
    assert_eq!((m[1]["mime"].as_str(), m[1]["w"].as_u64(), m[1]["h"].as_u64()), (Some("image/jpeg"), Some(40), Some(30)));

    let long = file(dir.path(), "wide.png", &png_header(16_384, 1));
    attach_image(&mut s, &id, &long).unwrap();
    assert_eq!(media_of(&s, &id)[2]["w"], 16_384);
    let mut exact = png_header(10, 10);
    exact.resize(MAX_IMAGE_BYTES, 0);
    attach_image(&mut s, &id, &file(dir.path(), "exact.png", &exact)).unwrap();
}

#[test]
fn a_note_holds_eight_attachments_and_a_ninth_stores_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Look");
    for n in 0..MAX_MEDIA {
        let path = file(dir.path(), &format!("p{n}.png"), &png(2, 2, [n as u8, 0, 0]));
        attach_image(&mut s, &id, &path).unwrap();
    }
    assert_eq!(assets_on_disk(&root), MAX_MEDIA);
    let depth = s.undo_depth();
    let ninth = file(dir.path(), "p9.png", &png(2, 2, [99, 0, 0]));
    assert!(attach_image(&mut s, &id, &ninth).unwrap_err().to_string().contains("at most 8"));
    assert!(s.run("annotation.attachMedia", &json!({"id": id, "kind": "link", "url": "https://example.com"})).is_err());
    assert_eq!((s.undo_depth(), assets_on_disk(&root)), (depth, MAX_MEDIA));
}

#[test]
fn link_media_accepts_only_http_and_https() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Look");
    let depth = s.undo_depth();
    for bad in [
        "javascript:alert(1)",
        "file:///C:/Windows/win.ini",
        "data:text/html;base64,PHNjcmlwdD4=",
        "ftp://example.com",
        "javascript:example.com",
        "JaVaScRiPt:example.com",
        "file:example.com",
        "data:example.com",
        "https://example.com/\u{202e}gpj.exe",
        "https://example.com\u{200b}/",
        "example.com",
        "https://u:p@example.com",
    ] {
        let r = s.run("annotation.attachMedia", &json!({"id": id, "kind": "link", "url": bad}));
        assert!(matches!(r, Err(CmdError::Failed(_))), "{bad}: {r:?}");
    }
    assert_eq!((s.undo_depth(), media_of(&s, &id).len()), (depth, 0));
    run(&mut s, "annotation.attachMedia", json!({"id": id, "kind": "link", "url": " HTTPS://Example.com/a?b=1 "}));
    run(&mut s, "annotation.attachMedia", json!({"id": id, "kind": "link", "url": "http://example.com"}));
    let m = media_of(&s, &id);
    assert_eq!((m[0]["url"].as_str(), m[1]["url"].as_str()), (Some("HTTPS://Example.com/a?b=1"), Some("http://example.com")));
    assert!(m[0].get("sha256").is_none(), "a link is text: nothing is stored or fetched");
    let r = s.run("annotation.attachMedia", &json!({"id": id, "kind": "movie", "url": "https://example.com"}));
    assert!(matches!(r, Err(CmdError::Params(_))));
}

#[test]
fn attachments_need_a_project_and_a_note() {
    let mut s = Session::new(scriptcraft_doc::Script::new());
    let r = s.run("annotation.attachMedia", &json!({"id": "n-1", "kind": "link", "url": "https://example.com"}));
    assert!(matches!(r, Err(CmdError::Disabled(_))), "{r:?}");
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let r = s.run("annotation.attachMedia", &json!({"id": "nope", "kind": "link", "url": "https://example.com"}));
    assert!(matches!(r, Err(CmdError::Params(_))), "{r:?}");
}

fn suggestions(s: &mut Session, id: &str) -> Vec<Value> {
    run(s, "annotation.suggestAnchors", json!({"id": id}))["suggestions"].as_array().unwrap().clone()
}

#[test]
fn suggest_anchors_proposes_the_block_holding_the_quote_and_changes_nothing_until_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let id = create_in(&mut s, 1, 12, 18, "Which coffee?");
    assert_eq!(s.script.paras[1].text[12..18].to_string(), "coffee");
    assert!(suggestions(&mut s, &id).is_empty(), "a note that is where it says needs no suggestion");

    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(1, 12));
    run(&mut s, "text.enter", json!({}));
    let kept = block(&s, 1);
    let split_off = block(&s, 2);
    assert_ne!(kept, split_off);
    assert_eq!(view(&s, &id).state, AnchorState::PassageLost, "the block kept the first half only");

    let before = (row(&s, &id), s.undo_depth());
    let found = suggestions(&mut s, &id);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0]["block"].as_str(), found[0]["para"].as_u64(), found[0]["start"].as_u64(), found[0]["end"].as_u64()),
        (Some(split_off.as_str()), Some(2), Some(0), Some(6))
    );
    assert_eq!((row(&s, &id), s.undo_depth()), before, "asking changes nothing: no step, the row is as it was");
    assert_eq!(view(&s, &id).note.anchor.block_id.as_deref(), Some(kept.as_str()));

    let depth = s.undo_depth();
    run(
        &mut s,
        "annotation.reanchor",
        json!({"id": id, "anchor": {"kind": "selection", "block": found[0]["block"], "start": found[0]["start"], "end": found[0]["end"]}}),
    );
    assert_eq!((s.undo_depth(), view(&s, &id).state, view(&s, &id).para), (depth + 1, AnchorState::Resolved, Some(2)));
    assert!(suggestions(&mut s, &id).is_empty(), "nothing left to suggest once it is confirmed");
}

#[test]
fn two_equal_quotes_give_two_suggestions_and_none_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let text = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nShe drinks coffee.\n\nINT. GARDEN - DAY\n\nBirds.\n";
    let (mut s, _) = project_with(dir.path(), text);
    let id = create_in(&mut s, 1, 12, 18, "Which coffee?");
    let first = block(&s, 1);
    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 0), focus: scriptcraft_doc::Pos::new(1, 19) };
    run(&mut s, "text.insert", json!({"text": "Nothing here."}));
    assert_eq!(view(&s, &id).state, AnchorState::PassageLost);
    assert_eq!(block(&s, 1), first);

    let found = suggestions(&mut s, &id);
    assert_eq!(found.len(), 1, "one block holds the words now");
    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(4, 0));
    run(&mut s, "text.insert", json!({"text": "More coffee, coffee."}));
    let found = suggestions(&mut s, &id);
    assert_eq!(found.len(), 3, "She drinks coffee. + two in the new text: {found:?}");
    let order: Vec<u64> = found.iter().map(|f| f["para"].as_u64().unwrap()).collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]), "script order, no ranking");
    assert_eq!(view(&s, &id).state, AnchorState::PassageLost, "none was applied");
}

#[test]
fn an_orphaned_passage_note_is_offered_the_block_that_took_its_words() {
    let dir = tempfile::tempdir().unwrap();
    let text = "INT. KITCHEN - NIGHT

Marta pours coffee.

INT. GARDEN - DAY

Birds sing.
";
    let (mut s, _) = project_with(dir.path(), text);
    let id = create_in(&mut s, 1, 0, 5, "Marta?");
    let end = s.script.paras[1].text.len();
    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(0, 0), focus: scriptcraft_doc::Pos::new(1, end) };
    run(&mut s, "text.delete", json!({}));
    assert_eq!(view(&s, &id).state, AnchorState::Orphaned, "its block is gone from the script");
    let birds = s.script.paras.iter().position(|p| p.text == "Birds sing.").unwrap();
    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(birds, 0));
    run(&mut s, "text.insert", json!({"text": "Marta waits. "}));
    let found = suggestions(&mut s, &id);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0]["para"].as_u64(), found[0]["start"].as_u64(), found[0]["end"].as_u64()), (Some(birds as u64), Some(0), Some(5)));
    assert_eq!(view(&s, &id).state, AnchorState::Orphaned, "still orphaned until the author confirms");
}

#[test]
fn a_note_without_quoted_words_has_nothing_to_suggest_and_other_notes_are_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "On a block");
    assert!(suggestions(&mut s, &id).is_empty());
    assert!(s.run("annotation.suggestAnchors", &json!({"id": "nope"})).is_err());
}
