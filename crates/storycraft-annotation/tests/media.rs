//! Attachments of a note: what an image header may say, which links are kept, and the cap per note.

use storycraft_annotation::*;

/// The first 33 bytes of a PNG: magic and IHDR, the part the limits read. No pixel data follows.
fn png_header(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
    b
}

/// A JPEG that stops after its frame header, with one APP0 segment in front of it.
fn jpeg_header(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    b.extend(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    b.extend([0xFF, 0xC0, 0x00, 0x11, 8]);
    b.extend(h.to_be_bytes());
    b.extend(w.to_be_bytes());
    b.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

fn padded(mut bytes: Vec<u8>, len: usize) -> Vec<u8> {
    bytes.resize(len, 0);
    bytes
}

fn refused(bytes: &[u8]) -> String {
    inspect_image(bytes).unwrap_err().to_string()
}

#[test]
fn rejects_wrong_magic_oversize_and_header_bomb() {
    let info = inspect_image(&png_header(640, 480)).unwrap();
    assert_eq!((info.mime, info.width, info.height), ("image/png", 640, 480));
    let info = inspect_image(&jpeg_header(1920, 1080)).unwrap();
    assert_eq!((info.mime, info.width, info.height), ("image/jpeg", 1920, 1080));

    let at_limit = padded(png_header(10, 10), MAX_IMAGE_BYTES);
    assert!(inspect_image(&at_limit).is_ok(), "20 MiB is the most an image may weigh");
    let over = padded(png_header(10, 10), MAX_IMAGE_BYTES + 1);
    assert!(refused(&over).contains("larger than 20 MiB"));

    assert!(inspect_image(&png_header(16_384, 1)).is_ok());
    assert!(inspect_image(&png_header(1, 16_384)).is_ok());
    assert!(refused(&png_header(16_385, 1)).contains("16384"));
    assert!(refused(&png_header(1, 16_385)).contains("16384"));
    assert!(refused(&png_header(u32::MAX, u32::MAX)).contains("16384"), "a header bomb is refused from its header alone");
    assert!(refused(&jpeg_header(u16::MAX, 1)).contains("16384"));

    assert!(inspect_image(&png_header(8000, 8000)).is_ok(), "64 000 000 pixels fit");
    assert!(refused(&png_header(8000, 8001)).contains("megapixels"));
    assert!(refused(&jpeg_header(16_000, 4001)).contains("megapixels"));

    for (what, bytes) in [
        ("empty", Vec::new()),
        ("text", b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()),
        ("gif", b"GIF89a\x01\0\x01\0\0\0\0".to_vec()),
        ("pdf", b"%PDF-1.7\n".to_vec()),
        ("half a PNG signature", b"\x89PNG\r\n".to_vec()),
    ] {
        assert!(inspect_image(&bytes).is_err(), "{what}");
    }
    assert!(refused(b"GIF89a\x01\0\x01\0\0\0\0").contains("PNG and JPEG"));
}

#[test]
fn a_truncated_or_zero_sized_header_is_refused_and_never_read_past_its_end() {
    let png = png_header(10, 10);
    for cut in 0..png.len() {
        let _ = inspect_image(&png[..cut]);
    }
    assert!(inspect_image(&png[..20]).is_err());
    assert!(refused(&png_header(0, 10)).contains("no pixels"));
    let jpeg = jpeg_header(10, 10);
    for cut in 0..jpeg.len() {
        let _ = inspect_image(&jpeg[..cut]);
    }
    assert!(inspect_image(&jpeg[..jpeg.len() - 14]).is_err(), "the frame header is cut");
    assert!(refused(&jpeg_header(0, 5)).contains("no pixels"));
    let mut no_frame = vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02];
    no_frame.extend([0; 40]);
    assert!(inspect_image(&no_frame).is_err(), "pixel data before any frame header");
    let mut spun = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x00];
    spun.extend([0xFF; 64]);
    assert!(inspect_image(&spun).is_err(), "a zero-length segment ends the walk");
}

