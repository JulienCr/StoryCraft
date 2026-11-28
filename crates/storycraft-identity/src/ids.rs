//! Identifier types: scene ids, fingerprints, and the generators that mint block ids.

use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};

use scriptcraft_doc::BlockId;
use serde::{Serialize, Serializer};
use sha2::{Digest, Sha256};

/// A scene is the heading block that opens it: its id is that block's id. A scene exists as
/// long as that block is a scene heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SceneId(pub BlockId);

impl fmt::Display for SceneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Serialize for SceneId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

/// Content fingerprint of a block's text: `v1:` and the lowercase hex SHA-256 of its UTF-8
/// bytes. The prefix names the algorithm so it can change without rewriting stored rows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Fingerprint(String);

impl Fingerprint {
    /// A hard line break hashes as the space it replaced, so a block stored before verse existed still matches.
    pub fn of(text: &str) -> Self {
        let d = if text.contains('\n') { Sha256::digest(text.replace('\n', " ").as_bytes()) } else { Sha256::digest(text.as_bytes()) };
        let mut s = String::with_capacity(3 + 64);
        s.push_str("v1:");
        for b in d {
            s.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
            s.push(char::from_digit(u32::from(b & 15), 16).unwrap_or('0'));
        }
        Fingerprint(s)
    }
    /// The fingerprint of a block whose text the registry never saw: no paragraph text hashes to it.
    pub(crate) fn unknown() -> Self {
        Fingerprint(format!("v1:{}", "0".repeat(64)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A fingerprint read back from a store: `None` unless it is `v1:` and 64 lowercase hex digits.
    pub fn parse(s: &str) -> Option<Self> {
        let hex = s.strip_prefix("v1:")?;
        (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then(|| Fingerprint(s.to_string()))
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where fresh block ids come from. Inject one to make a session deterministic.
pub trait IdGen: Send {
    fn next_id(&mut self) -> BlockId;
}

/// UUIDv7 (RFC 9562): the clock in milliseconds and random bits from the operating system.
/// On wasm32 there is no clock or entropy source here: it degrades to [`CounterGen`], so a
/// web session has no persistent identity unless the page injects its own generator.
#[derive(Default)]
pub struct Uuid7Gen {
    fallback: CounterGen,
}

impl IdGen for Uuid7Gen {
    fn next_id(&mut self) -> BlockId {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut r = [0u8; 10];
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            if getrandom::fill(&mut r).is_ok() {
                let x = r.iter().fold(0u128, |a, b| (a << 8) | u128::from(*b));
                let (rand_a, rand_b) = ((x >> 62) & 0xfff, x & ((1 << 62) - 1));
                return BlockId((u128::from(ms & 0xffff_ffff_ffff) << 80) | (0x7 << 76) | (rand_a << 64) | (0b10 << 62) | rand_b);
            }
        }
        self.fallback.next_id()
    }
}

/// A SplitMix64 stream seeded from a process-wide counter: unique within the process, with no
/// entropy. The UUIDv7 version and variant bits are set so the ids keep the canonical shape.
pub struct CounterGen {
    state: u64,
}

impl Default for CounterGen {
    fn default() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEEDS: AtomicU64 = AtomicU64::new(1);
        // The stream advances by an odd constant: seeds 2^32 apart cannot meet before 2^32 steps.
        CounterGen { state: SEEDS.fetch_add(1, Ordering::Relaxed) << 32 }
    }
}

impl CounterGen {
    fn word(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

impl IdGen for CounterGen {
    fn next_id(&mut self) -> BlockId {
        let (hi, lo) = (u128::from(self.word()), u128::from(self.word()));
        BlockId((hi << 64 | lo) & !(0xf << 76) & !(0b11 << 62) | (0x7 << 76) | (0b10 << 62))
    }
}

/// Sequential ids `start`, `start + 1`, ...: for tests that want readable ids.
pub struct SeqGen(pub u128);

impl IdGen for SeqGen {
    fn next_id(&mut self) -> BlockId {
        self.0 += 1;
        BlockId(self.0)
    }
}

/// A fast hasher for ids (random or sequential `u128`s), not for untrusted keys.
#[derive(Default)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(*b)).wrapping_mul(0x517C_C1B7_2722_0A95);
        }
    }
    fn write_u128(&mut self, v: u128) {
        let x = (v as u64) ^ ((v >> 64) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
}

pub(crate) type IdMap<V> = std::collections::HashMap<BlockId, V, BuildHasherDefault<IdHasher>>;
pub(crate) type IdSet = std::collections::HashSet<BlockId, BuildHasherDefault<IdHasher>>;

/// The ids of the script as of the last observation, with an order-independent digest of them.
/// The digest is how a script edited behind the registry's back is noticed in one cheap pass.
#[derive(Default)]
pub(crate) struct LiveIds {
    set: IdSet,
    sum: (u64, u64),
}

fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn digest_of(id: BlockId) -> (u64, u64) {
    let (lo, hi) = (id.0 as u64, (id.0 >> 64) as u64);
    let a = mix64(lo.wrapping_add(hi.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
    (a, mix64(a ^ hi))
}

fn add(a: (u64, u64), b: (u64, u64)) -> (u64, u64) {
    (a.0.wrapping_add(b.0), a.1.wrapping_add(b.1))
}

impl LiveIds {
    pub fn contains(&self, id: &BlockId) -> bool {
        self.set.contains(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlockId> {
        self.set.iter()
    }

    pub fn clear(&mut self) {
        self.set.clear();
        self.sum = (0, 0);
    }

    pub fn insert(&mut self, id: BlockId) -> bool {
        let added = self.set.insert(id);
        if added {
            self.sum = add(self.sum, digest_of(id));
        }
        added
    }

    pub fn remove(&mut self, id: &BlockId) -> bool {
        let removed = self.set.remove(id);
        if removed {
            let d = digest_of(*id);
            self.sum = (self.sum.0.wrapping_sub(d.0), self.sum.1.wrapping_sub(d.1));
        }
        removed
    }

    pub fn extend(&mut self, ids: impl IntoIterator<Item = BlockId>) {
        for id in ids {
            self.insert(id);
        }
    }

    /// Whether `ids` are, as a multiset, exactly the ids held: same count, same digest. A missing
    /// id (`None`), a repeated id or an id swapped for another all make it false.
    pub fn matches(&self, ids: impl Iterator<Item = Option<BlockId>>) -> bool {
        let (mut n, mut sum) = (0usize, (0u64, 0u64));
        for id in ids {
            let Some(id) = id else { return false };
            n += 1;
            sum = add(sum, digest_of(id));
        }
        n == self.set.len() && sum == self.sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[u128]) -> Vec<Option<BlockId>> {
        v.iter().map(|&n| Some(BlockId(n))).collect()
    }

    #[test]
    fn the_digest_follows_every_mutation() {
        let mut live = LiveIds::default();
        assert!(live.matches(ids(&[]).into_iter()));
        assert!(live.insert(BlockId(1)));
        assert!(!live.insert(BlockId(1)), "a second insert changes nothing");
        assert!(live.matches(ids(&[1]).into_iter()));
        live.extend([BlockId(2), BlockId(3), BlockId(2)]);
        assert!(live.matches(ids(&[3, 1, 2]).into_iter()), "order does not matter");
        assert!(live.remove(&BlockId(2)));
        assert!(!live.remove(&BlockId(2)), "a second remove changes nothing");
        assert!(live.matches(ids(&[1, 3]).into_iter()));
        assert!(!live.matches(ids(&[1, 1]).into_iter()) && !live.matches(ids(&[1, 2]).into_iter()));
        assert!(!live.matches([Some(BlockId(1)), None].into_iter()));
        live.clear();
        assert!(live.matches(ids(&[]).into_iter()));
        live.insert(BlockId(9));
        assert!(live.matches(ids(&[9]).into_iter()));
    }

    #[test]
    fn a_hard_line_break_fingerprints_as_the_space_it_replaced() {
        let old = Fingerprint::of("Premier vers, second vers.");
        assert_eq!(Fingerprint::of("Premier vers,\nsecond vers."), old);
        assert_ne!(Fingerprint::of("Premier vers,second vers."), old);
        assert_eq!(Fingerprint::of("abc").as_str(), "v1:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
