//! Attachments of project notes in the window (SC-015c): the strip of thumbnails and links in the
//! editor, damaged files, the confirmation before a link opens, the assistant's context and the
//! suggestions for a passage that moved.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_engine::project_file::AnnotationView;
use scriptcraft_ui_egui::annotation_media::{Thumb, decode_thumbnail, thumb_status};
use scriptcraft_ui_egui::annotation_ui;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::INSPECTOR_NOTES;
use scriptcraft_ui_egui::{ControlRequest, ScriptApp};
use serde_json::{Value, json};
use storycraft_ai::pack::SpanRole;
use storycraft_ai::provider::{AiProvider, AiRequest, Locality, ProviderInfo};
use storycraft_ai::sim::SimulatedProvider;
use storycraft_annotation::{Annotation, ImageInfo, Media, MediaKind};
use storycraft_project::sha256_hex;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str = "INT. CUISINE - JOUR\n\nRose entre. La rose se fane sur la table.\n\nROSE\nIl fait chaud.\n\nMARC\nTu viens ?\n\nINT. SALON - JOUR\n\nMarc s'assoit.\n\nROSE\nJe reste.\n";

fn harness(app: ScriptApp, size: egui::Vec2) -> Window {
    egui_kittest::Harness::builder().with_size(size).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}

