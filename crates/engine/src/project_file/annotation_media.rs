//! Attachments and anchor suggestions of project notes (SC-015c): `annotation.attachMedia`,
//! `annotation.detachMedia` and `annotation.suggestAnchors`.
//!
//! An image goes into the project package through the one asset store (`Project::import_asset`);
//! the note keeps its SHA-256, so two notes using one file share one asset. A refused attachment
//! writes nothing: the file is checked, and the row validated, before the asset is stored.

use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use storycraft_annotation::{AnchorKind, MAX_IMAGE_BYTES, MAX_MEDIA, Media, inspect_image, suggest};
use storycraft_fs::sha256_hex;
use storycraft_project::AssetMeta;

use super::annotation::{AnchorState, check_room, open, replace, stored, views};
use super::{ProjectLink, now_ms};
use crate::{CmdError, CmdResult, Session, p};

/// Longest file name kept with an attachment, bytes (the asset store's own limit).
const MAX_NAME_BYTES: usize = 255;

/// A place in the script that holds the words of a note whose passage moved: the author decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorSuggestion {
    pub block_id: String,
    pub para: usize,
    /// Where the quote sits in the block, in bytes.
    pub range: Range<usize>,
    /// The block's text now.
    pub text: String,
}

fn refused(e: impl std::fmt::Display) -> CmdError {
    CmdError::Failed(e.to_string())
}

/// The name of a file as a note keeps it: no folder, no control character, at most 255 bytes.
fn clean_name(path: &Path) -> String {
    let raw = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut name = String::new();
    for c in raw.chars().filter(|c| !c.is_control()) {
        if name.len() + c.len_utf8() > MAX_NAME_BYTES {
            break;
        }
        name.push(c);
    }
    if name.trim().is_empty() { "image".into() } else { name }
}

/// The bytes of the file at `path`, read at most one byte past the limit so a huge or endless file
/// costs 20 MiB and is then refused by size.
fn read_image(path: &str) -> Result<Vec<u8>, CmdError> {
    let meta = std::fs::metadata(path).map_err(|_| refused("the file cannot be read"))?;
    if !meta.is_file() {
        return Err(refused("the path is not a file"));
    }
    let file = std::fs::File::open(path).map_err(|_| refused("the file cannot be read"))?;
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| refused("the file cannot be read"))?;
    Ok(bytes)
}

/// The image the command names: checked, then stored. Returns the entry the note will hold.
fn stage_image(v: &Value, caption: &str) -> Result<(Media, Vec<u8>, String), CmdError> {
    let path = p::req_str(v, "path")?;
    let bytes = read_image(path)?;
    let info = inspect_image(&bytes).map_err(refused)?;
    let name = clean_name(Path::new(path));
    let media = Media::image(info, &sha256_hex(&bytes), &name, caption).map_err(refused)?;
    Ok((media, bytes, name))
}

fn store_image(link: &ProjectLink, media: &Media, bytes: &[u8], name: &str) -> Result<(), CmdError> {
    let mime = media.mime.as_deref().unwrap_or("application/octet-stream");
    let meta = AssetMeta { mime, original_name: Some(name), provenance: json!({"source": "file", "name": name}) };
    link.with_project(|pr| pr.import_asset(bytes, &meta))
        .map(|_| ())
        .map_err(|_| CmdError::Failed("the image could not be stored in the project".into()))
}

/// `annotation.attachMedia`.
pub(crate) fn attach_media(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    if note.media.len() >= MAX_MEDIA {
        return Err(refused(format!("a note holds at most {MAX_MEDIA} attachments")));
    }
    check_room(&link)?;
    let caption = p::str(v, "caption").unwrap_or("");
    let (media, file, label) = match p::req_str(v, "kind")? {
        "image" => {
            let (media, bytes, name) = stage_image(v, caption)?;
            (media, Some((bytes, name)), "Attach image")
        }
        "link" => (Media::link(p::req_str(v, "url")?, caption).map_err(refused)?, None, "Attach link"),
        _ => return Err(CmdError::Params("`kind` is \"image\" or \"link\"".into())),
    };
    let next = note.with_media(media.clone(), now_ms()).map_err(refused)?;
    if let Some((bytes, name)) = &file {
        store_image(&link, &media, bytes, name)?;
    }
    replace(s, &link, label, row, Some(next), &note.id)
}

/// `annotation.detachMedia`: the attachment leaves the note; an image's file stays in the package.
pub(crate) fn detach_media(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    let next = note.without_media(p::req_usize(v, "index")?, now_ms()).map_err(refused)?;
    replace(s, &link, "Remove attachment", row, Some(next), &note.id)
}

impl AnchorSuggestion {
    fn to_json(&self) -> Value {
        json!({"block": self.block_id, "para": self.para, "start": self.range.start, "end": self.range.end, "text": self.text})
    }
}

impl Session {
    /// Where the words of note `id` are now, for a note whose block is gone or whose passage changed:
    /// every block that holds them, in script order. Nothing is changed; the author confirms one with
    /// `annotation.reanchor`. Empty for a note that is where it says, or that has no quoted words.
    pub fn anchor_suggestions(&self, id: &str) -> Result<Vec<AnchorSuggestion>, String> {
        let Some(link) = &self.project else { return Err("no project is open".into()) };
        let all = views(&self.script, link)?;
        let Some(view) = all.iter().find(|v| v.note.id == id) else { return Err(format!("no note has the id {id}")) };
        if view.note.anchor.kind != AnchorKind::Selection || !matches!(view.state, AnchorState::Orphaned | AnchorState::PassageLost) {
            return Ok(Vec::new());
        }
        let blocks: Vec<(String, String)> = self.script.paras.iter().filter_map(|q| q.id.map(|b| (b.to_string(), q.text.clone()))).collect();
        let at = |block: &str| self.script.paras.iter().position(|q| q.id.is_some_and(|b| b.to_string() == block));
        Ok(suggest(&view.note.anchor, &blocks)
            .into_iter()
            .filter_map(|x| {
                let para = at(&x.block_id)?;
                Some(AnchorSuggestion { text: self.script.paras[para].text.clone(), block_id: x.block_id, para, range: x.range })
            })
            .collect())
    }

    /// The file of the asset `sha256` in the open project's package, when it is a valid hash (the file may be missing).
    pub fn asset_file(&self, sha256: &str) -> Option<PathBuf> {
        self.project.as_ref()?.with_project(|pr| pr.asset_path(sha256)).ok()
    }
}

/// `annotation.suggestAnchors`.
pub(crate) fn suggest_anchors(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "id")?;
    let found = s.anchor_suggestions(id).map_err(CmdError::Failed)?;
    Ok(json!({"id": id, "suggestions": found.iter().map(AnchorSuggestion::to_json).collect::<Vec<_>>()}))
}
