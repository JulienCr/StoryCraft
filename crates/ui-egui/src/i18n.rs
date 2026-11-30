//! Embedded UI catalogues. Add a locale file and one registry entry below to add a language.
//! English source strings are stable keys and fallback text; document text and command IDs stay unchanged.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

macro_rules! languages {
    ($($variant:ident, $code:literal, $name:literal, $file:literal);+ $(;)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Language {
            #[default]
            #[serde(rename = "en")]
            English,
            $(#[serde(rename = $code)] $variant,)+
        }
        impl Language {
            pub const ALL: &'static [Self] = &[Self::English, $(Self::$variant,)+];
            pub fn code(self) -> &'static str {
                match self { Self::English => "en", $(Self::$variant => $code,)+ }
            }
            pub fn name(self) -> &'static str {
                match self { Self::English => "English", $(Self::$variant => $name,)+ }
            }
            fn source(self) -> &'static str {
                match self { Self::English => include_str!("../locales/en.json"), $(Self::$variant => include_str!($file),)+ }
            }
        }
    };
}
languages! {
    French, "fr", "Français", "../locales/fr.json";
    Russian, "ru", "Русский", "../locales/ru.json";
}

/// What `annotation.*` says when too many project changes wait for one save (the engine's text, which the window translates).
const ROOM_REFUSAL: &str = "{max} project changes are waiting to be saved, which is the most one save takes: save the project first";

impl Language {
    /// The language of a profile that never saved a choice; [`Language::default`] stays English, the
    /// fallback text of every catalogue.
    pub const UI_DEFAULT: Self = Self::French;

    fn catalog(self) -> &'static BTreeMap<String, String> {
        static CATALOGS: OnceLock<BTreeMap<Language, BTreeMap<String, String>>> = OnceLock::new();
        static EMPTY: OnceLock<BTreeMap<String, String>> = OnceLock::new();
        CATALOGS
            .get_or_init(|| Self::ALL.iter().map(|language| (*language, serde_json::from_str(language.source()).unwrap_or_default())).collect())
            .get(&self)
            .unwrap_or_else(|| EMPTY.get_or_init(BTreeMap::new))
    }

    pub fn text(self, english: &str) -> &str {
        self.catalog().get(english).map_or(english, String::as_str)
    }

    pub fn format(self, key: &str, values: &[(&str, String)]) -> String {
        render(self.catalog(), key, values)
    }

    /// `n` with its noun: the `one` key for a singular count (0 and 1 in French), else `many`; both carry `{n}`.
    pub fn count(self, n: usize, one: &str, many: &str) -> String {
        let singular = if self == Self::French { n < 2 } else { n == 1 };
        self.format(if singular { one } else { many }, &[("n", n.to_string())])
    }

    pub fn status(self, message: &str) -> String {
        // The engine's refusal when one save would carry too many project changes: its text is fixed, its number is not.
        if let Some((max, _)) = message.split_once(' ').filter(|(n, _)| n.parse::<u64>().is_ok())
            && ROOM_REFUSAL.replacen("{max}", max, 1) == message
        {
            return self.format(ROOM_REFUSAL, &[("max", max.into())]);
        }
        for (caption, key, name) in [
            ("Opened ", "Opened {name}", "name"),
            ("Saved ", "Saved {name}", "name"),
            ("Exported the breakdown to ", "Exported the breakdown to {path}", "path"),
        ] {
            if let Some(value) = message.strip_prefix(caption) {
                return self.format(key, &[(name, value.into())]);
            }
        }
        self.text(message).to_string()
    }

    pub fn category(self, name: &str) -> &str {
        if scriptcraft_doc::TAG_CATEGORIES.iter().any(|(standard, _)| *standard == name) { self.text(name) } else { name }
    }
}

