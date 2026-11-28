//! Attachments of a project note in the window (SC-015c): the strip of thumbnails and links in the
//! editor, and the decoding of thumbnails on worker threads.
//!
//! The engine has already checked every file against its header; the decoder here is limited again
//! and its panics are caught, so a damaged file in the package shows a placeholder and nothing else.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use egui::{Align2, Color32, ColorImage, FontId, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui, pos2, vec2};
use storycraft_annotation::{
    Annotation, MAX_CAPTION_CHARS, MAX_IMAGE_BYTES, MAX_IMAGE_SIDE, MAX_MEDIA, Media, MediaKind, check_link, inspect_image, matches_hash,
};

use crate::i18n::Language;
use crate::theme::Tokens;

/// Longest side of a decoded thumbnail, pixels.
const THUMB_PX: u32 = 160;
/// Side of the square a thumbnail is drawn in, points.
const THUMB_PT: f32 = 56.0;
/// Decoders running at once: one, since a 64 MP decode peaks near 500 MiB.
const WORKERS: usize = 1;
/// Most memory a decoder may ask for one image, bytes.
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;

/// Decode the image file at `path`, which the package keeps under `sha256`, into a thumbnail. A file that
/// no longer matches its hash (truncated, altered) is refused, and so is what the engine would have
/// refused (size, type, header dimensions) before the decoder sees a byte; the decoder is limited too.
pub fn decode_thumbnail(path: &Path, sha256: &str) -> Result<ColorImage, String> {
    let file = std::fs::File::open(path).map_err(|_| "the file is missing".to_string())?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("not a file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if !matches_hash(&bytes, sha256) {
        return Err("the file does not match its hash: it is damaged".into());
    }
    let info = inspect_image(&bytes).map_err(|e| e.to_string())?;
    let format = if info.mime == "image/png" { image::ImageFormat::Png } else { image::ImageFormat::Jpeg };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let small = reader.decode().map_err(|e| e.to_string())?.thumbnail(THUMB_PX, THUMB_PX).to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw()))
}

/// How a thumbnail stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thumb {
    Loading,
    Ready,
    /// The file is missing, damaged or refused by the decoder's limits: a placeholder is drawn.
    Broken,
}

enum Slot {
    Loading,
    Ready(TextureHandle),
    Broken,
}

type Done = (String, Result<ColorImage, String>);

/// Thumbnail textures keyed by the asset's SHA-256, decoded off the interface thread.
pub struct Thumbs {
    slots: HashMap<String, Slot>,
    queue: VecDeque<(String, PathBuf)>,
    running: usize,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    /// The project the slots were read for: another project starts again.
    root: Option<PathBuf>,
}

impl Default for Thumbs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Thumbs { slots: HashMap::new(), queue: VecDeque::new(), running: 0, tx, rx, root: None }
    }
}

impl Thumbs {
    /// Forget everything when the project changed, take in what the workers finished, start the next ones.
    fn pump(&mut self, ctx: &egui::Context, root: Option<&Path>) {
        if self.root.as_deref() != root {
            self.slots.clear();
            self.queue.clear();
            self.root = root.map(Path::to_path_buf);
        }
        while let Ok((sha, done)) = self.rx.try_recv() {
            self.running = self.running.saturating_sub(1);
            let slot = match done {
                Ok(img) => Slot::Ready(ctx.load_texture(format!("note-media-{sha}"), img, TextureOptions::LINEAR)),
                Err(_) => Slot::Broken,
            };
            if let Some(s) = self.slots.get_mut(&sha) {
                *s = slot;
            }
        }
        while self.running < WORKERS {
            let Some((sha, path)) = self.queue.pop_front() else { break };
            let (tx, repaint) = (self.tx.clone(), ctx.clone());
            let key = sha.clone();
            let spawned = std::thread::Builder::new().name("note-thumbnail".into()).spawn(move || {
                let done = std::panic::catch_unwind(|| decode_thumbnail(&path, &key)).unwrap_or_else(|_| Err("the decoder failed".into()));
                let _ = tx.send((key, done));
                repaint.request_repaint();
            });
            match spawned {
                Ok(_) => self.running += 1,
                Err(_) => {
                    self.slots.insert(sha, Slot::Broken);
                }
            }
        }
    }

