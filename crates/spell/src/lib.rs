//! Offline spelling with Damerau edit-distance suggestions, in English (Kevin Atkinson's
//! ESDB/SCOWL, size 60; licence in `words/LICENSE-SCOWL.txt`) and French (the Grammalecte
//! inflected-forms lexicon, MPL-2.0 data in `words/fr.txt`, see `words/README-fr.md`).
//!
//! Words are letters with inner apostrophes (`don't`, `l'école`); tokens with digits are skipped.
//! Cyrillic words are skipped: these are not Russian spell checkers.
//! Matching ignores case, so all-caps screenplay text (`INT.`, character cues) is checked too.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashSet;
use std::sync::OnceLock;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const WORDS: &str = include_str!("../words/en.txt");
/// The more common words (ESDB size 35), preferred among equally close suggestions.
const COMMON: &str = include_str!("../words/common.txt");
const WORDS_FR: &str = include_str!("../words/fr.txt");
/// The most frequent French forms, preferred among equally close suggestions.
const COMMON_FR: &str = include_str!("../words/fr-common.txt");

/// Prefixes that elide before a vowel (`l'homme`, `qu'il`, `jusqu'à`): the rest is checked alone.
const ELISIONS: &[&str] = &["l", "d", "j", "m", "n", "s", "t", "c", "qu", "jusqu", "lorsqu", "puisqu", "quoiqu", "presqu", "quelqu"];
const ALPHA_EN: &str = "abcdefghijklmnopqrstuvwxyz'";
const ALPHA_FR: &str = "abcdefghijklmnopqrstuvwxyz'àâäçéèêëîïôöùûüÿœæ";

/// Longest word we check or suggest for (longer tokens are skipped).
const MAX_WORD: usize = 40;

/// The word list.
pub struct Speller {
    words: HashSet<String>,
    common: HashSet<String>,
    french: bool,
}

fn load(words: &str, common: &str, french: bool) -> Speller {
    let set = |s: &str| s.lines().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
    Speller { words: set(words), common: set(common), french }
}

/// The built-in English speller (loaded once).
pub fn english() -> &'static Speller {
    static S: OnceLock<Speller> = OnceLock::new();
    S.get_or_init(|| load(WORDS, COMMON, false))
}

/// The built-in French speller (loaded on first use).
pub fn french() -> &'static Speller {
    static S: OnceLock<Speller> = OnceLock::new();
    S.get_or_init(|| load(WORDS_FR, COMMON_FR, true))
}

/// The speller for a language code (`"fr"`, `"fr-FR"`, `"fr_CA"` give French; anything else English).
pub fn for_language(code: &str) -> &'static Speller {
    match code.trim().split(['-', '_']).next() {
        Some(l) if l.eq_ignore_ascii_case("fr") => french(),
        _ => english(),
    }
}

/// Normalise a word for lookup: lowercase, curly apostrophes straight, NFC.
pub fn key(word: &str) -> String {
    word.replace('’', "'").to_lowercase().nfc().collect()
}

/// Word tokens of `text` as byte ranges: letters with inner apostrophes.
pub fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut digits = false;
    let cs: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in cs.iter().enumerate() {
        let combining = start.is_some() && is_combining_mark(c);
        let inner_apostrophe = matches!(c, '\'' | '’') && start.is_some() && cs.get(k + 1).is_some_and(|(_, n)| n.is_alphabetic());
        if c.is_alphanumeric() || inner_apostrophe || combining {
            if start.is_none() {
                start = Some(i);
                digits = false;
            }
            digits |= c.is_numeric();
        } else if let Some(s) = start.take()
            && !digits
        {
            out.push((s, i));
        }
    }
    if let Some(s) = start
        && !digits
    {
        out.push((s, text.len()));
    }
    out
}

impl Speller {
    /// Lookup form of `word`: lowercase, straight apostrophe, and NFC for French (NFD input).
    fn norm(&self, word: &str) -> String {
        key(word)
    }

    /// Whether suggestion `c` for the misspelled `k` is allowed: known, and no invented elision.
    fn suggestable(&self, k: &str, c: &str) -> bool {
        self.known(c) && (!self.french || k.contains('\'') || !c.contains('\'') || c.replace('\'', "") == k)
    }

    /// Whether the normalised `k` is a valid form: listed, English `'s`, or French elision.
    fn known(&self, k: &str) -> bool {
        self.words.contains(k)
            || if self.french {
                elision_rest(k).is_some_and(|r| self.words.contains(r))
            } else {
                k.strip_suffix("'s").is_some_and(|b| self.words.contains(b))
            }
    }

    fn is_common(&self, k: &str) -> bool {
        self.common.contains(k) || (self.french && elision_rest(k).is_some_and(|r| self.common.contains(r)))
    }

    /// Whether `word` is in the list (case-insensitive; English accepts a possessive `'s`, French an elided `l'`, `qu'`).
    pub fn check(&self, word: &str) -> bool {
        let k = self.norm(word);
        if k.chars().any(|c| matches!(c, '\u{0400}'..='\u{052f}')) || k.chars().count() > MAX_WORD || k.chars().count() <= 1 {
            return true;
        }
        self.known(&k)
    }