fn step(h: &mut Window, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-media-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn project_window_over(dir: &Path, language: Language, size: egui::Vec2, script: &str) -> Window {
    let file = dir.join("rose.fountain");
    std::fs::write(&file, script).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    app.prefs.layout.inspector_open = true;
    let mut h = harness(app, size);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    let root = dir.join("Rose.storycraft");
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h
}

fn english(name: &str) -> (Window, PathBuf) {
    let dir = scratch(name);
    (project_window_over(&dir, Language::English, egui::vec2(1280.0, 800.0), SCRIPT), dir)
}

fn para_of(h: &Window, text: &str) -> usize {
    h.state().session.script.paras.iter().position(|p| p.text == text).unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

fn on_block(h: &Window, text: &str) -> Value {
    json!({"kind": "block", "block": h.state().session.script.paras[para_of(h, text)].id.unwrap().to_string()})
}

fn create(h: &mut Window, anchor: Value, text: &str) -> String {
    let made = h.state_mut().execute("annotation.create", json!({"anchor": anchor, "text": text})).unwrap();
    step(h, 2);
    made["id"].as_str().unwrap().to_string()
}

fn create_on(h: &mut Window, block_text: &str, text: &str) -> String {
    let anchor = on_block(h, block_text);
    create(h, anchor, text)
}

fn note(h: &Window, id: &str) -> AnnotationView {
    h.state().session.annotations().unwrap().unwrap().into_iter().find(|v| v.note.id == id).unwrap()
}

fn open_note(h: &mut Window, id: &str) {
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(h, 3);
    annotation_ui::open(h.state_mut(), id);
    step(h, 3);
}

fn png_file(dir: &Path, name: &str, w: u32, h: u32, rgb: [u8; 3]) -> PathBuf {
    let path = dir.join(name);
    image::RgbImage::from_pixel(w, h, image::Rgb(rgb)).save_with_format(&path, image::ImageFormat::Png).unwrap();
    path
}

fn jpeg_file(dir: &Path, name: &str, w: u32, h: u32, rgb: [u8; 3]) -> PathBuf {
    let path = dir.join(name);
    image::RgbImage::from_pixel(w, h, image::Rgb(rgb)).save_with_format(&path, image::ImageFormat::Jpeg).unwrap();
    path
}

fn attach(h: &mut Window, id: &str, path: &Path) -> Value {
    let r = h.state_mut().execute("annotation.attachMedia", json!({"id": id, "kind": "image", "path": path.to_str().unwrap()})).unwrap();
    step(h, 2);
    r
}

fn media_sha(h: &Window, id: &str, index: usize) -> String {
    note(h, id).note.media[index].sha256.clone().unwrap()
}

/// Step the window until the thumbnail of `sha` is no longer loading.
fn settle(h: &mut Window, sha: &str) -> Thumb {
    for _ in 0..600 {
        step(h, 1);
        match thumb_status(h.state(), sha) {
            Some(Thumb::Loading) | None => std::thread::sleep(Duration::from_millis(10)),
            Some(done) => return done,
        }
    }
    panic!("the thumbnail of {sha} never settled");
}

// ---- thumbnails ----

#[test]
fn an_attached_image_shows_a_thumbnail_and_a_damaged_one_a_placeholder() {
    let (mut h, dir) = english("thumbs");
    let id = create_on(&mut h, "Il fait chaud.", "Look at these");
    let good_png = png_file(&dir, "plan.png", 64, 40, [200, 40, 40]);
    let good_jpeg = jpeg_file(&dir, "photo.jpg", 48, 48, [20, 90, 200]);
    let whole = std::fs::read(&good_png).unwrap();
    let cut_png = dir.join("cut.png");
    std::fs::write(&cut_png, &whole[..whole.len() * 6 / 10]).unwrap();
    let cut_jpeg = jpeg_file(&dir, "cut.jpg", 96, 96, [200, 200, 20]);
    let vanishing = png_file(&dir, "gone.png", 8, 8, [1, 2, 3]);
    let swapped = png_file(&dir, "swapped.png", 9, 9, [4, 5, 6]);
    for p in [&good_png, &good_jpeg, &cut_png, &cut_jpeg, &vanishing, &swapped] {
        attach(&mut h, &id, p);
    }
    let shas: Vec<String> = (0..6).map(|i| media_sha(&h, &id, i)).collect();
    let [png, jpeg, cut_p, cut_j, gone, swap] = &shas[..] else { panic!("six attachments") };
    for sha in [gone, swap, cut_j] {
        let file = h.state().session.asset_file(sha).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        if sha == gone {
            std::fs::remove_file(&file).unwrap();
        } else if sha == swap {
            std::fs::write(&file, b"this is not an image at all").unwrap();
        } else {
            std::fs::write(&file, &bytes[..bytes.len() - 2]).unwrap();
        }
    }

    open_note(&mut h, &id);
    assert_eq!(settle(&mut h, png), Thumb::Ready);
    assert_eq!(settle(&mut h, jpeg), Thumb::Ready, "a JPEG is decoded too");
    for (what, sha) in [
        ("a PNG that was truncated before it was attached", cut_p),
        ("a JPEG that lost its last two bytes on disk", cut_j),
        ("a missing file", gone),
        ("a file that is not an image", swap),
    ] {
        assert_eq!(settle(&mut h, sha), Thumb::Broken, "{what} shows a placeholder");
    }
    step(&mut h, 3);
    assert_eq!(h.get_all_by_label("Unreadable image: the file is damaged or missing from the project.").count(), 4);
    assert_eq!(h.get_all_by_label("PNG · 64 × 40 · plan.png").count(), 1, "the good ones say what they are");
    assert_eq!(h.get_all_by_label("JPEG · 48 × 48 · photo.jpg").count(), 1);
}

#[test]
fn attaching_the_original_again_repairs_a_thumbnail_that_failed() {
    let (mut h, dir) = english("repaired");
    let id = create_on(&mut h, "Il fait chaud.", "Look");
    let png = png_file(&dir, "plan.png", 32, 32, [10, 120, 60]);
    attach(&mut h, &id, &png);
    let sha = media_sha(&h, &id, 0);
    std::fs::remove_file(h.state().session.asset_file(&sha).unwrap()).unwrap();
    open_note(&mut h, &id);
    assert_eq!(settle(&mut h, &sha), Thumb::Broken);

    h.state_mut().execute("annotation.detachMedia", json!({"id": id, "index": 0})).unwrap();
    step(&mut h, 2);
    scriptcraft_ui_egui::annotation_media::attach_file(h.state_mut(), &id, png.to_str().unwrap());
    assert_eq!(settle(&mut h, &sha), Thumb::Ready, "the repaired file is decoded again");
}

#[test]
fn decoding_refuses_what_the_engine_would_refuse_and_never_panics_on_damage() {
    let dir = scratch("decode");
    let ok = png_file(&dir, "ok.png", 300, 200, [9, 9, 9]);
    let bytes = std::fs::read(&ok).unwrap();
    let sha = sha256_hex(&bytes);
    let img = decode_thumbnail(&ok, &sha).unwrap();
    assert!(img.size[0].max(img.size[1]) <= 160, "a thumbnail, not the picture: {:?}", img.size);
    let jpeg = std::fs::read(jpeg_file(&dir, "ok.jpg", 120, 90, [200, 0, 0])).unwrap();
    let jpeg_sha = sha256_hex(&jpeg);
    assert!(decode_thumbnail(&dir.join("ok.jpg"), &jpeg_sha).is_ok());
    for cut in (0..bytes.len()).step_by(7) {
        let p = dir.join("cut.png");
        std::fs::write(&p, &bytes[..cut]).unwrap();
        assert!(decode_thumbnail(&p, &sha).is_err(), "a PNG cut at {cut} of {}", bytes.len());
        assert!(
            decode_thumbnail(&p, &sha256_hex(&bytes[..cut])).is_err() || cut == bytes.len(),
            "even a copy that matches its own hash fails to decode when cut at {cut}"
        );
    }
    for cut in (0..jpeg.len()).step_by(11) {
        let p = dir.join("cut.jpg");
        std::fs::write(&p, &jpeg[..cut]).unwrap();
        assert!(decode_thumbnail(&p, &jpeg_sha).is_err(), "a JPEG cut at {cut} no longer matches its hash");
        let _ = decode_thumbnail(&p, &sha256_hex(&jpeg[..cut]));
    }
    let mut bomb = bytes[..24].to_vec();
    bomb[16..20].copy_from_slice(&40_000u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&40_000u32.to_be_bytes());
    let p = dir.join("bomb.png");
    std::fs::write(&p, &bomb).unwrap();
    assert!(decode_thumbnail(&p, &sha256_hex(&bomb)).unwrap_err().contains("16384"), "a header bomb is refused before the decoder runs");
    let p = dir.join("noise.png");
    std::fs::write(&p, (0..4096u32).map(|i| (i * 31 % 251) as u8).collect::<Vec<_>>()).unwrap();
    let noise = std::fs::read(&p).unwrap();
    assert!(decode_thumbnail(&p, &sha256_hex(&noise)).is_err());
    assert!(decode_thumbnail(&dir.join("absent.png"), &sha).is_err());
    assert!(decode_thumbnail(&dir, &sha).is_err(), "a folder is not an image");
}

// ---- links ----

fn opened_urls(h: &Window) -> Vec<String> {
    h.output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect()
}

fn copied(h: &Window) -> Vec<String> {
    h.output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// Click the lowest `label` on the screen (the editor and the link question both have a Cancel).
fn click_lowest(h: &mut Window, label: &str) -> (Vec<String>, Vec<String>) {
    h.get_all_by_label(label).max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap().click();
    let (mut opened, mut copies) = (Vec::new(), Vec::new());
    for _ in 0..4 {
        step(h, 1);
        opened.extend(opened_urls(h));
        copies.extend(copied(h));
    }
    (opened, copies)
}

/// Click `label` and collect what the next frames asked the platform to open.
fn click_and_watch(h: &mut Window, label: &str) -> (Vec<String>, Vec<String>) {
    h.get_by_label(label).click();
    let (mut opened, mut copies) = (Vec::new(), Vec::new());
    for _ in 0..4 {
        step(h, 1);
        opened.extend(opened_urls(h));
        copies.extend(copied(h));
    }
    (opened, copies)
}

#[test]
fn a_link_opens_only_after_a_confirmation_that_shows_the_whole_address() {
    let (mut h, _dir) = english("link");
    let id = create_on(&mut h, "Il fait chaud.", "Reference");
    let url = "https://example.com/a/very/long/path/that/goes/on/and/on/for/more/than/seventy/characters?with=a&query=string#and-a-fragment";
    h.state_mut().execute("annotation.attachMedia", json!({"id": id, "kind": "link", "url": url, "caption": "Source"})).unwrap();
    open_note(&mut h, &id);
    assert!(h.query_by_label(url).is_none(), "the row shows the address elided");
    assert!(h.query_by_label("Open this link in your browser?").is_none());

    let (opened, copies) = click_and_watch(&mut h, "Copy");
    assert_eq!(
        (copies.as_slice(), opened.len()),
        ([url.to_string()].as_slice(), 0),
        "Copy puts the plain address on the clipboard and opens nothing"
    );

    let (opened, _) = click_and_watch(&mut h, "Open…");
    assert!(opened.is_empty(), "the first click only asks");
    h.get_by_label("Open this link in your browser?");
    h.get_by_label(url);

    let (opened, _) = click_lowest(&mut h, "Cancel");
    assert!(opened.is_empty() && h.query_by_label("Open this link in your browser?").is_none(), "Cancel closes the question and opens nothing");

    click_and_watch(&mut h, "Open…");
    let (opened, _) = click_and_watch(&mut h, "Open");
    assert_eq!(opened, [url.to_string()], "only the confirmed address, once");
}

#[test]
fn a_stored_address_that_is_not_http_is_never_offered_for_opening() {
    let (mut h, _dir) = english("badlink");
    let id = create_on(&mut h, "Il fait chaud.", "Tampered");
    h.state_mut().execute("annotation.attachMedia", json!({"id": id, "kind": "link", "url": "https://example.com/"})).unwrap();
    let row = h.state().session.side_rows("annotation").unwrap().unwrap().into_iter().find(|(i, _)| *i == id).unwrap().1;
    let mut forged = row.clone();
    forged["media"][0]["url"] = json!("javascript:alert(1)");
    let patch = json!({"patches": [{"table": "annotation", "id": id, "expect": row, "value": forged}]});
    h.state_mut().execute("project.applyPatches", patch).unwrap();
    open_note(&mut h, &id);
    assert!(h.query_by_label("Open…").is_none());
    h.get_by_label("This link cannot be opened: only http and https addresses are.");
    h.get_by_label("Copy");
}

// ---- refusals ----

#[test]
fn a_refused_file_says_why_in_the_window_and_changes_nothing() {
    let (mut h, dir) = english("refused");
    let id = create_on(&mut h, "Il fait chaud.", "Look");
    open_note(&mut h, &id);
    let fake = dir.join("scan.png");
    std::fs::write(&fake, b"GIF89a not a png").unwrap();
    let steps = h.state().session.undo_depth();
    scriptcraft_ui_egui::annotation_media::attach_file(h.state_mut(), &id, fake.to_str().unwrap());
    step(&mut h, 3);
    h.get_by_label("Only PNG and JPEG images can be attached");
    assert_eq!((h.state().session.undo_depth(), note(&h, &id).note.media.len()), (steps, 0));

    let mut fr = project_window_over(&scratch("refused-fr"), Language::French, egui::vec2(1280.0, 800.0), SCRIPT);
    let id = create_on(&mut fr, "Il fait chaud.", "Voir");
    open_note(&mut fr, &id);
    scriptcraft_ui_egui::annotation_media::attach_file(fr.state_mut(), &id, fake.to_str().unwrap());
    step(&mut fr, 3);
    fr.get_by_label("Seules les images PNG et JPEG peuvent être jointes");
}

#[test]
fn every_refusal_the_engine_gives_is_translated() {
    let (mut h, dir) = english("translated");
    let id = create_on(&mut h, "Il fait chaud.", "Look");
    let mut said = Vec::new();
    let mut refuse = |h: &mut Window, params: Value| {
        let e = h.state_mut().execute("annotation.attachMedia", params).unwrap_err().to_string();
        said.push(e);
    };
    let at = |name: &str, bytes: &[u8]| {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_str().unwrap().to_string()
    };
    let header = |w: u32, h: u32| {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 2, 0, 0, 0]);
        b
    };
    let image = |path: String| json!({"id": id, "kind": "image", "path": path});
    refuse(&mut h, image(at("a.png", b"")));
    refuse(&mut h, image(at("b.png", b"plain text")));
    refuse(&mut h, image(at("c.png", &header(1, 1)[..20])));
    refuse(&mut h, image(at("d.png", &header(0, 5))));
    refuse(&mut h, image(at("e.png", &header(16_385, 1))));
    refuse(&mut h, image(at("f.png", &header(9000, 9000))));
    refuse(&mut h, image(dir.to_str().unwrap().to_string()));
    refuse(&mut h, image(dir.join("none.png").to_str().unwrap().to_string()));
    refuse(&mut h, json!({"id": id, "kind": "link", "url": "ftp://example.com"}));
    refuse(&mut h, json!({"id": id, "kind": "link", "url": "https://u:p@example.com"}));
    refuse(&mut h, json!({"id": id, "kind": "link", "url": "https://exa mple.com"}));
    refuse(&mut h, json!({"id": id, "kind": "link", "url": "https://example.com", "caption": "x".repeat(201)}));
    let long = format!("https://example.com/{}", "a".repeat(3000));
    refuse(&mut h, json!({"id": id, "kind": "link", "url": long}));
    refuse(&mut h, json!({"id": id, "kind": "link", "url": "https://example.com/\u{202e}gpj.exe"}));
    let nothing = h.state_mut().execute("annotation.detachMedia", json!({"id": id, "index": 9})).unwrap_err().to_string();
    said.push(nothing);
    let sha = Media::image(ImageInfo { mime: "image/png", width: 1, height: 1 }, "xyz", "a.png", "").unwrap_err().to_string();
    let kind = Media { kind: MediaKind::Other("audio".into()), ..Media::link("https://example.com", "").unwrap() };
    let note = Annotation::from_row(&h.state().session.side_rows("annotation").unwrap().unwrap()[0].1).unwrap();
    said.extend([sha, note.with_media(kind, 1).unwrap_err().to_string()]);
    said.push("the image could not be stored in the project".into());
    for e in &said {
        for lang in [Language::French, Language::Russian] {
            assert_ne!(lang.status(e), *e, "{lang:?} does not translate `{e}`");
        }
    }
    assert_eq!(said.len(), 18);
}

// ---- the assistant ----

fn spy(seen: Arc<Mutex<Vec<String>>>) -> Arc<dyn AiProvider> {
    let info = ProviderInfo { provider_id: "fake".into(), model: "m1".into(), endpoint: None, locality: Locality::Local };
    Arc::new(SimulatedProvider::new(info, move |req: &AiRequest| {
        seen.lock().unwrap().push(format!("{req:?}"));
        let target = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).unwrap();
        Ok(json!({"proposals": [{"kind": "rewrite", "target": target.alias, "expected_text": "chaud", "replacement": "torride", "rationale": "Plus sec.",
            "statement": "suggestion", "citations": [{"span": target.alias, "quote": "chaud"}]}]})
        .to_string())
    }))
}

