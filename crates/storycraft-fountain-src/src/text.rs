//! Byte-level concerns: character encoding, byte order mark and line terminators.

use std::fmt;
use std::ops::Range;

/// The UTF-8 byte order mark.
pub(crate) const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Character encoding of a source file.
///
/// Only UTF-8 is ever assumed. A file that is not valid UTF-8 is refused until the caller picks
/// one of the legacy encodings explicitly (ADR-002 section 7.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// ISO 8859-1: every byte is the code point of the same value.
    Latin1,
    /// Windows-1252, with the five undefined bytes mapped to the C1 controls (WHATWG).
    Windows1252,
}

/// Why a file could not be opened without an explicit encoding choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The bytes are not valid UTF-8. Nothing was reinterpreted.
    InvalidUtf8 {
        /// Offset of the first invalid byte in the original bytes.
        valid_up_to: usize,
        /// 1-based line of that byte.
        line: usize,
        /// The offending byte.
        byte: u8,
        /// The file starts with a UTF-16 byte order mark: it is probably UTF-16, not Latin-1.
        utf16_bom: bool,
    },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::InvalidUtf8 { valid_up_to, line, byte, .. } => {
                write!(f, "not valid UTF-8: byte 0x{byte:02X} at offset {valid_up_to} (line {line}); choose an encoding explicitly")
            }
        }
    }
}

impl std::error::Error for OpenError {}

/// The 0x80..=0x9F block of Windows-1252.
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}',
    '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// Decode `bytes`; returns the text (without any BOM) and whether a UTF-8 BOM was present.
pub(crate) fn decode(bytes: &[u8], encoding: Encoding) -> Result<(String, bool), OpenError> {
    match encoding {
        Encoding::Utf8 => {
            let bom = bytes.starts_with(&BOM);
            let skip = if bom { BOM.len() } else { 0 };
            match std::str::from_utf8(&bytes[skip..]) {
                Ok(s) => Ok((s.to_string(), bom)),
                Err(e) => {
                    let at = skip + e.valid_up_to();
                    Err(OpenError::InvalidUtf8 {
                        valid_up_to: at,
                        line: 1 + count_breaks(&bytes[..at]),
                        byte: bytes[at],
                        utf16_bom: bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]),
                    })
                }
            }
        }
        Encoding::Latin1 => Ok((bytes.iter().map(|&b| char::from(b)).collect(), false)),
        Encoding::Windows1252 => Ok((
            bytes
                .iter()
                .map(|&b| match b {
                    0x80..=0x9F => CP1252_HIGH[usize::from(b - 0x80)],
                    _ => char::from(b),
                })
                .collect(),
            false,
        )),
    }
}

/// Encode `text` (and a BOM when `bom` and the encoding is UTF-8). `Err` lists the characters the
/// encoding cannot represent.
pub(crate) fn encode(text: &str, encoding: Encoding, bom: bool) -> Result<Vec<u8>, Vec<char>> {
    match encoding {
        Encoding::Utf8 => {
            let mut out = Vec::with_capacity(text.len() + BOM.len());
            if bom {
                out.extend_from_slice(&BOM);
            }
            out.extend_from_slice(text.as_bytes());
            Ok(out)
        }
        Encoding::Latin1 | Encoding::Windows1252 => {
            let mut out = Vec::with_capacity(text.len());
            let mut bad: Vec<char> = Vec::new();
            for c in text.chars() {
                match legacy_byte(c, encoding) {
                    Some(b) => out.push(b),
                    None if !bad.contains(&c) => bad.push(c),
                    None => {}
                }
            }
            if bad.is_empty() { Ok(out) } else { Err(bad) }
        }
    }
}

fn legacy_byte(c: char, encoding: Encoding) -> Option<u8> {
    let cp = u32::from(c);
    match encoding {
        Encoding::Latin1 => u8::try_from(cp).ok(),
        _ if cp < 0x80 || (0xA0..=0xFF).contains(&cp) => u8::try_from(cp).ok(),
        _ => CP1252_HIGH.iter().position(|&h| h == c).and_then(|i| u8::try_from(0x80 + i).ok()),
    }
}

/// Line terminators found in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EolStyle {
    /// No line terminator at all.
    None,
    Lf,
    CrLf,
    /// Lone carriage returns (classic Mac OS).
    Cr,
    /// Several styles in one file.
    Mixed,
}

/// The dominant line terminator and the overall style.
pub(crate) fn detect_eol(s: &str) -> (EolStyle, &'static str) {
    let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
    for l in lines(s) {
        match terminator(&s[l]) {
            "\r\n" => crlf += 1,
            "\n" => lf += 1,
            "\r" => cr += 1,
            _ => {}
        }
    }
    let kinds = usize::from(crlf > 0) + usize::from(lf > 0) + usize::from(cr > 0);
    let dominant = if crlf >= lf && crlf >= cr && crlf > 0 {
        "\r\n"
    } else if cr > lf {
        "\r"
    } else {
        "\n"
    };
    let style = match kinds {
        0 => EolStyle::None,
        1 if crlf > 0 => EolStyle::CrLf,
        1 if cr > 0 => EolStyle::Cr,
        1 => EolStyle::Lf,
        _ => EolStyle::Mixed,
    };
    (style, dominant)
}

/// Line ranges of `s`, each including its terminator (`\n`, `\r\n` or a lone `\r`).
pub(crate) fn lines(s: &str) -> Vec<Range<usize>> {
    let b = s.as_bytes();
    let (mut v, mut start, mut i) = (Vec::new(), 0, 0);
    while i < b.len() {
        match b[i] {
            b'\n' => {
                v.push(start..i + 1);
                start = i + 1;
                i += 1;
            }
            b'\r' => {
                let e = if b.get(i + 1) == Some(&b'\n') { i + 2 } else { i + 1 };
                v.push(start..e);
                start = e;
                i = e;
            }
            _ => i += 1,
        }
    }
    if start < b.len() {
        v.push(start..b.len());
    }
    v
}

/// The terminator at the end of `line` (empty when it has none).
pub(crate) fn terminator(line: &str) -> &str {
    &line[line.trim_end_matches(['\r', '\n']).len()..]
}

fn count_breaks(b: &[u8]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\n' => n += 1,
            b'\r' => {
                n += 1;
                if b.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    n
}

/// 1-based line number of byte `offset` of `s`.
pub(crate) fn line_of(s: &str, offset: usize) -> usize {
    1 + count_breaks(&s.as_bytes()[..offset.min(s.len())])
}

/// `s` with every line terminator turned into `\n`.
pub(crate) fn to_lf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}
