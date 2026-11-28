//! What reconciliation remembers of a block's text, since a store keeps a hash and not the text.
//!
//! A [`Signature`] is computed from the *normalized* text (see [`normalize`]) and holds an exact
//! key, the length, hashes of both ends and a bottom-k sketch of the character bigrams. The
//! sketch estimates a Dice similarity without the old text.

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// Bigram hashes kept per block. Texts with at most this many distinct bigrams are compared
/// exactly; longer ones through the bottom-k Jaccard estimate (standard error about 0.06).
pub const SKETCH_SIZE: usize = 64;
/// Characters hashed at each end of a text, for split and merge detection.
pub const AFFIX_CHARS: usize = 16;
/// Below this many characters a text is compared for equality only: its bigrams say nothing.
pub const MIN_SIMILAR_CHARS: u32 = 4;

/// The text as reconciliation compares it: NFC, trailing whitespace dropped from every line and
/// the lines joined by one space (a hard line break is the space it replaced: signatures stored
/// before verse existed still match), leading and trailing blank space dropped. Case, inner
/// spaces and punctuation are kept: they are edits.
pub fn normalize(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    let unix = nfc.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = unix.split('\n').map(str::trim_end).collect();
    lines.join(" ").trim().to_string()
}

fn fmix(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

fn gram(a: char, b: char) -> u32 {
    fmix(fmix(a as u32).wrapping_add((b as u32).wrapping_mul(0x9E37_79B1)))
}

fn affix_hash(chars: &[char]) -> u32 {
    chars.iter().fold(0x811C_9DC5_u32, |h, c| fmix(h ^ (*c as u32)).wrapping_add(0x9E37_79B9))
}

/// See the module documentation. Persist it with [`Signature::encode`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    key: u64,
    chars: u32,
    prefix: u32,
    suffix: u32,
    grams: Vec<u32>,
}

impl Signature {
    /// The signature of `text`, normalized first.
    pub fn of(text: &str) -> Self {
        Self::of_normalized(&normalize(text))
    }

    fn of_normalized(norm: &str) -> Self {
        let d = Sha256::digest(norm.as_bytes());
        let key = u64::from_be_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]);
        let chars: Vec<char> = norm.chars().collect();
        let n = chars.len();
        let prefix = affix_hash(&chars[..n.min(AFFIX_CHARS)]);
        let suffix = affix_hash(&chars[n.saturating_sub(AFFIX_CHARS)..]);
        // Similarity ignores case and the width of runs of blank space.
        let mut sim: Vec<char> = Vec::with_capacity(n);
        for c in norm.chars().flat_map(char::to_lowercase) {
            if c.is_whitespace() && sim.last().is_some_and(|p| p.is_whitespace()) {
                continue;
            }
            sim.push(if c.is_whitespace() { ' ' } else { c });
        }
        let mut grams: Vec<u32> = match sim.len() {
            0 => Vec::new(),
            1 => vec![gram(sim[0], '\0')],
            _ => sim.windows(2).map(|w| gram(w[0], w[1])).collect(),
        };
        grams.sort_unstable();
        grams.dedup();
        grams.truncate(SKETCH_SIZE);
        Signature { key, chars: n as u32, prefix, suffix, grams }
    }

    /// Hash of the normalized text: equal keys mean equal normalized text.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Length of the normalized text in characters.
    pub fn chars(&self) -> u32 {
        self.chars
    }

    pub fn is_empty(&self) -> bool {
        self.chars == 0
    }

    pub(crate) fn prefix(&self) -> u32 {
        self.prefix
    }

    pub(crate) fn suffix(&self) -> u32 {
        self.suffix
    }

    /// Estimated Dice similarity of the character bigrams, in `[0, 1]`. Texts shorter than
    /// [`MIN_SIMILAR_CHARS`] are 1 when equal and 0 otherwise.
    pub fn similarity(&self, other: &Signature) -> f32 {
        if self.key == other.key {
            return 1.0;
        }
        if self.chars < MIN_SIMILAR_CHARS || other.chars < MIN_SIMILAR_CHARS {
            return 0.0;
        }
        dice_of(&self.grams, &other.grams)
    }

    /// Similarity of this signature to the union of `parts`: how much of a text the parts
    /// rebuild. Used to confirm a split or a merge.
    pub(crate) fn similarity_to_union(&self, parts: &[&Signature]) -> f32 {
        let mut union: Vec<u32> = parts.iter().flat_map(|p| p.grams.iter().copied()).collect();
        union.sort_unstable();
        union.dedup();
        union.truncate(SKETCH_SIZE);
        dice_of(&self.grams, &union)
    }

    /// One text line `s1:key:chars:prefix:suffix:grams`, lowercase hexadecimal, for a store.
    pub fn encode(&self) -> String {
        let grams: Vec<String> = self.grams.iter().map(|g| format!("{g:x}")).collect();
        format!("s1:{:x}:{:x}:{:x}:{:x}:{}", self.key, self.chars, self.prefix, self.suffix, grams.join(","))
    }

    /// The inverse of [`Signature::encode`]; `None` for anything else.
    pub fn decode(s: &str) -> Option<Signature> {
        let mut it = s.splitn(6, ':');
        if it.next()? != "s1" {
            return None;
        }
        let key = u64::from_str_radix(it.next()?, 16).ok()?;
        let chars = u32::from_str_radix(it.next()?, 16).ok()?;
        let prefix = u32::from_str_radix(it.next()?, 16).ok()?;
        let suffix = u32::from_str_radix(it.next()?, 16).ok()?;
        let list = it.next()?;
        let grams: Vec<u32> =
            if list.is_empty() { Vec::new() } else { list.split(',').map(|g| u32::from_str_radix(g, 16).ok()).collect::<Option<_>>()? };
        if grams.len() > SKETCH_SIZE || grams.windows(2).any(|w| w[0] >= w[1]) {
            return None;
        }
        Some(Signature { key, chars, prefix, suffix, grams })
    }
}