#[test]
fn media_never_enters_the_ai_pack() {
    let (mut h, dir) = english("pack");
    let id = create_on(&mut h, "Il fait chaud.", "note about the heat");
    let png = png_file(&dir, "secret-floorplan.png", 12, 12, [1, 1, 1]);
    attach(&mut h, &id, &png);
    h.state_mut()
        .execute("annotation.attachMedia", json!({"id": id, "kind": "link", "url": "https://example.com/secret-path", "caption": "secret-caption"}))
        .unwrap();
    let sha = media_sha(&h, &id, 0);
    h.state_mut().execute("annotation.edit", json!({"id": id, "private": false})).unwrap();

    let seen = Arc::new(Mutex::new(Vec::new()));
    h.state_mut().ai.provider_override = Some(spy(seen.clone()));
    h.state_mut().execute("ai.ceiling.set", json!({"ceiling": "allowed"})).unwrap();
    let chaud = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("caret.set", json!({"para": chaud, "off": 0})).unwrap();
    step(&mut h, 2);
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Tighten").click();
    step(&mut h, 2);
    h.get_by_label("Send").click();
    for _ in 0..500 {
        step(&mut h, 1);
        if h.state().ai.in_flight() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let requests = seen.lock().unwrap().clone();
    assert_eq!(requests.len(), 1, "one request was sent");
    let sent = &requests[0];
    assert!(sent.contains("note about the heat"), "the note's text goes: {sent}");
    for secret in ["secret-caption", "secret-path", "secret-floorplan", &sha, "image/png", "example.com"] {
        assert!(!sent.contains(secret), "`{secret}` must stay in the project: {sent}");
    }
}

// ---- the control channel ----

#[test]
fn the_control_channel_refuses_the_media_commands() {
    let (mut h, _dir) = english("control");
    let ctx = egui::Context::default();
    for command in ["annotation.attachMedia", "annotation.detachMedia", "annotation.suggestAnchors"] {
        let (req, _) = ControlRequest::new("engine.execute", json!({"command": command, "params": {"id": "x"}}));
        let reply = scriptcraft_ui_egui::control::handle(h.state_mut(), &ctx, &req);
        assert!(reply.to_string().contains("person at the keyboard"), "{command}: {reply}");
    }
    let (req, _) = ControlRequest::new("engine.commands", json!({}));
    let listed = scriptcraft_ui_egui::control::handle(h.state_mut(), &ctx, &req).to_string();
    assert!(!listed.contains("annotation.attachMedia") && !listed.contains("annotation.suggestAnchors"), "{listed}");
}

// ---- the editor around an attachment ----

#[test]
fn attaching_while_a_draft_is_unsaved_keeps_the_draft_and_one_removal_is_one_step() {
    let (mut h, dir) = english("draft");
    let id = create_on(&mut h, "Il fait chaud.", "first words");
    open_note(&mut h, &id);
    h.get_by_label("Note").click();
    step(&mut h, 2);
    h.state_mut().synthetic.push(egui::Event::Text(" and more".into()));
    step(&mut h, 3);
    let png = png_file(&dir, "plan.png", 20, 10, [3, 3, 3]);
    scriptcraft_ui_egui::annotation_media::attach_file(h.state_mut(), &id, png.to_str().unwrap());
    step(&mut h, 4);
    assert!(h.query_by_label("The note changed elsewhere").is_none(), "an attachment is not a conflict with the draft");
    assert_eq!(h.get_by_label("Note").accesskit_node().value().unwrap_or_default(), "first words and more");
    assert_eq!(note(&h, &id).note.media.len(), 1);

    let depth = h.state().session.undo_depth();
    h.get_by_label("Remove").click();
    step(&mut h, 3);
    assert_eq!((h.state().session.undo_depth(), note(&h, &id).note.media.len()), (depth + 1, 0));
    assert!(h.state_mut().session.undo());
    step(&mut h, 2);
    assert_eq!(note(&h, &id).note.media.len(), 1);
}

#[test]
fn a_new_note_asks_to_be_saved_before_it_takes_attachments() {
    let (mut h, _dir) = english("unsaved");
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 3);
    let chaud = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("caret.set", json!({"para": chaud, "off": 0})).unwrap();
    step(&mut h, 2);
    h.get_by_label("Add Note").click();
    step(&mut h, 3);
    h.get_by_label("Save the note first, then attach images or links to it.");
    assert!(h.query_by_label("Attach an image…").is_none());
}

