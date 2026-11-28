//! The built-in sample screenplay: an original short scene written for ScriptCraft
//! (dedicated to the public domain, CC0 1.0; see ATTRIBUTION.md).

use scriptcraft_doc::Script;

/// The sample as Fountain.
pub const FOUNTAIN: &str = include_str!("sample.fountain");

/// The sample screenplay, marked English so the spell checker leaves it alone.
pub fn script() -> Script {
    // The one shot is marked `[[shot]]` (see the Fountain crate).
    let mut s = scriptcraft_fountain::parse(FOUNTAIN);
    s.settings.spell_lang = "en".into();
    s
}
