//! Rules for the opaque strings the store accepts: ids, fingerprints, table names, paths.

use unicode_normalization::UnicodeNormalization;

use crate::error::{Result, invalid};

/// Longest id accepted (ADR-003 section 16: `doc_id` names a folder under `backups/`).
pub const MAX_ID_LEN: usize = 64;
const MAX_FINGERPRINT_LEN: usize = 128;
const MAX_ROW_ID_LEN: usize = 128;

/// Characters Windows refuses in a file name (`:` also blocks drive prefixes); `/` and `\` are handled apart.
const WINDOWS_FORBIDDEN: &str = "<>:\"|?*";
/// Suffix of `storycraft_fs` temporaries; `recover` deletes every file that ends with it.
const TEMP_SUFFIX: &str = ".sc-tmp";

fn is_reserved_device_name(s: &str) -> bool {
    let up = s.to_ascii_uppercase();
    matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((up.starts_with("COM") || up.starts_with("LPT")) && up.len() == 4 && up.as_bytes()[3].is_ascii_digit())
}

/// Document, block, scene, project and asset-less ids: byte-comparable and safe as a file name on every platform.
pub fn validate_id(what: &str, id: &str) -> Result<()> {
    let ok = !id.is_empty() && id.len() <= MAX_ID_LEN && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !ok || is_reserved_device_name(id) {
        return invalid(format!("{what} {id:?} is not a path-safe opaque id (1 to {MAX_ID_LEN} of A-Z a-z 0-9 - _)"));
    }
    Ok(())
}

/// A fingerprint is `<algorithm>:<digest>`; the prefix lets the algorithm change without rewriting rows.
pub fn validate_fingerprint(fp: &str) -> Result<()> {
    let ok = fp.len() <= MAX_FINGERPRINT_LEN
        && fp.split_once(':').is_some_and(|(alg, digest)| {
            alg.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && alg.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                && !digest.is_empty()
                && digest.bytes().all(|b| b.is_ascii_graphic())
        });
    if !ok {
        return invalid(format!("fingerprint {fp:?} must look like \"v1:<digest>\""));
    }
    Ok(())
}

/// Name of a side table or of an identity event kind: lowercase, digits, underscore.
pub fn validate_name(what: &str, name: &str) -> Result<()> {
    let ok = name.len() <= 32
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !ok {
        return invalid(format!("{what} {name:?} must be 1 to 32 of a-z 0-9 _, starting with a letter"));
    }
    Ok(())
}

/// Key of a row in a side table: free text, but no control characters.
pub fn validate_row_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > MAX_ROW_ID_LEN || id.chars().any(char::is_control) {
        return invalid(format!("side row id {id:?} must be 1 to {MAX_ROW_ID_LEN} bytes without control characters"));
    }
    Ok(())
}

/// Package-relative document path: `scripts/...`, forward slashes, no traversal, portable names (ARCH-050, QA-017).
pub fn validate_rel_path(p: &str) -> Result<()> {
    let bad = |why: &str| invalid(format!("unsafe path {p:?}: {why}"));
    if p.is_empty() || p.len() > 200 {
        return bad("empty or too long");
    }
    if p.contains('\\') || p.starts_with('/') || p.chars().any(|c| c.is_control() || WINDOWS_FORBIDDEN.contains(c)) {
        return bad("separator, drive, control or Windows-forbidden character");
    }
    let mut comps = p.split('/');
    if comps.next() != Some("scripts") {
        return bad("documents live under scripts/");
    }
    let mut any = false;
    for c in comps {
        any = true;
        let stem = c.split('.').next().unwrap_or("");
        if c.is_empty() || c == "." || c == ".." || c.ends_with('.') || c.ends_with(' ') || is_reserved_device_name(stem) {
            return bad("component not portable");
        }
        if c.to_ascii_lowercase().ends_with(TEMP_SUFFIX) {
            return bad("the suffix .sc-tmp is reserved for temporaries that recovery deletes");
        }
    }
    if !any {
        return bad("no file name");
    }
    Ok(())
}

/// The key two document paths collide on: canonically equivalent spellings (NFC or NFD, what macOS
/// file systems fold) and letters differing only by case give the same key.
pub fn path_collision_key(path: &str) -> String {
    path.nfd().collect::<String>().to_lowercase().nfd().collect()
}

/// A lowercase hex SHA-256.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// MIME type shape `type/subtype` (RFC 6838 characters), not a registry lookup.
pub fn validate_mime(mime: &str) -> Result<()> {
    let ok = mime.len() <= 127
        && mime.split_once('/').is_some_and(|(t, s)| {
            let part = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&b));
            part(t) && part(s)
        });
    if !ok {
        return invalid(format!("MIME type {mime:?} must look like type/subtype"));
    }
    Ok(())
}