#[test]
fn link_media_accepts_only_http_and_https() {
    for ok in [
        "http://example.com",
        "https://example.com/a/b?c=d#e",
        "HTTPS://Example.COM/Path",
        "  https://example.com:8443/x  ",
        "https://sub.domain-1.example.org/é?q=ü",
        "http://192.168.0.1:80/",
    ] {
        assert_eq!(check_link(ok).unwrap(), ok.trim(), "{ok}");
    }
    for bad in [
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        "javascript://https://example.com/%0aalert(1)",
        "file:///etc/passwd",
        "data:text/html,<script>alert(1)</script>",
        "ftp://example.com/x",
        "ftp://example.com",
        "javascript:example.com",
        "JaVaScRiPt:example.com",
        "file:example.com",
        "data:example.com",
        "https://example.com/\u{202e}txt.exe",
        "https://exam\u{200b}ple.com",
        "https://example.com/\u{200b}",
        "https://example.com/\u{feff}",
        "https://example.com/\u{ad}",
        "mailto:a@b.c",
        "//example.com/x",
        "example.com",
        "https:/example.com",
        "https://",
        "http:///path",
        "https://user:secret@example.com/",
        "https://example.com\\@evil.test",
        "https://exa mple.com",
        "https://example.com/a b",
        "https://example.com/\nx",
        "https://example.com:port/",
        "https://example.com:/",
        "https://[::1]/",
        "",
        "   ",
    ] {
        assert!(check_link(bad).is_err(), "{bad:?} must be refused");
    }
    let long = format!("https://example.com/{}", "a".repeat(MAX_LINK_BYTES));
    assert!(check_link(&long).is_err());
    let exact = format!("https://example.com/{}", "a".repeat(MAX_LINK_BYTES - "https://example.com/".len()));
    assert!(check_link(&exact).is_ok());
}

fn note() -> Annotation {
    let new = NewAnnotation {
        anchor: Anchor::block("doc-1", "block-1"),
        text: "Check".into(),
        category: None,
        private: None,
        author: String::new(),
        origin: Origin::Human,
    };
    Annotation::create("n-1", new, 100).unwrap()
}

fn link(n: usize) -> Media {
    Media::link(&format!("https://example.com/{n}"), "").unwrap()
}

#[test]
fn a_note_holds_eight_attachments_no_copies_and_removes_by_position() {
    let mut n = note();
    for i in 0..MAX_MEDIA {
        n = n.with_media(link(i), 200 + i as i64).unwrap();
    }
    assert_eq!((n.media.len(), n.edited_ms), (8, 207));
    assert!(n.with_media(link(99), 300).unwrap_err().to_string().contains("at most 8"));
    assert!(note().with_media(link(1), 1).unwrap().with_media(link(1), 2).is_err(), "the same link twice");

    let image = Media::image(ImageInfo { mime: "image/png", width: 3, height: 2 }, &"ab".repeat(32), "scan.png", "  A  caption ").unwrap();
    assert_eq!((image.caption.as_str(), image.w, image.h), ("A caption", Some(3), Some(2)));
    let with = note().with_media(image.clone(), 5).unwrap();
    assert!(with.with_media(image, 6).is_err(), "the same image twice");

    let without = n.without_media(0, 400).unwrap();
    assert_eq!((without.media.len(), without.media[0].url.as_deref()), (7, Some("https://example.com/1")));
    assert!(n.without_media(8, 400).is_err());
    assert!(note().without_media(0, 1).is_err());
}

#[test]
fn captions_are_one_line_and_at_most_two_hundred_characters() {
    let ok = "é".repeat(MAX_CAPTION_CHARS);
    assert_eq!(Media::link("https://example.com", &ok).unwrap().caption, ok);
    assert!(Media::link("https://example.com", &"é".repeat(MAX_CAPTION_CHARS + 1)).is_err());
    assert_eq!(Media::link("https://example.com", "a\n\tb\u{7}").unwrap().caption, "a b");
    let bad_sha = Media::image(ImageInfo { mime: "image/png", width: 1, height: 1 }, "../etc/passwd", "x.png", "");
    assert!(bad_sha.is_err(), "an image is only ever named by a SHA-256");
}

#[test]
fn media_survive_the_row_codec_and_an_unknown_kind_is_kept() {
    let n = note().with_media(link(1), 5).unwrap();
    let row = n.to_row();
    assert_eq!(row["media"][0]["kind"], "link");
    assert_eq!(Annotation::from_row(&row).unwrap(), n);
    assert!(note().to_row().get("media").is_none(), "a note without media writes the row it always wrote");

    let mut later = row.clone();
    later["media"] = serde_json::json!([{"kind": "audio", "sha256": "x", "duration": 12}]);
    let read = Annotation::from_row(&later).unwrap();
    assert_eq!(read.media[0].kind, MediaKind::Other("audio".into()));
    assert_eq!(read.to_row(), later, "a kind this version does not know is written back as it was read");
    assert!(read.with_media(link(2), 9).is_ok(), "an unknown attachment still counts toward the cap, and does not block a new one");
    assert!(read.with_media(Media { kind: MediaKind::Other("audio".into()), ..link(3) }, 9).is_err());
}
