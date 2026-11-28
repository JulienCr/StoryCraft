//! Case- and accent-insensitive fuzzy matching for the command palette.
//!
//! Ranking: a prefix of the label beats word-start matches, which beat a plain subsequence. The
//! menu path matches too, one step below the label.

const PREFIX: i32 = 3000;
const WORD_START: i32 = 2000;
const SUBSEQUENCE: i32 = 1000;
/// What a match on the menu path loses against the same kind of match on the label.
const PATH_PENALTY: i32 = 400;

/// Lower-case `s` and strip accents (`Réplique` → `replique`, `ё` → `е`); `ß`, `œ` and `æ` expand.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            'ß' => out.push_str("ss"),
            'ё' => out.push('е'),
            '\u{202f}' | '\u{a0}' => out.push(' '),
            // Combining marks left over from a decomposed accent.
            '\u{300}'..='\u{36f}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Score `query` against one folded field: higher is better, `None` is no match.
fn field_score(query: &str, field: &str) -> Option<i32> {
    // Longer fields rank lower inside a tier, so "Save" comes before "Save As…".
    let len = i32::try_from(field.chars().count()).unwrap_or(i32::MAX).min(900);
    if field.starts_with(query) {
        return Some(PREFIX - len);
    }
    if words_start_match(query, field) {
        return Some(WORD_START - len);
    }
    subsequence_gap(query, field).map(|gap| SUBSEQUENCE - len - gap.min(90))
}

/// Every query word is the start of a field word, in order.
fn words_start_match(query: &str, field: &str) -> bool {
    let mut words = field.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    query.split_whitespace().all(|q| words.any(|w| w.starts_with(q)))
}

/// The query's characters (spaces ignored) appear in order in the field; returns the span they
/// cover beyond their own length, so a tighter match scores higher.
fn subsequence_gap(query: &str, field: &str) -> Option<i32> {
    let mut chars = field.char_indices();
    let (mut first, mut last, mut n) = (None, 0, 0);
    for q in query.chars().filter(|c| !c.is_whitespace()) {
        let (i, _) = chars.find(|(_, c)| *c == q)?;
        first.get_or_insert(i);
        last = i;
        n += 1;
    }
    let span = i32::try_from(last - first.unwrap_or(0) + 1).unwrap_or(i32::MAX);
    Some(span - n)
}

/// Match `query` against a command's `label` and its menu `path`. `None` means no match; an empty
/// query matches everything with score 0.
pub fn score(query: &str, label: &str, path: &str) -> Option<i32> {
    let q = fold(query);
    let q = q.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() {
        return Some(0);
    }
    let on_label = field_score(&q, &fold(label));
    let on_path = field_score(&q, &fold(path)).map(|s| s - PATH_PENALTY);
    on_label.into_iter().chain(on_path).max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(query: &str, labels: &[&str]) -> Vec<String> {
        let mut hits: Vec<(i32, &str)> = labels.iter().filter_map(|l| score(query, l, "").map(|s| (s, *l))).collect();
        hits.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        hits.into_iter().map(|(_, l)| l.to_string()).collect()
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        assert!(score("enreg", "Enregistrer", "Fichier").is_some());
        assert!(score("ENREG", "enregistrer", "").is_some());
        assert!(score("replique", "Réplique", "Format").is_some());
        assert!(score("réplique", "Replique", "Format").is_some());
        assert!(score("ecran", "Écran partagé", "").is_some());
        assert!(score("tres", "Très", "").is_some());
        assert!(score("coeur", "Cœur", "").is_some());
        assert!(score("ежик", "Ёжик", "").is_some());
        // A decomposed accent (e + U+0301) matches like the precomposed one.
        assert!(score("replique", "Re\u{301}plique", "").is_some());
    }

    #[test]
    fn a_decomposed_query_matches_a_plain_label() {
        // Fails when combining marks are not stripped: "e\u{301}" would be two characters.
        assert!(score("re\u{301}plique", "Replique", "").is_some());
        assert_eq!(best("ecran", &["E\u{301}cran", "Ecran"]).len(), 2);
    }

    #[test]
    fn a_path_match_ranks_below_the_same_match_on_the_label() {
        let on_label = score("file", "File", "").unwrap();
        let on_path = score("file", "Open", "File").unwrap();
        assert!(on_label > on_path + 100, "{on_label} vs {on_path}");
    }

    #[test]
    fn a_narrow_no_break_space_is_a_space() {
        assert!(score("a propos", "À\u{202f}propos", "").is_some());
    }

    #[test]
    fn empty_and_blank_queries_match_everything_equally() {
        assert_eq!(score("", "Save", "File"), Some(0));
        assert_eq!(score("   ", "Anything", ""), Some(0));
    }

    #[test]
    fn a_letter_missing_from_the_label_does_not_match() {
        assert_eq!(score("xyz", "Save", "File"), None);
        assert_eq!(score("svx", "Save", "File"), None);
        assert_eq!(score("saves", "Save", ""), None);
    }

    #[test]
    fn prefix_beats_word_start_beats_subsequence() {
        let ranked = best("sa", &["Page Setup Save", "Unsafe", "Save As"]);
        assert_eq!(ranked, ["Save As", "Page Setup Save", "Unsafe"]);
    }

    #[test]
    fn a_shorter_label_wins_inside_a_tier() {
        assert_eq!(best("save", &["Save As…", "Save"]), ["Save", "Save As…"]);
    }

    #[test]
    fn words_may_be_abbreviated_in_order() {
        assert!(score("exp pdf", "Export PDF…", "").is_some());
        assert!(score("pdf exp", "Export PDF…", "").is_none_or(|s| s < WORD_START - 100));
    }

    #[test]
    fn a_tighter_subsequence_wins() {
        assert_eq!(best("ssn", &["Scene Numbers", "Suspense"]).first().map(String::as_str), Some("Suspense"));
    }

    #[test]
    fn the_menu_path_matches_one_step_below_the_label() {
        let on_path = score("fichier", "Enregistrer", "Fichier › Enregistrer").unwrap();
        assert!(on_path > 0);
        let on_label = score("fichier", "Fichier", "").unwrap();
        assert!(on_label > on_path);
        assert!(score("fichier enreg", "Enregistrer", "Fichier › Enregistrer").is_some());
    }
}
