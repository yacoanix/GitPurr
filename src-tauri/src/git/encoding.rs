//! Text encoding of file contents.
//!
//! File and blob bytes are decoded to text only for display. Which encoding applies to a
//! file is decided by, in order: a view-only override picked in the diff header, the
//! `working-tree-encoding` attribute of `.gitattributes`, the per-repository setting and the
//! global setting (the last two arrive merged from the frontend as [`TextEncoding::mode`]).
//! Commit messages and file names are not affected: they keep the lossy UTF-8 decoding.

use std::borrow::Cow;
use std::path::Path;

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use git2::{AttrCheckFlags, Repository};
use serde::Deserialize;

/// Ids of the encodings the settings offer, besides `auto`.
pub const SUPPORTED: &[&str] = &[
    "utf-8",
    "windows-1252",
    "iso-8859-1",
    "iso-8859-15",
    "utf-16le",
    "utf-16be",
    "shift_jis",
    "gbk",
    "euc-kr",
    "windows-1251",
    "koi8-r",
];

/// At least this many non-ASCII bytes are needed for the detector's guess to be trusted.
const MIN_EVIDENCE: usize = 8;

/// Bytes handed to the detector.
const SAMPLE_LIMIT: usize = 256 * 1024;

/// What the frontend sends with every request that turns file bytes into text.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TextEncoding {
    /// `auto` or one of [`SUPPORTED`]: the per-repository setting, else the global one.
    #[serde(default)]
    pub mode: String,
    /// Explicit encoding used when `auto` cannot tell (the global one, if it is explicit).
    #[serde(default)]
    pub fallback: Option<String>,
    /// The user picked the encoding for this file: it beats `.gitattributes`.
    #[serde(default)]
    pub forced: bool,
}

/// Looks up one of the supported encoding ids (`auto` is not an encoding).
pub fn parse_id(id: &str) -> Option<&'static Encoding> {
    let id = id.trim().to_ascii_lowercase();
    if !SUPPORTED.contains(&id.as_str()) {
        return None;
    }
    Encoding::for_label(id.as_bytes())
}

/// True for the encodings whose text holds NUL bytes (git treats such files as binary).
pub fn is_wide(enc: &'static Encoding) -> bool {
    enc == UTF_16LE || enc == UTF_16BE
}

/// The encoding a `working-tree-encoding` attribute value names.
fn attribute_encoding(value: &str, sample: &[u8]) -> Option<&'static Encoding> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("utf-16") {
        // Plain UTF-16 relies on the byte order mark.
        return Some(sniff_bom(sample).unwrap_or(UTF_16LE));
    }
    Encoding::for_label(value.as_bytes())
}

/// `working-tree-encoding` of `path`, when `.gitattributes` sets one.
pub fn attribute_value(repo: &Repository, path: &str) -> Option<String> {
    repo.get_attr(
        Path::new(path),
        "working-tree-encoding",
        AttrCheckFlags::FILE_THEN_INDEX,
    )
    .ok()
    .flatten()
    .map(str::to_string)
}

/// Encoding named by a byte order mark at the start of `bytes`.
pub fn sniff_bom(bytes: &[u8]) -> Option<&'static Encoding> {
    match bytes {
        [0xEF, 0xBB, 0xBF, ..] => Some(UTF_8),
        [0xFF, 0xFE, ..] => Some(UTF_16LE),
        [0xFE, 0xFF, ..] => Some(UTF_16BE),
        _ => None,
    }
}

/// Automatic detection: BOM, then valid UTF-8, then the detector (trusted only with enough
/// evidence), then `fallback`, then Windows-1252.
pub fn detect(sample: &[u8], fallback: Option<&'static Encoding>) -> &'static Encoding {
    if let Some(enc) = sniff_bom(sample) {
        return enc;
    }
    let sample = &sample[..sample.len().min(SAMPLE_LIMIT)];
    // A sample cut inside a multi-byte sequence is still UTF-8 if only its end is broken.
    let valid = match std::str::from_utf8(sample) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none() && sample.len() == SAMPLE_LIMIT,
    };
    if valid {
        return UTF_8;
    }
    let high = sample.iter().filter(|b| **b >= 0x80).count();
    if high >= MIN_EVIDENCE {
        let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
        detector.feed(sample, true);
        let guess = detector.guess(None, Utf8Detection::Deny);
        if guess != UTF_8 {
            return guess;
        }
    }
    fallback.unwrap_or(WINDOWS_1252)
}