/// Dice of two sorted, deduplicated bottom-k sketches: exact when their union fits in the
/// sketch, else the bottom-k Jaccard estimate converted with `2J / (1 + J)`.
fn dice_of(a: &[u32], b: &[u32]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (mut i, mut j, mut seen, mut both) = (0, 0, 0usize, 0usize);
    while seen < SKETCH_SIZE && (i < a.len() || j < b.len()) {
        match (a.get(i), b.get(j)) {
            (None, None) => break,
            (Some(x), Some(y)) if x == y => {
                both += 1;
                i += 1;
                j += 1;
            }
            (Some(x), Some(y)) if x < y => i += 1,
            (Some(_), Some(_)) | (None, Some(_)) => j += 1,
            (Some(_), None) => i += 1,
        }
        seen += 1;
    }
    let jaccard = both as f32 / seen as f32;
    2.0 * jaccard / (1.0 + jaccard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfd_and_nfc_are_the_same_text() {
        let nfc = "Réplique à l'œuvre";
        let nfd: String = nfc.nfd().collect();
        assert_ne!(nfc, nfd);
        assert_eq!(Signature::of(nfc).key(), Signature::of(&nfd).key());
    }

    #[test]
    fn line_endings_and_trailing_blanks_are_not_edits() {
        assert_eq!(Signature::of("Un\r\ndeux  \r\n").key(), Signature::of("Un\ndeux").key());
        assert_ne!(Signature::of("Un deux").key(), Signature::of("Un  deux").key());
        assert_ne!(Signature::of("Un").key(), Signature::of("UN").key());
    }

    #[test]
    fn a_hard_line_break_reads_as_the_space_it_replaced() {
        let joined = "Premier vers, second vers.";
        assert_eq!(Signature::of("Premier vers,\nsecond vers.").encode(), Signature::of(joined).encode());
        assert_eq!(Signature::of("Premier vers,  \r\nsecond vers.\n").encode(), Signature::of(joined).encode());
        assert_ne!(Signature::of("Premier vers,second vers.").key(), Signature::of(joined).key());
    }

    #[test]
    fn similarity_ranks_small_edits_above_rewrites() {
        let base = "Tu viens ? On t'attend depuis une heure dans la cuisine, et le café refroidit.";
        let small = Signature::of("Tu viens ? On t'attend depuis une heure dans le salon, et le café refroidit.");
        let rewrite = Signature::of("Je ne sais pas encore quoi répondre à cette question stupide.");
        let b = Signature::of(base);
        assert!(b.similarity(&small) > 0.7, "{}", b.similarity(&small));
        assert!(b.similarity(&rewrite) < 0.45, "{}", b.similarity(&rewrite));
        assert!((b.similarity(&b) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn short_texts_compare_by_equality_only() {
        assert_eq!(Signature::of("Oui").similarity(&Signature::of("Oui.")), 0.0);
        assert_eq!(Signature::of("Oui").similarity(&Signature::of("Oui")), 1.0);
        assert!(Signature::of("").is_empty());
    }

    #[test]
    fn encoding_round_trips_and_refuses_garbage() {
        for t in ["", "A", "Un texte assez long pour que le croquis soit plein, avec des accents é è à et un emoji 🎬, répété. ".repeat(4).as_str()]
        {
            let s = Signature::of(t);
            assert_eq!(Signature::decode(&s.encode()), Some(s));
        }
        assert_eq!(Signature::decode("s2:0:0:0:0:"), None);
        assert_eq!(Signature::decode("s1:zz:0:0:0:"), None);
        assert_eq!(Signature::decode("s1:0:0:0:0:2,1"), None);
    }
}
