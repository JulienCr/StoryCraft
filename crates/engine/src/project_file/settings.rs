//! The `doc_settings` row: what a project keeps of a document's `Settings` (issue #95).
//!
//! `spellLang` and `theatre` keep their own keys, as in rows written before this module. Every other
//! setting that differs from the document's baseline sits under `settings`, with a format version.

use scriptcraft_doc::{Element, ElementFormat, Script, Settings, TheatreStyle};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

/// Key of the versioned block holding the settings other than the spelling language and the theatre profile.
const KEY: &str = "settings";
/// Version of that block; a block from a newer version is ignored rather than misread.
const VERSION: u64 = 1;

/// What a document starts from: the defaults, or its theatre profile's formats.
fn baseline(theatre: Option<TheatreStyle>) -> Settings {
    theatre.map_or_else(Settings::default, Settings::for_theatre)
}

fn put<T: Serialize + PartialEq>(out: &mut Map<String, Value>, key: &str, now: &T, base: &T) {
    if now != base
        && let Ok(v) = serde_json::to_value(now)
    {
        out.insert(key.into(), v);
    }
}

fn take<T: DeserializeOwned>(block: &Map<String, Value>, key: &str, into: &mut T) {
    if let Some(v) = block.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()) {
        *into = v;
    }
}

/// The block of settings that differ from the baseline; empty when none does.
fn differing(st: &Settings) -> Map<String, Value> {
    // Naming every field keeps a new `Settings` field from being silently left out of the row.
    let Settings {
        show_scene_numbers,
        more_contd,
        auto_contd,
        title_page,
        elements,
        pages_locked,
        scene_numbers_locked,
        page,
        revision,
        voices,
        scene_letters,
        track,
        spell_lang: _,
        theatre: _,
    } = st;
    let b = baseline(st.theatre);
    let mut out = Map::new();
    put(&mut out, "showSceneNumbers", show_scene_numbers, &b.show_scene_numbers);
    put(&mut out, "moreContd", more_contd, &b.more_contd);
    put(&mut out, "autoContd", auto_contd, &b.auto_contd);
    put(&mut out, "titlePage", title_page, &b.title_page);
    put(&mut out, "pagesLocked", pages_locked, &b.pages_locked);
    put(&mut out, "sceneNumbersLocked", scene_numbers_locked, &b.scene_numbers_locked);
    put(&mut out, "sceneLetters", scene_letters, &b.scene_letters);
    put(&mut out, "page", page, &b.page);
    put(&mut out, "revision", revision, &b.revision);
    put(&mut out, "voices", voices, &b.voices);
    put(&mut out, "track", track, &b.track);
    let mut formats = Map::new();
    for e in Element::ALL {
        put(&mut formats, e.id(), &elements.get(e), &b.elements.get(e));
    }
    if !formats.is_empty() {
        out.insert("elements".into(), Value::Object(formats));
    }
    out
}

/// The `doc_settings` row that `script` calls for (none when it keeps the defaults).
pub(super) fn settings_row(script: &Script) -> Option<Value> {
    let st = &script.settings;
    let mut row = Map::new();
    if !st.spell_lang.is_empty() {
        row.insert("spellLang".into(), json!(st.spell_lang));
    }
    if let Some(style) = st.theatre {
        row.insert("theatre".into(), json!(style.id()));
    }
    let mut block = differing(st);
    if !block.is_empty() {
        block.insert("v".into(), json!(VERSION));
        row.insert(KEY.into(), Value::Object(block));
    }
    (!row.is_empty()).then_some(Value::Object(row))
}

/// Put what a `doc_settings` row holds into `settings`: the spelling language (none when absent or
/// unsupported), the theatre profile with the paper and formats derived from its style, and the
/// stored differences on top. A value that cannot be read leaves the baseline in place.
pub(super) fn apply_stored_settings(settings: &mut Settings, row: Option<Value>) {
    let text = |key: &str| row.as_ref().and_then(|r| r.get(key)).and_then(Value::as_str).unwrap_or("");
    let theatre = TheatreStyle::parse(text("theatre"));
    let mut next = baseline(theatre);
    next.spell_lang = crate::cmd::spell::normalize_lang(text("spellLang")).unwrap_or("").to_string();
    let block = row.as_ref().and_then(|r| r.get(KEY)).and_then(Value::as_object);
    if let Some(block) = block.filter(|b| b.get("v").and_then(Value::as_u64).unwrap_or(0) <= VERSION) {
        take(block, "showSceneNumbers", &mut next.show_scene_numbers);
        take(block, "moreContd", &mut next.more_contd);
        take(block, "autoContd", &mut next.auto_contd);
        take(block, "titlePage", &mut next.title_page);
        take(block, "pagesLocked", &mut next.pages_locked);
        take(block, "sceneNumbersLocked", &mut next.scene_numbers_locked);
        take(block, "sceneLetters", &mut next.scene_letters);
        take(block, "page", &mut next.page);
        take(block, "revision", &mut next.revision);
        take(block, "voices", &mut next.voices);
        take(block, "track", &mut next.track);
        for (key, value) in block.get("elements").and_then(Value::as_object).into_iter().flatten() {
            if let (Some(e), Ok(f)) = (Element::parse(key), serde_json::from_value::<ElementFormat>(value.clone())) {
                next.elements.set(e, f);
            }
        }
        next.page.header.clean();
        next.page.footer.clean();
        next.revision.normalize();
        next.voices.normalize();
    }
    *settings = next;
}