    fn request(&mut self, sha: &str, path: Option<PathBuf>) {
        if self.slots.contains_key(sha) {
            return;
        }
        match path {
            Some(p) => {
                self.slots.insert(sha.to_string(), Slot::Loading);
                self.queue.push_back((sha.to_string(), p));
            }
            None => {
                self.slots.insert(sha.to_string(), Slot::Broken);
            }
        }
    }

    /// Let every failed thumbnail be asked for again: an import may have repaired its file.
    fn retry_broken(&mut self) {
        self.slots.retain(|_, s| !matches!(s, Slot::Broken));
    }

    pub fn status(&self, sha: &str) -> Option<Thumb> {
        self.slots.get(sha).map(|s| match s {
            Slot::Loading => Thumb::Loading,
            Slot::Ready(_) => Thumb::Ready,
            Slot::Broken => Thumb::Broken,
        })
    }
}

/// What the attachments part of the editor remembers between frames.
#[derive(Default)]
pub struct State {
    pub thumbs: Thumbs,
    /// The note the drafts below belong to.
    owner: Option<String>,
    caption: String,
    link: String,
    /// The English text of the last refusal; the screen translates it.
    pub error: Option<String>,
    /// The attachment whose « Ouvrir… » waits for a confirmation, with the address it will open.
    confirming: Option<(usize, String)>,
}

/// What a click in the attachments part asks the editor to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    PickImage,
    AddLink(String),
    Remove(usize),
}

impl State {
    pub fn caption(&self) -> &str {
        &self.caption
    }

    /// Start afresh for note `id` when the editor moved to another note.
    fn follow(&mut self, id: &str) {
        if self.owner.as_deref() != Some(id) {
            *self = State { thumbs: std::mem::take(&mut self.thumbs), owner: Some(id.to_string()), ..State::default() };
        }
    }

    /// Say a command refused: `message` is the engine's English text.
    pub fn refuse(&mut self, message: String) {
        self.error = Some(message);
    }

    /// An attachment went in: the drafts are spent.
    pub fn done(&mut self) {
        self.caption.clear();
        self.link.clear();
        self.error = None;
    }

    pub fn forget_confirmation(&mut self) {
        self.confirming = None;
    }
}

fn meta_line(m: &Media) -> String {
    let kind = match m.mime.as_deref() {
        Some("image/png") => "PNG",
        Some("image/jpeg") => "JPEG",
        _ => "",
    };
    let size = match (m.w, m.h) {
        (Some(w), Some(h)) => format!("{w} × {h}"),
        _ => String::new(),
    };
    [kind.to_string(), size, m.name.clone().unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn elide(text: &str, n: usize) -> String {
    if text.chars().count() <= n { text.to_string() } else { text.chars().take(n).chain(['…']).collect() }
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("//").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or_default().to_string()
}

fn picture_box(ui: &mut Ui, lang: Language, t: &Tokens, slot: Option<&Slot>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(THUMB_PT, THUMB_PT), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, t.panel);
    match slot {
        Some(Slot::Ready(tex)) => {
            let size = tex.size_vec2();
            let scale = (THUMB_PT / size.x).min(THUMB_PT / size.y);
            let fit = Rect::from_center_size(rect.center(), size * scale);
            p.image(tex.id(), fit, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        Some(Slot::Broken) => {
            let stroke = Stroke::new(1.5, t.warn);
            let inner = rect.shrink(8.0);
            p.rect_stroke(inner, 3.0, stroke, egui::StrokeKind::Inside);
            p.line_segment([inner.left_top(), inner.right_bottom()], stroke);
            p.line_segment([inner.right_top(), inner.left_bottom()], stroke);
            resp.on_hover_text(lang.text("Unreadable image: the file is damaged or missing from the project."));
        }
        _ => {
            p.text(rect.center(), Align2::CENTER_CENTER, "…", FontId::proportional(16.0), t.text_soft);
        }
    }
}

fn link_box(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(THUMB_PT, THUMB_PT), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, t.panel);
    p.rect_stroke(rect.shrink(0.5), 4.0, Stroke::new(1.0, t.chrome_line), egui::StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, "http", FontId::proportional(13.0), t.accent);
}

/// The open-in-the-browser question: the whole address, then a choice.
fn confirm_open(ui: &mut Ui, lang: Language, t: &Tokens, st: &mut State, url: &str) {
    egui::Frame::NONE.fill(t.warn_soft).corner_radius(4.0).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.label(RichText::new(lang.text("Open this link in your browser?")).strong().size(12.0));
        ui.label(RichText::new(url).size(11.5).color(t.text));
        ui.label(RichText::new(lang.text("StoryCraft does not visit it: only your browser loads the page.")).size(11.0).color(t.text_soft));
        ui.horizontal(|ui| {
            if ui.button(lang.text("Open")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                st.confirming = None;
            }
            if ui.button(lang.text("Cancel")).clicked() {
                st.confirming = None;
            }
        });
    });
}

