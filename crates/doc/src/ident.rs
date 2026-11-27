//! Opaque, serialisable identity carried by a paragraph (see ADR-001, option A).

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// A 128-bit block identity. Opaque to this crate: it is minted elsewhere (UUIDv7 in
/// practice) and only carried, compared and serialised here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u128);

/// A string that is not a canonical hyphenated lowercase UUID.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
#[error("not a block id: {0:?}")]
pub struct ParseBlockIdError(String);

impl fmt::Display for BlockId {
    /// Canonical 8-4-4-4-12 lowercase hexadecimal form (36 characters).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            (v >> 96) as u32,
            (v >> 80) as u16,
            (v >> 64) as u16,
            (v >> 48) as u16,
            (v & 0xffff_ffff_ffff) as u64
        )
    }
}

impl FromStr for BlockId {
    type Err = ParseBlockIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || ParseBlockIdError(s.chars().take(64).collect());
        let b = s.as_bytes();
        let dash = |i: usize| matches!(i, 8 | 13 | 18 | 23);
        if b.len() != 36 || b.iter().enumerate().any(|(i, &c)| dash(i) != (c == b'-')) {
            return Err(bad());
        }
        let mut v: u128 = 0;
        for (i, &c) in b.iter().enumerate() {
            if dash(i) {
                continue;
            }
            let d = match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                _ => return Err(bad()),
            };
            v = (v << 4) | u128::from(d);
        }
        Ok(BlockId(v))
    }
}

impl Serialize for BlockId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for BlockId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(de::Error::custom)
    }
}

/// `Para.id` loader: a value that is not a block id loads as `None` instead of failing the
/// whole document; the session flags the paragraph and gives it a fresh id.
pub(crate) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Option<BlockId>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Loose {
        Id(BlockId),
        Other(de::IgnoredAny),
    }
    Ok(match Option::<Loose>::deserialize(d)? {
        Some(Loose::Id(id)) => Some(id),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_and_parse_round_trip() {
        for v in [0u128, 1, u128::MAX, 0x0190_1234_5678_7abc_8def_0123_4567_89ab] {
            let id = BlockId(v);
            let s = id.to_string();
            assert_eq!(s.len(), 36);
            assert_eq!(s.parse::<BlockId>(), Ok(id));
        }
    }

    #[test]
    fn parse_rejects_malformed_input() {
        for s in ["", "x", "0190-1234", &"g".repeat(36), "01901234-5678-7abc-8def-0123456789ab0", "0190123456787abc8def0123456789ab----"] {
            assert!(s.parse::<BlockId>().is_err(), "{s:?}");
        }
        assert!("0190ABCD-5678-7abc-8def-0123456789ab".parse::<BlockId>().is_err(), "uppercase is not canonical");
    }

    #[test]
    fn serde_is_a_string_not_a_number() {
        let id = BlockId(u128::MAX);
        let j = serde_json::to_string(&id).unwrap();
        assert_eq!(j, "\"ffffffff-ffff-ffff-ffff-ffffffffffff\"");
        assert_eq!(serde_json::from_str::<BlockId>(&j).unwrap(), id);
        assert!(serde_json::from_str::<BlockId>("12345").is_err());
    }

    #[test]
    fn a_malformed_para_id_loads_as_none() {
        for bad in ["\"nope\"", "12345", "null", "[1]", "{}"] {
            let j = format!(r#"{{"element":"action","text":"x","id":{bad}}}"#);
            let p: crate::Para = serde_json::from_str(&j).unwrap();
            assert_eq!(p.id, None, "{bad}");
            assert_eq!(p.text, "x");
        }
    }
}