// ---- suggestions ----

#[test]
fn a_passage_that_moved_is_offered_each_place_and_nothing_is_chosen() {
    let (mut h, _dir) = english("places");
    let para = para_of(&h, "Il fait chaud.");
    let anchor = json!({"kind": "selection", "block": h.state().session.script.paras[para].id.unwrap().to_string(), "start": 3, "end": 8});
    let id = create(&mut h, anchor, "Say it drier");
    let end = h.state().session.script.paras[para].text.len();
    h.state_mut().execute("select.range", json!({"anchor": {"para": para, "off": 0}, "focus": {"para": para, "off": end}})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Il pleut."})).unwrap();
    let marc = para_of(&h, "Tu viens ?");
    h.state_mut().execute("select.range", json!({"anchor": {"para": marc, "off": 0}, "focus": {"para": marc, "off": 0}})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Il fait chaud ici. "})).unwrap();
    let salon = para_of(&h, "Marc s'assoit.");
    h.state_mut().execute("select.range", json!({"anchor": {"para": salon, "off": 0}, "focus": {"para": salon, "off": 0}})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Il fait chaud aussi. "})).unwrap();
    step(&mut h, 3);
    assert_eq!(format!("{:?}", note(&h, &id).state), "PassageLost");
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 4);
    h.get_by_label("Where the words are now");
    h.get_by_label("Several places hold these words: none is chosen for you.");
    assert_eq!(h.get_all_by_label("Re-anchor here").count(), 2, "one card per place");
    let before = note(&h, &id).note;
    let depth = h.state().session.undo_depth();
    step(&mut h, 3);
    assert_eq!((note(&h, &id).note, h.state().session.undo_depth()), (before, depth), "looking changes nothing");

    h.get_all_by_label("Re-anchor here").nth(1).unwrap().click();
    step(&mut h, 3);
    let moved = note(&h, &id);
    assert_eq!(format!("{:?}", moved.state), "Resolved");
    assert_eq!(h.state().session.script.paras[moved.para.unwrap()].text, "Il fait chaud aussi. Marc s'assoit.", "the second place, as clicked");
    assert_eq!(h.state().session.undo_depth(), depth + 1);
}

// ---- screenshots ----

const BAL: &str = "INT. LE JARDIN - JOUR

Un jardin à la française. La Comtesse s'évente sur un banc de pierre.

LA COMTESSE
Quelle chaleur, mon cher Armand !

ARMAND
Madame la Comtesse, vous êtes en avance.

INT. LE SALON - JOUR

Juliette apporte un plateau.

JULIETTE
Madame désire autre chose ?
";

fn gradient_png(path: &Path, w: u32, h: u32, from: [u8; 3], to: [u8; 3]) {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let t = (x + y) as f32 / (w + h) as f32;
        image::Rgb([0, 1, 2].map(|i| (f32::from(from[i]) * (1.0 - t) + f32::from(to[i]) * t) as u8))
    });
    img.save_with_format(path, image::ImageFormat::Png).unwrap();
}