fn item(ui: &mut Ui, lang: Language, t: &Tokens, st: &mut State, i: usize, m: &Media) -> Option<Act> {
    let mut act = None;
    let url = m.url.clone().unwrap_or_default();
    let asked = st.confirming.as_ref().is_some_and(|(n, u)| *n == i && *u == url);
    egui::Frame::NONE.fill(t.card).stroke(Stroke::new(1.0, t.chrome_line)).corner_radius(6.0).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            match m.kind {
                MediaKind::Image => picture_box(ui, lang, t, m.sha256.as_deref().and_then(|s| st.thumbs.slots.get(s))),
                _ => link_box(ui, t),
            }
            ui.vertical(|ui| {
                let title = match (m.caption.is_empty(), &m.kind) {
                    (false, _) => m.caption.clone(),
                    (true, MediaKind::Link) => host_of(&url),
                    (true, _) => m.name.clone().unwrap_or_default(),
                };
                ui.label(RichText::new(elide(&title, 60)).strong().size(12.0));
                match &m.kind {
                    MediaKind::Image => {
                        let broken = m.sha256.as_deref().and_then(|s| st.thumbs.status(s)) == Some(Thumb::Broken);
                        if broken {
                            ui.label(
                                RichText::new(lang.text("Unreadable image: the file is damaged or missing from the project."))
                                    .size(11.0)
                                    .color(t.warn),
                            );
                        }
                        ui.label(RichText::new(meta_line(m)).size(11.0).color(t.text_soft));
                    }
                    MediaKind::Link => {
                        ui.label(RichText::new(elide(&url, 70)).size(11.0).color(t.text_soft)).on_hover_text(&url);
                    }
                    MediaKind::Other(k) => {
                        ui.label(
                            RichText::new(lang.format("An attachment of a kind this version does not know ({kind})", &[("kind", k.clone())]))
                                .size(11.0)
                                .color(t.text_soft),
                        );
                    }
                }
                if asked {
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if m.kind == MediaKind::Link {
                        if ui.small_button(lang.text("Copy")).on_hover_text(lang.text("Copy the address")).clicked() {
                            ui.ctx().copy_text(url.clone());
                        }
                        if check_link(&url).is_ok() {
                            if ui
                                .small_button(lang.text("Open…"))
                                .on_hover_text(lang.text("Asks before opening the address in your browser"))
                                .clicked()
                            {
                                st.confirming = Some((i, url.clone()));
                            }
                        } else {
                            ui.label(
                                RichText::new(lang.text("This link cannot be opened: only http and https addresses are.")).size(11.0).color(t.warn),
                            );
                        }
                    }
                    if ui.small_button(lang.text("Remove")).on_hover_text(lang.text("Take it off the note: the file stays in the project")).clicked()
                    {
                        act = Some(Act::Remove(i));
                    }
                });
            });
        });
        if asked {
            confirm_open(ui, lang, t, st, &url);
        }
    });
    ui.add_space(3.0);
    act
}