/// How a file is decoded once the settings are applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Fixed(&'static Encoding),
    /// Needs the file contents: see [`detect`].
    Auto(Option<&'static Encoding>),
}

/// Applies the resolution order given the attribute value of the file, if any.
pub fn choose(attr: Option<&str>, setting: Option<&TextEncoding>, sample: &[u8]) -> Choice {
    let default = TextEncoding::default();
    let setting = setting.unwrap_or(&default);
    if !setting.forced
        && let Some(enc) = attr.and_then(|a| attribute_encoding(a, sample))
    {
        return Choice::Fixed(enc);
    }
    match parse_id(&setting.mode) {
        Some(enc) => Choice::Fixed(enc),
        None => Choice::Auto(setting.fallback.as_deref().and_then(parse_id)),
    }
}

/// Resolves the encoding of `path` for a given sample of its contents.
pub fn resolve(
    repo: &Repository,
    path: &str,
    setting: Option<&TextEncoding>,
    sample: &[u8],
) -> &'static Encoding {
    let attr = if setting.is_some_and(|s| s.forced) {
        None
    } else {
        attribute_value(repo, path)
    };
    resolve_with(attr.as_deref(), setting, sample)
}

/// [`resolve`] with the attribute already looked up.
pub fn resolve_with(
    attr: Option<&str>,
    setting: Option<&TextEncoding>,
    sample: &[u8],
) -> &'static Encoding {
    match choose(attr, setting, sample) {
        Choice::Fixed(enc) => enc,
        Choice::Auto(fallback) => detect(sample, fallback),
    }
}

/// Decodes bytes that hold no NUL-separated wide text (every encoding but UTF-16).
pub fn decode(bytes: &[u8], enc: &'static Encoding) -> String {
    enc.decode_without_bom_handling(bytes).0.into_owned()
}

/// Whole UTF-16 file to text. Fails on invalid UTF-16 or when the text holds NUL, which
/// marks genuinely binary data.
pub fn decode_wide(bytes: &[u8], enc: &'static Encoding) -> Option<Wide> {
    let bom = match enc {
        e if e == UTF_16LE => bytes.starts_with(&[0xFF, 0xFE]),
        _ => bytes.starts_with(&[0xFE, 0xFF]),
    };
    let body = if bom { &bytes[2..] } else { bytes };
    let text = enc.decode_without_bom_handling_and_without_replacement(body)?;
    if text.contains('\0') {
        return None;
    }
    Some(Wide {
        text: match text {
            Cow::Borrowed(t) => t.to_string(),
            Cow::Owned(t) => t,
        },
        bom,
    })
}

/// Text of a UTF-16 file and whether it started with a byte order mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wide {
    pub text: String,
    pub bom: bool,
}

