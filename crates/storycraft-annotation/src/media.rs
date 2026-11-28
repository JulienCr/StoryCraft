//! What a note can carry besides its text: PNG and JPEG images and http(s) links (D-017, SC-015c).
//!
//! Everything here is pure and runs before any decoder sees a byte: the type of an image is read from
//! its magic bytes (never from a name), and its size and dimensions from its header.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use storycraft_fs::sha256_hex;
use storycraft_project::ids::is_sha256_hex;

use crate::error::{Result, invalid};
use crate::model::{Annotation, MediaKind};

/// Most attachments one note holds.
pub const MAX_MEDIA: usize = 8;
/// Largest image file, bytes.
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
/// Longest side of an image, pixels, as its header says.
pub const MAX_IMAGE_SIDE: u32 = 16_384;
/// Most pixels in one image (64 megapixels), as its header says.
pub const MAX_IMAGE_PIXELS: u64 = 64_000_000;
/// Longest caption, characters.
pub const MAX_CAPTION_CHARS: usize = 200;
/// Longest link, bytes.
pub const MAX_LINK_BYTES: usize = 2048;

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_MAGIC: &[u8] = b"\xff\xd8\xff";

/// One attachment of a note. An image names an asset of the project package by its SHA-256; a link is
/// text and is never fetched. A kind a later version adds is kept as it was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Media {
    pub kind: MediaKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// The file name the author picked, never a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// What the header of an accepted image says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

fn clean_caption(caption: &str) -> Result<String> {
    let flat: Vec<&str> = caption.split_whitespace().collect();
    let text: String = flat.join(" ").chars().filter(|c| !c.is_control()).collect();
    if text.chars().count() > MAX_CAPTION_CHARS {
        return invalid(format!("the caption is longer than {MAX_CAPTION_CHARS} characters"));
    }
    Ok(text)
}

fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    loop {
        if *b.get(i)? != 0xFF {
            return None;
        }
        while *b.get(i)? == 0xFF {
            i += 1;
        }
        let marker = *b.get(i)?;
        i += 1;
        match marker {
            0x00 => return None,
            0x01 | 0xD0..=0xD8 => continue,
            0xD9 | 0xDA => return None,
            _ => {}
        }
        let len = usize::from(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]));
        if len < 2 {
            return None;
        }
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let frame = b.get(i + 3..i + 7)?;
            return Some((u32::from(u16::from_be_bytes([frame[2], frame[3]])), u32::from(u16::from_be_bytes([frame[0], frame[1]]))));
        }
        i += len;
    }
}

fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(8..16)? != b"\0\0\0\x0dIHDR" {
        return None;
    }
    let side = |at: usize| b.get(at..at + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    Some((side(16)?, side(20)?))
}

/// Check an image file before anything decodes it: size, type from the magic bytes, then the header's
/// dimensions against [`MAX_IMAGE_SIDE`] and [`MAX_IMAGE_PIXELS`]. The file name plays no part.
pub fn inspect_image(bytes: &[u8]) -> Result<ImageInfo> {
    if bytes.is_empty() {
        return invalid("the file is empty");
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return invalid(format!("the image is larger than {} MiB", MAX_IMAGE_BYTES / (1024 * 1024)));
    }
    let (mime, size) = if bytes.starts_with(PNG_MAGIC) {
        ("image/png", png_size(bytes))
    } else if bytes.starts_with(JPEG_MAGIC) {
        ("image/jpeg", jpeg_size(bytes))
    } else {
        return invalid("only PNG and JPEG images can be attached");
    };
    let Some((width, height)) = size else { return invalid("the image header cannot be read: the file is damaged") };
    if width == 0 || height == 0 {
        return invalid("the image has no pixels");
    }
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return invalid(format!("the image is wider or taller than {MAX_IMAGE_SIDE} pixels"));
    }
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return invalid(format!("the image has more than {} megapixels", MAX_IMAGE_PIXELS / 1_000_000));
    }
    Ok(ImageInfo { mime, width, height })
}

/// Unicode format characters (category Cf): invisible, yet able to reorder or hide what a person reads.
fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x890..=0x891 | 0x8E2 | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
        | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// A link a note may keep: `http` or `https` (any case), a plain host, no credentials, no space,
/// invisible or control character. Returns it trimmed; nothing else about it is interpreted and it is never fetched.
pub fn check_link(url: &str) -> Result<String> {
    let url = url.trim();
    if url.len() > MAX_LINK_BYTES {
        return invalid(format!("the link is longer than {MAX_LINK_BYTES} bytes"));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || is_format_char(c) || c == '\\') {
        return invalid("a link has no space, invisible or control character, or backslash");
    }
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) else {
        return invalid("only http and https links can be attached");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = authority.split_once(':').map_or((authority, None), |(h, p)| (h, Some(p)));
    let port_ok = port.is_none_or(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    let host_ok = host.bytes().any(|b| b.is_ascii_alphanumeric()) && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    if !host_ok || !port_ok {
        return invalid("the link has no valid host (an address with credentials or odd characters is refused)");
    }
    Ok(url.to_string())
}

/// Whether `bytes` are the file the package knows under `sha256`: a truncated or altered copy is not.
pub fn matches_hash(bytes: &[u8], sha256: &str) -> bool {
    sha256_hex(bytes) == sha256
}

impl Media {
    /// The entry of an image that passed [`inspect_image`] and sits in the package under `sha256`.
    pub fn image(info: ImageInfo, sha256: &str, name: &str, caption: &str) -> Result<Media> {
        if !is_sha256_hex(sha256) {
            return invalid("the image has no valid SHA-256");
        }
        Ok(Media {
            kind: MediaKind::Image,
            sha256: Some(sha256.into()),
            mime: Some(info.mime.into()),
            name: Some(name.into()),
            w: Some(info.width),
            h: Some(info.height),
            url: None,
            caption: clean_caption(caption)?,
            extra: Map::new(),
        })
    }

    pub fn link(url: &str, caption: &str) -> Result<Media> {
        Ok(Media {
            kind: MediaKind::Link,
            sha256: None,
            mime: None,
            name: None,
            w: None,
            h: None,
            url: Some(check_link(url)?),
            caption: clean_caption(caption)?,
            extra: Map::new(),
        })
    }
}

impl Annotation {
    /// The note with `media` added at the end; refused past [`MAX_MEDIA`] or for a copy of what it holds.
    pub fn with_media(&self, media: Media, now_ms: i64) -> Result<Annotation> {
        if !media.kind.is_known() {
            return invalid("this version cannot attach that kind of media");
        }
        if self.media.len() >= MAX_MEDIA {
            return invalid(format!("a note holds at most {MAX_MEDIA} attachments"));
        }
        if self.media.iter().any(|m| m.kind == media.kind && m.sha256 == media.sha256 && m.url == media.url) {
            return invalid("the note already holds this attachment");
        }
        let mut next = self.clone();
        next.media.push(media);
        next.edited_ms = now_ms;
        Ok(next)
    }

    /// The note without attachment `index` (0 = the first added).
    pub fn without_media(&self, index: usize, now_ms: i64) -> Result<Annotation> {
        if index >= self.media.len() {
            return invalid("this note has no such attachment");
        }
        let mut next = self.clone();
        next.media.remove(index);
        next.edited_ms = now_ms;
        Ok(next)
    }
}