/// The attachments of the open note: each one, then what adds another. `paths` names the file of each
/// image by its hash.
pub fn section(
    ui: &mut Ui,
    lang: Language,
    t: &Tokens,
    st: &mut State,
    note: &Annotation,
    paths: &HashMap<String, Option<PathBuf>>,
    root: Option<&Path>,
) -> Option<Act> {
    st.follow(&note.id);
    st.thumbs.pump(ui.ctx(), root);
    for m in &note.media {
        if let (MediaKind::Image, Some(sha)) = (&m.kind, &m.sha256) {
            st.thumbs.request(sha, paths.get(sha).cloned().flatten());
        }
    }
    st.thumbs.pump(ui.ctx(), root);
    let mut act = None;
    crate::shell::section(ui, &format!("{} ({}/{MAX_MEDIA})", lang.text("Attachments"), note.media.len()));
    for (i, m) in note.media.iter().enumerate() {
        if let Some(a) = item(ui, lang, t, st, i, m) {
            act = Some(a);
        }
    }
    if note.media.len() >= MAX_MEDIA {
        ui.label(RichText::new(lang.text("This note already holds the 8 attachments it can have.")).size(11.5).color(t.text_soft));
    } else {
        let caption = egui::TextEdit::singleline(&mut st.caption).char_limit(MAX_CAPTION_CHARS).desired_width(f32::INFINITY);
        crate::bible_ui::hinted(ui, caption, lang.text("Caption (optional)"));
        let link = egui::TextEdit::singleline(&mut st.link).desired_width(f32::INFINITY);
        crate::bible_ui::hinted(ui, link, lang.text("Address of a web page (http or https)"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(lang.text("Attach an image…")).on_hover_text(lang.text("PNG or JPEG, up to 20 MiB")).clicked() {
                act = Some(Act::PickImage);
            }
            if ui.add_enabled(!st.link.trim().is_empty(), egui::Button::new(lang.text("Add the link"))).clicked() {
                act = Some(Act::AddLink(st.link.clone()));
            }
        });
    }
    if let Some(e) = &st.error {
        let said = lang.status(e);
        let mut chars = said.chars();
        let sentence: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
        ui.label(RichText::new(sentence).size(11.5).color(Color32::from_rgb(0xd0, 0x3a, 0x3a)));
    }
    act
}

/// The message of a refusal, without the command's own prefix.
fn message(e: &scriptcraft_engine::CmdError) -> String {
    use scriptcraft_engine::CmdError;
    match e {
        CmdError::Failed(m) | CmdError::Params(m) | CmdError::Disabled(m) => m.clone(),
        other => other.to_string(),
    }
}

fn attach(app: &mut crate::ScriptApp, mut params: serde_json::Value) {
    params["caption"] = serde_json::Value::String(app.annotation_ui.media.caption().to_string());
    match app.session.run("annotation.attachMedia", &params) {
        Ok(_) => {
            app.annotation_ui.media.done();
            app.annotation_ui.media.thumbs.retry_broken();
        }
        Err(e) => app.annotation_ui.media.refuse(message(&e)),
    }
}

/// Attach the image file at `path` to note `id`; a refusal is kept for the editor to say.
pub fn attach_file(app: &mut crate::ScriptApp, id: &str, path: &str) {
    attach(app, serde_json::json!({"id": id, "kind": "image", "path": path}));
}

fn pick_image(app: &crate::ScriptApp) -> Option<String> {
    if !app.dialogs {
        return None;
    }
    let lang = app.prefs.appearance.language;
    let chosen = rfd::FileDialog::new().set_title(lang.text("Attach an image…")).add_filter(lang.text("Images"), &["png", "jpg", "jpeg"]).pick_file();
    chosen.map(|p| p.display().to_string())
}

/// Do what a click in the attachments of note `id` asked.
pub fn apply(app: &mut crate::ScriptApp, id: &str, act: Act) {
    match act {
        Act::PickImage => {
            if let Some(path) = pick_image(app) {
                attach_file(app, id, &path);
            }
        }
        Act::AddLink(url) => attach(app, serde_json::json!({"id": id, "kind": "link", "url": url})),
        Act::Remove(index) => {
            app.annotation_ui.media.forget_confirmation();
            app.annotation_ui.media.error = None;
            app.run("annotation.detachMedia", serde_json::json!({"id": id, "index": index}));
        }
    }
}

/// How the thumbnail of the image with this hash stands, `None` before it was ever asked for.
pub fn thumb_status(app: &crate::ScriptApp, sha256: &str) -> Option<Thumb> {
    app.annotation_ui.media.thumbs.status(sha256)
}