/// Text back to file bytes (UTF-16 is written by hand: `encoding_rs` only decodes it).
pub fn encode(text: &str, enc: &'static Encoding, bom: bool) -> Vec<u8> {
    if !is_wide(enc) {
        return enc.encode(text).0.into_owned();
    }
    let le = enc == UTF_16LE;
    let mut out = Vec::with_capacity(text.len() * 2 + 2);
    let mut push = |unit: u16| {
        out.extend_from_slice(&if le {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        });
    };
    if bom {
        push(0xFEFF);
    }
    text.encode_utf16().for_each(&mut push);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(mode: &str) -> TextEncoding {
        TextEncoding {
            mode: mode.into(),
            ..Default::default()
        }
    }

    #[test]
    fn parses_only_supported_ids() {
        assert_eq!(parse_id("windows-1252"), Some(WINDOWS_1252));
        assert_eq!(parse_id("UTF-16LE"), Some(UTF_16LE));
        assert!(parse_id("koi8-r").is_some() && parse_id("shift_jis").is_some());
        assert_eq!(parse_id("auto"), None);
        assert_eq!(parse_id("latin2"), None);
        assert!(SUPPORTED.iter().all(|id| parse_id(id).is_some()));
    }

    #[test]
    fn attribute_beats_the_settings() {
        let s = setting("windows-1251");
        assert_eq!(resolve_with(Some("UTF-16LE"), Some(&s), b""), UTF_16LE);
        assert_eq!(resolve_with(Some("nonsense"), Some(&s), b""), {
            parse_id("windows-1251").unwrap()
        });
    }

    #[test]
    fn forced_choice_beats_the_attribute() {
        let s = TextEncoding {
            mode: "utf-8".into(),
            forced: true,
            ..Default::default()
        };
        assert_eq!(resolve_with(Some("UTF-16LE"), Some(&s), b""), UTF_8);
    }

    #[test]
    fn setting_beats_auto_and_missing_means_auto() {
        assert_eq!(
            resolve_with(None, Some(&setting("koi8-r")), b"caf\xe9"),
            parse_id("koi8-r").unwrap()
        );
        assert_eq!(resolve_with(None, None, "café".as_bytes()), UTF_8);
        assert_eq!(resolve_with(None, Some(&setting("auto")), b"abc"), UTF_8);
    }

    #[test]
    fn plain_utf16_attribute_follows_the_bom() {
        assert_eq!(
            attribute_encoding("UTF-16", &[0xFE, 0xFF, 0]),
            Some(UTF_16BE)
        );
        assert_eq!(attribute_encoding("utf-16", &[0xFF, 0xFE]), Some(UTF_16LE));
    }

    #[test]
    fn auto_detects_boms_and_utf8() {
        assert_eq!(detect(&[0xFF, 0xFE, b'a', 0], None), UTF_16LE);
        assert_eq!(detect(&[0xFE, 0xFF, 0, b'a'], None), UTF_16BE);
        assert_eq!(detect(b"\xEF\xBB\xBFabc", None), UTF_8);
        assert_eq!(detect("año ñandú".as_bytes(), None), UTF_8);
        assert_eq!(detect(b"plain ascii", None), UTF_8);
    }

    #[test]
    fn auto_falls_back_when_not_confident() {
        // One accent: not enough evidence.
        assert_eq!(detect(b"caf\xe9\n", None), WINDOWS_1252);
        let koi8 = parse_id("koi8-r");
        assert_eq!(detect(b"caf\xe9\n", koi8), koi8.unwrap());
    }

    #[test]
    fn auto_detects_a_legacy_encoding_with_enough_text() {
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(
            "Привет, мир! Это длинный текст на русском языке для проверки определения кодировки.",
        );
        assert_eq!(detect(&bytes, None), encoding_rs::WINDOWS_1251);
        let (bytes, _, _) = encoding_rs::SHIFT_JIS
            .encode("これは日本語のテキストです。文字コードの自動判定を確認します。");
        assert_eq!(detect(&bytes, None), encoding_rs::SHIFT_JIS);
    }

    #[test]
    fn decodes_and_reencodes_legacy_text() {
        let bytes = b"caf\xe9 \x93x\x94\n";
        let text = decode(bytes, WINDOWS_1252);
        assert_eq!(text, "café “x”\n");
        assert_eq!(encode(&text, WINDOWS_1252, false), bytes);
    }

    #[test]
    fn wide_text_round_trips_with_and_without_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend("héllo\r\nwörld\n".encode_utf16().flat_map(u16::to_le_bytes));
        let wide = decode_wide(&bytes, UTF_16LE).unwrap();
        assert!(wide.bom);
        assert_eq!(wide.text, "héllo\r\nwörld\n");
        assert_eq!(encode(&wide.text, UTF_16LE, true), bytes);

        let be: Vec<u8> = "añ\n".encode_utf16().flat_map(u16::to_be_bytes).collect();
        let wide = decode_wide(&be, UTF_16BE).unwrap();
        assert!(!wide.bom);
        assert_eq!(encode(&wide.text, UTF_16BE, false), be);
    }

    #[test]
    fn binary_data_is_not_wide_text() {
        assert!(decode_wide(&[0x89, b'P', b'N', b'G', 0, 0, 0, 0], UTF_16LE).is_none());
        // Lone surrogate.
        assert!(decode_wide(&[0x00, 0xD8], UTF_16LE).is_none());
    }
}