    /// Misspelled words of `text` (byte ranges), skipping those `known` accepts.
    pub fn misspelled(&self, text: &str, known: &dyn Fn(&str) -> bool) -> Vec<(usize, usize)> {
        let toks = words(text);
        let mut ok = vec![false; toks.len()];
        for (i, &(a, _)) in toks.iter().enumerate() {
            let mut end = i;
            while end + 1 < toks.len() && text.get(toks[end].1..toks[end + 1].0) == Some("-") {
                end += 1;
            }
            // A dictionary-listed compound (`week-end`) is valid whole, even if its parts are not.
            if end > i && text.get(a..toks[end].1).is_some_and(|c| self.words.contains(&key(c))) {
                ok[i..=end].iter_mut().for_each(|o| *o = true);
            }
        }
        toks.into_iter()
            .zip(ok)
            .filter(|&((a, b), o)| !o && text.get(a..b).is_some_and(|w| !self.check(w) && !known(&key(w))))
            .map(|(t, _)| t)
            .collect()
    }

    /// Up to `n` suggestions for `word`, closest first, in the word's capitalisation.
    pub fn suggest(&self, word: &str, n: usize) -> Vec<String> {
        let k = self.norm(word);
        if k.chars().any(|c| matches!(c, '\u{0400}'..='\u{052f}')) || k.is_empty() || k.chars().count() > MAX_WORD {
            return Vec::new();
        }
        let mut found: Vec<String> = Vec::new();
        let alpha = if self.french { ALPHA_FR } else { ALPHA_EN };
        let e1 = edits1(&k, alpha);
        let mut first: Vec<(u8, &String)> = e1.iter().filter(|(_, c)| self.suggestable(&k, c)).map(|(r, c)| (*r, c)).collect();
        first.sort_by_key(|(r, c)| (!self.is_common(c), *r, c.len().abs_diff(k.len()), (*c).clone()));
        for (_, c) in first {
            if !found.contains(c) {
                found.push(c.clone());
            }
        }
        if found.len() < n {
            let mut second: Vec<String> = Vec::new();
            for (_, c) in e1.iter().take(2_000) {
                for (_, d) in edits1(c, alpha) {
                    if self.suggestable(&k, &d) && !found.contains(&d) && !second.contains(&d) && d != k {
                        second.push(d);
                    }
                }
                if second.len() > 64 {
                    break;
                }
            }
            second.sort_by_key(|w| (!self.is_common(w), w.len().abs_diff(k.len()), w.clone()));
            found.extend(second);
        }
        found.truncate(n);
        found.into_iter().map(|s| recase(word, &s)).collect()
    }
}

/// The word after an elision prefix (`l'homme` gives `homme`), if `k` starts with one.
fn elision_rest(k: &str) -> Option<&str> {
    let (head, rest) = k.split_once('\'')?;
    let vowel = |c: char| "aeiouyhàâäéèêëîïôöùûüÿœæ".contains(c);
    (ELISIONS.contains(&head) && rest.chars().next().is_some_and(vowel)).then_some(rest)
}

/// Every string one edit from `w`, ranked: transposition 0, replacement 1, deletion or
/// insertion 2 (the usual typing slips first).
fn edits1(w: &str, alpha: &str) -> Vec<(u8, String)> {
    let cs: Vec<char> = w.chars().collect();
    let mut out = Vec::new();
    let s = |v: &[char]| v.iter().collect::<String>();
    for i in 0..=cs.len() {
        let (l, r) = cs.split_at(i);
        if let Some((_, rest)) = r.split_first() {
            out.push((2, s(&[l, rest].concat())));
        }
        if r.len() > 1 {
            let mut v = cs.clone();
            v.swap(i, i + 1);
            out.push((0, s(&v)));
        }
        if alpha == ALPHA_FR {
            for (pair, lig) in [(['o', 'e'], 'œ'), (['a', 'e'], 'æ')] {
                if r.starts_with(&pair) {
                    out.push((1, s(&[l, &[lig], &r[2..]].concat())));
                }
            }
        }
        for a in alpha.chars() {
            if let Some((_, rest)) = r.split_first() {
                out.push((1, s(&[l, &[a], rest].concat())));
            }
            out.push((2, s(&[l, &[a], r].concat())));
        }
    }
    out
}