fn render(catalog: &BTreeMap<String, String>, key: &str, values: &[(&str, String)]) -> String {
    let mut rest = catalog.get(key).map_or(key, String::as_str);
    let mut out = String::new();
    while let Some((before, tail)) = rest.split_once('{') {
        out.push_str(before);
        let Some((name, after)) = tail.split_once('}') else {
            out.push('{');
            out.push_str(tail);
            return out;
        };
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            out.push_str(value);
        } else {
            out.push('{');
            out.push_str(name);
            out.push('}');
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalogs_have_matching_keys_and_placeholders() {
        let english: BTreeMap<String, String> = serde_json::from_str(Language::English.source()).unwrap();
        for language in Language::ALL {
            let catalog: BTreeMap<String, String> = serde_json::from_str(language.source()).unwrap();
            assert_eq!(catalog.keys().collect::<Vec<_>>(), english.keys().collect::<Vec<_>>());
            for (key, value) in &catalog {
                assert_eq!(placeholders(value), placeholders(&english[key]), "{language:?}: {key}");
            }
        }
    }

    /// Catalogue parsed so that a repeated key is an error instead of a silent overwrite.
    struct Unique(BTreeMap<String, String>);

    impl<'de> serde::Deserialize<'de> for Unique {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct Visitor;
            impl<'de> serde::de::Visitor<'de> for Visitor {
                type Value = Unique;
                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a map of strings")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
                    let mut out = BTreeMap::new();
                    while let Some((key, value)) = map.next_entry::<String, String>()? {
                        if out.insert(key.clone(), value).is_some() {
                            return Err(serde::de::Error::custom(format!("duplicate key {key:?}")));
                        }
                    }
                    Ok(Unique(out))
                }
            }
            deserializer.deserialize_map(Visitor)
        }
    }

    #[test]
    fn catalogs_have_no_duplicate_keys() {
        for language in Language::ALL {
            match serde_json::from_str::<Unique>(language.source()) {
                Ok(Unique(catalog)) => assert!(!catalog.is_empty(), "{language:?}: empty catalogue"),
                Err(error) => panic!("{language:?}: {error}"),
            }
        }
    }

    fn placeholders(template: &str) -> BTreeSet<&str> {
        template.split('{').skip(1).filter_map(|s| s.split_once('}').map(|(name, _)| name)).collect()
    }

    #[test]
    fn counts_pick_the_singular_or_plural_key() {
        let (one, many) = ("{n} page", "{n} pages");
        assert_eq!(Language::English.count(1, one, many), "1 page");
        assert_eq!(Language::English.count(0, one, many), "0 pages");
        assert_eq!(Language::French.count(1, one, many), "1 page");
        assert_eq!(Language::French.count(0, one, many), "0 page");
        assert_eq!(Language::French.count(2, one, many), "2 pages");
    }

    #[test]
    fn formatting_is_named_and_values_are_never_reinterpreted() {
        let catalog = BTreeMap::from([("test".into(), "{second} then {first}: {second}".into())]);
        assert_eq!(render(&catalog, "test", &[("first", "{second}".into()), ("second", "Ёжик".into())]), "Ёжик then {second}: Ёжик");
        assert_eq!(render(&BTreeMap::new(), "Missing {name}", &[("name", "Алёна".into())]), "Missing Алёна");
        assert_eq!(Language::Russian.format("Page {page} of {total}", &[("page", "2".into()), ("total", "5".into())]), "Страница 2 из 5");
    }

    #[test]
    fn french_uses_screenwriting_terms_and_french_typography() {
        let fr = Language::French;
        assert_eq!(fr.text("Scene Heading"), "En-tête de scène");
        assert_eq!(fr.text("Dialogue"), "Réplique");
        assert_eq!(fr.text("Parenthetical"), "Indication de jeu");
        assert_eq!(fr.category("Cast"), "Distribution");
        assert_eq!(fr.category("My own tag"), "My own tag");
        assert_eq!(fr.status("Saved scène.fdx"), "scène.fdx enregistré");
        let refusal = "10000 project changes are waiting to be saved, which is the most one save takes: save the project first";
        let said = "10000 changements du projet attendent d’être enregistrés, ce qui est le maximum pour un enregistrement\u{202f}: enregistrez d’abord le projet";
        assert_eq!(fr.status(refusal), said);
        assert_eq!(Language::English.status(refusal), refusal);
        assert_eq!(fr.status("12 project changes are waiting"), "12 project changes are waiting", "another message is left alone");
        assert_eq!(fr.format("Settings: {settings}", &[("settings", "x".into())]), "Paramètres\u{202f}: x");
        let catalog: BTreeMap<String, String> = serde_json::from_str(fr.source()).unwrap();
        for (key, value) in &catalog {
            let chars: Vec<char> = value.chars().collect();
            for (i, c) in chars.iter().enumerate() {
                if matches!(c, ':' | ';' | '!' | '?') && i > 0 {
                    assert!(matches!(chars[i - 1], '\u{202f}' | '\u{a0}'), "{key}: {value}");
                }
            }
        }
    }

    #[test]
    fn english_default_unknown_labels_and_file_names_are_preserved() {
        assert_eq!(Language::default().text("Save"), "Save");
        assert_eq!(Language::UI_DEFAULT, Language::French);
        assert_eq!(Language::Russian.text("Save"), "Сохранить");
        assert_eq!(Language::Russian.text("User script"), "User script");
        assert_eq!(Language::Russian.status("Opened Save Ёжик.fountain"), "Открыт Save Ёжик.fountain");
        assert_eq!(Language::English.status("Saved сценарий.fdx"), "Saved сценарий.fdx");
        assert_eq!(Language::Russian.status("bad parameters: path"), "bad parameters: path");
        assert_eq!(serde_json::to_value(Language::Russian).unwrap(), "ru");
        assert!(serde_json::from_str::<Language>("\"unknown\"").is_err());
    }
}