#[cfg(test)]
mod tests {
    use scriptcraft_doc::{Align, Paper};

    use super::*;

    fn script_with(st: Settings) -> Script {
        Script { settings: st, ..Script::default() }
    }

    fn loaded(row: Option<Value>) -> Settings {
        let mut st = Settings::default();
        apply_stored_settings(&mut st, row);
        st
    }

    /// One settings value per field, each away from its default.
    fn customised() -> Settings {
        let mut st = Settings {
            show_scene_numbers: true,
            more_contd: false,
            auto_contd: false,
            title_page: false,
            pages_locked: true,
            scene_numbers_locked: true,
            scene_letters: true,
            spell_lang: "en".into(),
            ..Settings::default()
        };
        st.page.paper = Paper::A4;
        st.page.footer.center = "{title}".into();
        st.revision.active = 3;
        st.revision.tracking = true;
        st.voices.narrator = Some("Narrator".into());
        st.track.on = true;
        let mut f = st.elements.get(Element::Dialogue);
        (f.left, f.align, f.spacing, f.new_page, f.enter) = (2.1, Align::Center, 2, true, Element::Shot);
        st.elements.set(Element::Dialogue, f);
        st
    }

    #[test]
    fn every_field_round_trips_through_the_row() {
        let st = customised();
        let row = settings_row(&script_with(st.clone()));
        assert_eq!(loaded(row), st);
    }

    #[test]
    fn a_theatre_document_stores_only_what_leaves_its_profile() {
        let plain = Settings::for_theatre(TheatreStyle::Inline);
        assert_eq!(settings_row(&script_with(plain.clone())), Some(json!({"theatre": "inline"})));
        let mut st = plain;
        st.page.paper = Paper::Letter;
        let row = settings_row(&script_with(st.clone())).unwrap();
        assert!(row[KEY].get("page").is_some() && row[KEY].get("elements").is_none(), "{row}");
        assert_eq!(loaded(Some(row)), st, "a field set back to the plain default is stored explicitly");
    }

    #[test]
    fn rows_written_before_the_settings_block_load_unchanged() {
        assert_eq!(loaded(Some(json!({"spellLang": "en"}))).spell_lang, "en");
        assert_eq!(loaded(Some(json!({"spellLang": "en"}))).page, Settings::default().page);
        let play = loaded(Some(json!({"theatre": "stacked"})));
        assert_eq!(play, Settings::for_theatre(TheatreStyle::Stacked));
        assert_eq!(loaded(None), Settings::default());
    }

    #[test]
    fn a_default_document_stores_no_settings_block() {
        assert_eq!(settings_row(&script_with(Settings::default())), None);
    }

    #[test]
    fn unreadable_values_keep_the_baseline_and_a_newer_block_is_ignored() {
        let row = json!({"settings": {"v": 1, "page": "A4", "moreContd": 3, "elements": {"action": {"left": "x"}, "nope": {}}, "titlePage": false}});
        let st = loaded(Some(row));
        assert_eq!(st.page, Settings::default().page);
        assert!(st.more_contd && !st.title_page, "the readable value still applies");
        assert_eq!(st.elements, Settings::default().elements);
        assert_eq!(loaded(Some(json!({"settings": {"v": 99, "titlePage": false}}))), Settings::default());
    }

    #[test]
    fn hostile_element_formats_are_clamped() {
        let hostile = json!({"settings": {"v": 1, "elements": {"action": {
            "left": 99.0, "right": -4.0, "before": 200, "align": "left", "uppercase": false,
            "enter": "action", "tab": "action", "tabEmpty": "action", "spacing": 9
        }}}});
        let f = loaded(Some(hostile)).elements.get(Element::Action);
        assert!(f.left <= 8.0 && f.right <= 8.5 && f.right >= f.left + 0.5 && f.before <= 6 && f.spacing <= 3, "{f:?}");
    }
}