/// `s` in the capitalisation pattern of `like` (ALL CAPS, Capitalised or lowercase).
fn recase(like: &str, s: &str) -> String {
    let letters: Vec<char> = like.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        s.to_uppercase()
    } else if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_words_are_not_checked_against_english_dictionary() {
        let sp = english();
        let text = "Ёжик ждёт у окна. Helo world.";
        assert_eq!(sp.misspelled(text, &|_| false).iter().map(|&(a, b)| text.get(a..b).unwrap()).collect::<Vec<_>>(), ["Helo"]);
        assert!(sp.check("ёжик"));
        assert!(sp.suggest("ёжик", 5).is_empty());
    }

    #[test]
    fn checks_and_suggests() {
        let sp = english();
        for w in ["the", "Weather", "STATION", "don't", "Nell's", "colour", "color", "a", "I"] {
            assert!(sp.check(w), "{w}");
        }
        for w in ["teh", "recieve", "barometr"] {
            assert!(!sp.check(w), "{w}");
        }
        assert_eq!(sp.suggest("teh", 3).first().map(String::as_str), Some("the"));
        assert!(sp.suggest("recieve", 5).contains(&"receive".to_string()));
        assert!(sp.suggest("Barometr", 5).contains(&"Barometer".to_string()));
        assert!(sp.suggest("STATOIN", 5).contains(&"STATION".to_string()));
        assert!(sp.suggest("", 5).is_empty());
    }

    fn bad_words<'a>(sp: &Speller, t: &'a str) -> Vec<&'a str> {
        sp.misspelled(t, &|_| false).iter().map(|&(a, b)| &t[a..b]).collect()
    }

    #[test]
    fn french_sentence_has_no_misspellings() {
        let sp = for_language("fr");
        assert!(bad_words(sp, "L'école où j'ai appris à écrire était près de la rivière.").is_empty());
        assert!(bad_words(sp, "Qu’est-ce que c’est ? Jusqu’à lorsqu’il puisqu’elle, l’œil d'œuvre, ça et là, où?").is_empty());
        assert!(!english().check("école"));
    }

    #[test]
    fn french_flags_and_suggests_accents_and_elision() {
        let sp = french();
        assert_eq!(bad_words(sp, "Lécole et ecrire, helo"), ["Lécole", "ecrire", "helo"]);
        assert_eq!(sp.suggest("ecole", 5).first().map(String::as_str), Some("école"));
        assert_eq!(sp.suggest("ecrire", 5).first().map(String::as_str), Some("écrire"));
        assert!(sp.suggest("Lécole", 8).contains(&"L'école".to_string()));
        assert!(sp.suggest("Ecrivain", 5).contains(&"Écrivain".to_string()));
    }

    #[test]
    fn french_elision_hyphens_and_unicode_forms() {
        let sp = french();
        for w in [
            "l'homme",
            "L’HOMME",
            "d’abord",
            "aujourd'hui",
            "jusqu'à",
            "peut-être",
            "c'est-à-dire",
            "a-t-il",
            "arc-en-ciel",
            "week-end",
            "week-ends",
            "socio-économique",
        ] {
            assert!(bad_words(sp, w).is_empty(), "{w}");
        }
        assert_eq!(bad_words(sp, "l'hommme"), ["l'hommme"]);
        assert_eq!(bad_words(sp, "peut-êtrr"), ["êtrr"]);
        let nfd = "e\u{301}cole l'e\u{301}te\u{301} garc\u{327}on";
        assert!(bad_words(sp, nfd).is_empty(), "{nfd}");
        assert!(!sp.check("ECOLE") && sp.check("ÉCOLE"));
    }

    #[test]
    fn french_elision_needs_a_vowel_and_never_invents_apostrophes() {
        let sp = french();
        assert_eq!(bad_words(sp, "l'chien qu'ill"), ["l'chien", "qu'ill"]);
        assert!(bad_words(sp, "l'homme l'œuvre l'été d'y").is_empty());
        let the = sp.suggest("The", 8);
        assert!(!the.is_empty() && the.iter().all(|s| !s.contains('\'')), "{the:?}");
        assert!(sp.suggest("qu'ill", 8).iter().all(|s| !s.starts_with("qu'b")));
    }

    #[test]
    fn french_ligatures_are_one_edit() {
        let sp = french();
        assert_eq!(sp.suggest("coeur", 3).first().map(String::as_str), Some("cœur"));
        assert_eq!(sp.suggest("oeuvre", 3).first().map(String::as_str), Some("œuvre"));
        assert!(sp.suggest("Oeuvre", 3).contains(&"Œuvre".to_string()));
    }

    #[test]
    fn key_is_nfc() {
        assert_eq!(key("Zaphe\u{301}ron"), key("Zaphéron"));
    }

    #[test]
    fn language_codes() {
        assert!(std::ptr::eq(for_language("fr"), french()));
        assert!(std::ptr::eq(for_language("FR-fr"), french()));
        assert!(std::ptr::eq(for_language("en"), english()));
        assert!(std::ptr::eq(for_language("de"), english()));
        assert!(std::ptr::eq(for_language(""), english()));
        assert_eq!(bad_words(for_language("en"), "Helo the école"), ["Helo", "école"]);
    }

    #[test]
    fn tokens_and_misspellings() {
        assert_eq!(words("Don't stop—it's 9pm, Nell’s café!"), vec![(0, 5), (6, 10), (13, 17), (23, 31), (32, 37)]);
        let sp = english();
        let t = "Teh MARGUERITE's mast is gone, sez Nell.";
        let bad: Vec<&str> = sp.misspelled(t, &|w| w == "nell" || w == "marguerite").iter().map(|&(a, b)| &t[a..b]).collect();
        assert_eq!(bad, vec!["Teh", "sez"]);
        assert!(words(&"x".repeat(1000)).len() == 1);
    }
}
