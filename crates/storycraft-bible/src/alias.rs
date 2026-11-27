//! Names and aliases: display form versus the normalized key that decides uniqueness.

use unicode_normalization::UnicodeNormalization;

use crate::error::{Result, invalid};

const MAX_NAME_CHARS: usize = 60;
/// A key is a side row id, which the store caps at 128 bytes.
const MAX_KEY_BYTES: usize = 128;

/// The text as shown: trimmed, inner whitespace collapsed to single spaces.
pub fn clean_display(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The identity of a name: NFC, collapsed whitespace, upper case. `"Zoé"`, `"ZOÉ"` and a decomposed `"Zoé"`
/// share one key, which is also how a script cue (always upper case) finds its character.
pub fn alias_key(s: &str) -> Result<String> {
    let display = clean_display(s);
    if display.is_empty() {
        return invalid("a name or alias cannot be empty");
    }
    if display.chars().count() > MAX_NAME_CHARS || display.chars().any(char::is_control) {
        return invalid(format!("name {display:?} is over {MAX_NAME_CHARS} characters or has control characters"));
    }
    let key = display.nfc().collect::<String>().to_uppercase();
    if key.len() > MAX_KEY_BYTES {
        return invalid(format!("name {display:?} is too long once normalized"));
    }
    Ok(key)
}