fn bal_note(name: &str, dark: bool, size: egui::Vec2) -> (Window, PathBuf, String) {
    let dir = scratch(name);
    let mut h = project_window_over(&dir, Language::French, size, BAL);
    let armand = para_of(&h, "Quelle chaleur, mon cher Armand !");
    let block = h.state().session.script.paras[armand].id.unwrap().to_string();
    let id =
        create(&mut h, json!({"kind": "selection", "block": block, "start": 7, "end": 14}), "Trop cru : chercher un mot plus sec que « chaleur ».");
    h.state_mut().execute("caret.set", json!({"para": armand, "off": 0})).unwrap();
    h.state_mut().nav_tab = 2;
    if dark {
        h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    }
    (h, dir, id)
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_annotation_media -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the attachments"]
fn renders_the_note_attachment_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let big = egui::vec2(1536.0, 1100.0);
    let laptop = egui::vec2(1366.0, 768.0);
    let tall = egui::vec2(1366.0, 900.0);

    for (dark, name) in [(false, "01-pieces-jointes-clair.png"), (true, "02-pieces-jointes-sombre.png")] {
        let (mut h, dir, id) = bal_note(&format!("shot-strip-{dark}"), dark, big);
        let plan = dir.join("plan-du-jardin.png");
        gradient_png(&plan, 640, 400, [0x4c, 0x7a, 0x5a], [0xe8, 0xd9, 0x9c]);
        let photo = jpeg_file(&dir, "costume-comtesse.jpg", 480, 640, [0xa8, 0x5c, 0x9a]);
        let cut = dir.join("repérage-cassé.png");
        let whole = std::fs::read(&plan).unwrap();
        std::fs::write(&cut, &whole[..whole.len() / 3]).unwrap();
        for (p, caption) in [(&plan, "Plan du jardin, entrée côté cour"), (&photo, "Costume de la Comtesse"), (&cut, "Repérage de la terrasse")] {
            h.state_mut()
                .execute("annotation.attachMedia", json!({"id": id, "kind": "image", "path": p.to_str().unwrap(), "caption": caption}))
                .unwrap();
        }
        h.state_mut()
            .execute(
                "annotation.attachMedia",
                json!({"id": id, "kind": "link", "url": "https://fr.wikipedia.org/wiki/Marivaux", "caption": "Marivaux, pour le ton"}),
            )
            .unwrap();
        open_note(&mut h, &id);
        for i in 0..3 {
            let sha = media_sha(&h, &id, i);
            settle(&mut h, &sha);
        }
        shot(&mut h, name);
    }

    let (mut h, _dir, id) = bal_note("shot-link", false, tall);
    h.state_mut()
        .execute(
            "annotation.attachMedia",
            json!({"id": id, "kind": "link", "url": "https://fr.wikipedia.org/wiki/Les_Fausses_Confidences#Mise_en_sc%C3%A8ne", "caption": "Mise en scène de référence"}),
        )
        .unwrap();
    open_note(&mut h, &id);
    h.get_by_label("Ouvrir…").click();
    step(&mut h, 3);
    shot(&mut h, "03-lien-confirmation-1366x900.png");

    let (mut h, dir, id) = bal_note("shot-refused", false, laptop);
    open_note(&mut h, &id);
    let fake = dir.join("scenario-scanne.png");
    std::fs::write(&fake, b"%PDF-1.7 pas une image").unwrap();
    scriptcraft_ui_egui::annotation_media::attach_file(h.state_mut(), &id, fake.to_str().unwrap());
    step(&mut h, 3);
    shot(&mut h, "04-fichier-refuse-1366x768.png");

    let (mut h, _dir, id) = bal_note("shot-places", false, laptop);
    let armand = para_of(&h, "Quelle chaleur, mon cher Armand !");
    let end = h.state().session.script.paras[armand].text.len();
    h.state_mut().execute("select.range", json!({"anchor": {"para": armand, "off": 0}, "focus": {"para": armand, "off": end}})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Elle a trop chaud."})).unwrap();
    for (anchor, text) in
        [("Madame la Comtesse, vous êtes en avance.", "Quelle chaleur, pour la saison. "), ("Juliette apporte un plateau.", "Quelle chaleur ! ")]
    {
        let p = para_of(&h, anchor);
        h.state_mut().execute("select.range", json!({"anchor": {"para": p, "off": 0}, "focus": {"para": p, "off": 0}})).unwrap();
        h.state_mut().execute("text.insert", json!({"text": text})).unwrap();
    }
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 4);
    let _ = id;
    shot(&mut h, "05-suggestions-de-reancrage-1366x768.png");
}
