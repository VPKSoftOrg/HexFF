//! Searching documents for byte patterns built from hex, text or typed values.
//!
//! A [`SearchQuery`] from the frontend is turned into a [`Pattern`]: a sequence of [`Matcher`]s.
//! The search reads the content in chunks that overlap by the pattern length minus one, so
//! matches across chunk boundaries are found, and calls back to read each chunk so the caller can
//! hold the document lock only while a chunk is being read.

use crate::encode::{encode_value, EditableType};
use crate::text::{CharEncoder, TextInspectorEncoding};
use serde::Deserialize;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

/// The number of bytes read at a time.
pub const SEARCH_CHUNK_LENGTH: usize = 1024 * 1024;

/// The longest pattern a search accepts.
pub const MAX_PATTERN_LENGTH: usize = 64 * 1024;

/// What to search for, as entered by the user.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SearchQuery {
    /// Hexadecimal bytes such as `48 65 6c`; `??` matches any byte and `4?` any low nibble.
    Hex { text: String },
    /// Text in one of the text inspector's encodings; `big_endian` applies to UTF-16 and UTF-32.
    /// With `ignore_case`, a letter also matches its other case when that encodes to as many bytes.
    Text {
        text: String,
        encoding: TextInspectorEncoding,
        big_endian: bool,
        ignore_case: bool,
    },
    /// A value of a data inspector type, written as the data inspector's editor accepts it
    /// (see [`encode_value`]).
    Number {
        text: String,
        kind: EditableType,
        big_endian: bool,
    },
}

/// How a part of a pattern is matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Matcher {
    /// The byte equals the value.
    Exact(u8),
    /// The bits selected by the mask equal the value's.
    Masked { value: u8, mask: u8 },
    /// The bytes equal one of the alternatives, which all have the same length (the cases of a
    /// letter).
    OneOf(Vec<Vec<u8>>),
}

impl Matcher {
    /// The number of bytes the matcher matches.
    fn len(&self) -> usize {
        match self {
            Self::Exact(_) | Self::Masked { .. } => 1,
            Self::OneOf(alternatives) => alternatives.first().map_or(0, Vec::len),
        }
    }

    /// Whether the matcher matches the start of `data`, which holds at least `len()` bytes.
    fn matches(&self, data: &[u8]) -> bool {
        match self {
            Self::Exact(value) => data[0] == *value,
            Self::Masked { value, mask } => data[0] & mask == value & mask,
            Self::OneOf(alternatives) => alternatives
                .iter()
                .any(|bytes| data.starts_with(bytes.as_slice())),
        }
    }
}

/// A byte pattern to search for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    matchers: Vec<Matcher>,
    len: usize,
}

impl Pattern {
    fn new(matchers: Vec<Matcher>) -> Self {
        let len = matchers.iter().map(Matcher::len).sum();
        Self { matchers, len }
    }

    /// The pattern length in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// The bytes of the pattern if every byte must match exactly.
    fn exact_bytes(&self) -> Option<Vec<u8>> {
        self.matchers
            .iter()
            .map(|matcher| match matcher {
                Matcher::Exact(value) => Some(*value),
                _ => None,
            })
            .collect()
    }

    fn matches_at(&self, data: &[u8], mut position: usize) -> bool {
        for matcher in &self.matchers {
            if !matcher.matches(&data[position..]) {
                return false;
            }
            position += matcher.len();
        }
        true
    }

    /// Finds every match in `data`, calling `found` with each start position in order.
    fn find_all(&self, data: &[u8], mut found: impl FnMut(usize) -> bool) {
        if data.len() < self.len() {
            return;
        }
        if let Some(bytes) = self.exact_bytes() {
            // Search again one byte after each match so overlapping matches are found too
            // (`find_iter` would skip them).
            let finder = memchr::memmem::Finder::new(&bytes);
            let mut position = 0;
            while let Some(found_at) = finder.find(&data[position..]) {
                if !found(position + found_at) {
                    return;
                }
                position += found_at + 1;
            }
            return;
        }
        for position in 0..=data.len() - self.len() {
            if self.matches_at(data, position) && !found(position) {
                return;
            }
        }
    }
}

impl SearchQuery {
    /// Turns the query into a byte pattern.
    pub fn to_pattern(&self) -> Result<Pattern, String> {
        let matchers = match self {
            Self::Hex { text } => parse_hex(text)?,
            Self::Text {
                text,
                encoding,
                big_endian,
                ignore_case,
            } => encode_text(text, *encoding, *big_endian, *ignore_case)?,
            Self::Number {
                text,
                kind,
                big_endian,
            } => encode_value(*kind, text, *big_endian)
                .map_err(|reason| {
                    format!(
                        "'{}' is not a valid {kind:?} value ({reason:?})",
                        text.trim()
                    )
                })?
                .into_iter()
                .map(Matcher::Exact)
                .collect(),
        };

        let pattern = Pattern::new(matchers);
        if pattern.len() == 0 {
            return Err("The search pattern is empty".to_string());
        }
        if pattern.len() > MAX_PATTERN_LENGTH {
            return Err(format!(
                "The search pattern is longer than {MAX_PATTERN_LENGTH} bytes"
            ));
        }
        Ok(pattern)
    }
}

/// Parses hex bytes. Whitespace is ignored; `?` is a wildcard nibble.
fn parse_hex(text: &str) -> Result<Vec<Matcher>, String> {
    let digits: Vec<char> = text
        .trim()
        .trim_start_matches("0x")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !digits.len().is_multiple_of(2) {
        return Err("Hex bytes need two digits each".to_string());
    }

    digits
        .chunks(2)
        .map(|pair| {
            let nibble = |c: char| -> Result<Option<u8>, String> {
                if c == '?' {
                    Ok(None)
                } else {
                    c.to_digit(16)
                        .map(|d| Some(d as u8))
                        .ok_or_else(|| format!("'{c}' is not a hex digit"))
                }
            };
            match (nibble(pair[0])?, nibble(pair[1])?) {
                (Some(high), Some(low)) => Ok(Matcher::Exact(high << 4 | low)),
                (high, low) => Ok(Matcher::Masked {
                    value: high.unwrap_or(0) << 4 | low.unwrap_or(0),
                    mask: if high.is_some() { 0xf0 } else { 0 }
                        | if low.is_some() { 0x0f } else { 0 },
                }),
            }
        })
        .collect()
}

/// The single character a case mapping gives, if it gives exactly one.
fn single_char(mut chars: impl Iterator<Item = char>) -> Option<char> {
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// Encodes text. With `ignore_case`, a character also matches its lower and upper case forms that
/// the encoding has and that encode to as many bytes; others are matched as typed.
fn encode_text(
    text: &str,
    encoding: TextInspectorEncoding,
    big_endian: bool,
    ignore_case: bool,
) -> Result<Vec<Matcher>, String> {
    let encoder = CharEncoder::new(encoding, big_endian);
    let mut matchers = Vec::new();
    for c in text.chars() {
        let bytes = encoder
            .encode(c)
            .ok_or_else(|| format!("'{c}' can't be written in the {encoding:?} encoding"))?;
        let mut alternatives = vec![bytes.clone()];
        if ignore_case {
            let cases = [single_char(c.to_lowercase()), single_char(c.to_uppercase())];
            for other in cases.into_iter().flatten() {
                if let Some(other_bytes) = encoder.encode(other) {
                    if other_bytes.len() == bytes.len() && !alternatives.contains(&other_bytes) {
                        alternatives.push(other_bytes);
                    }
                }
            }
        }
        if alternatives.len() == 1 {
            matchers.extend(bytes.into_iter().map(Matcher::Exact));
        } else {
            matchers.push(Matcher::OneOf(alternatives));
        }
    }
    Ok(matchers)
}

/// Which matches a search looks for.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SearchDirection {
    /// The first match starting at or after `from`.
    Next,
    /// The last match starting before `from`.
    Previous,
    /// All matches, in order, up to the limit.
    All,
}

/// The result of a search.
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    /// The start offsets of the matches.
    pub matches: Vec<u64>,
    /// The length of each match in bytes.
    pub match_length: u64,
    /// Whether more matches exist than were returned.
    pub truncated: bool,
    /// Whether the search was cancelled before it finished.
    pub cancelled: bool,
}

/// Where and how a search looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchOptions {
    /// The offset to search from (ignored for [`SearchDirection::All`]).
    pub from: u64,
    pub direction: SearchDirection,
    /// The largest number of matches [`SearchDirection::All`] returns.
    pub limit: usize,
}

/// Searches content of `len` bytes for `pattern`.
///
/// `read` reads a range of the content (like `Document::read_range`); `progress` is called with
/// the number of bytes scanned so far; `cancel` stops the search early.
pub fn search(
    pattern: &Pattern,
    len: u64,
    options: SearchOptions,
    cancel: &AtomicBool,
    mut read: impl FnMut(u64, usize) -> io::Result<Vec<u8>>,
    mut progress: impl FnMut(u64),
) -> io::Result<SearchResult> {
    let SearchOptions {
        from,
        direction,
        limit,
    } = options;
    let pattern_len = pattern.len() as u64;
    let mut result = SearchResult {
        matches: Vec::new(),
        match_length: pattern_len,
        truncated: false,
        cancelled: false,
    };
    if pattern_len > len {
        return Ok(result);
    }
    // The last offset where a match can start.
    let last_start = len - pattern_len;
    let overlap = pattern_len - 1;
    let step = SEARCH_CHUNK_LENGTH as u64;

    match direction {
        SearchDirection::Next | SearchDirection::All => {
            let limit = if direction == SearchDirection::Next {
                1
            } else {
                limit
            };
            let mut start = if direction == SearchDirection::Next {
                from
            } else {
                0
            };
            while start <= last_start {
                if cancel.load(Ordering::Relaxed) {
                    result.cancelled = true;
                    break;
                }
                let chunk = read(start, (step + overlap) as usize)?;
                let mut done = false;
                pattern.find_all(&chunk, |position| {
                    let offset = start + position as u64;
                    // Matches starting in the overlap are found again in the next chunk.
                    if position as u64 >= step && start + step <= last_start {
                        return false;
                    }
                    if result.matches.len() == limit {
                        result.truncated = true;
                        done = true;
                        return false;
                    }
                    result.matches.push(offset);
                    true
                });
                if done || (direction == SearchDirection::Next && !result.matches.is_empty()) {
                    break;
                }
                start += step;
                progress(start.min(len));
            }
        }
        SearchDirection::Previous => {
            // Matches must start before `from`; scan chunks from the end towards the start.
            let end_start = from.min(last_start + 1);
            let mut chunk_end = end_start;
            while chunk_end > 0 {
                if cancel.load(Ordering::Relaxed) {
                    result.cancelled = true;
                    break;
                }
                let chunk_start = chunk_end.saturating_sub(step);
                let chunk = read(chunk_start, (chunk_end - chunk_start + overlap) as usize)?;
                let mut last = None;
                pattern.find_all(&chunk, |position| {
                    let offset = chunk_start + position as u64;
                    if offset < chunk_end {
                        last = Some(offset);
                    }
                    true
                });
                if let Some(offset) = last {
                    result.matches.push(offset);
                    break;
                }
                progress(len - chunk_start);
                chunk_end = chunk_start;
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Pattern {
        SearchQuery::Hex {
            text: text.to_string(),
        }
        .to_pattern()
        .unwrap()
    }

    fn run(
        pattern: &Pattern,
        data: &[u8],
        from: u64,
        direction: SearchDirection,
        limit: usize,
    ) -> SearchResult {
        search(
            pattern,
            data.len() as u64,
            SearchOptions {
                from,
                direction,
                limit,
            },
            &AtomicBool::new(false),
            |offset, length| {
                let start = offset as usize;
                let end = (start + length).min(data.len());
                Ok(data[start.min(end)..end].to_vec())
            },
            |_| {},
        )
        .unwrap()
    }

    #[test]
    fn hex_patterns_with_wildcards() {
        assert_eq!(
            hex("48 65").matchers,
            vec![Matcher::Exact(0x48), Matcher::Exact(0x65)]
        );
        assert_eq!(hex("0x4865"), hex("48 65"));
        assert_eq!(
            hex("?? 4?").matchers,
            vec![
                Matcher::Masked { value: 0, mask: 0 },
                Matcher::Masked {
                    value: 0x40,
                    mask: 0xf0
                }
            ]
        );
        assert!(SearchQuery::Hex { text: "4".into() }.to_pattern().is_err());
        assert!(SearchQuery::Hex { text: "zz".into() }.to_pattern().is_err());
        assert!(SearchQuery::Hex { text: " ".into() }.to_pattern().is_err());
    }

    fn text(
        text: &str,
        encoding: TextInspectorEncoding,
        big_endian: bool,
    ) -> Result<Pattern, String> {
        SearchQuery::Text {
            text: text.into(),
            encoding,
            big_endian,
            ignore_case: false,
        }
        .to_pattern()
    }

    #[test]
    fn text_in_encodings() {
        use TextInspectorEncoding::*;
        let bytes = |p: Result<Pattern, String>| p.unwrap().exact_bytes().unwrap();

        assert_eq!(bytes(text("Hi", Ascii, false)), b"Hi");
        assert_eq!(bytes(text("é", Utf8, false)), [0xc3, 0xa9]);
        assert_eq!(bytes(text("A", Utf16, false)), [0x41, 0]);
        assert_eq!(bytes(text("A", Utf16, true)), [0, 0x41]);
        assert_eq!(bytes(text("😀", Utf16, false)), [0x3d, 0xd8, 0x00, 0xde]);
        assert_eq!(bytes(text("😀", Utf16, true)), [0xd8, 0x3d, 0xde, 0x00]);
        assert_eq!(bytes(text("A", Utf32, true)), [0, 0, 0, 0x41]);
        assert_eq!(bytes(text("A", Utf32, false)), [0x41, 0, 0, 0]);
        assert!(text("é", Ascii, false).is_err());
        // The byte order applies only to UTF-16 and UTF-32.
        assert_eq!(bytes(text("Hi", Utf8, true)), b"Hi");
    }

    #[test]
    fn text_in_single_byte_encodings() {
        use TextInspectorEncoding::*;
        let bytes = |p: Result<Pattern, String>| p.unwrap().exact_bytes().unwrap();

        assert_eq!(bytes(text("é", Latin1, false)), [0xe9]);
        assert_eq!(bytes(text("€", Windows1252, false)), [0x80]);
        assert_eq!(bytes(text("€", Iso8859_15, false)), [0xa4]);
        assert!(text("€", Latin1, false).is_err());
        assert_eq!(bytes(text("Да", Windows1251, false)), [0xc4, 0xe0]);
        assert_eq!(bytes(text("Да", Koi8R, false)), [0xe4, 0xc1]);
        assert_eq!(bytes(text("Ω", Iso8859_7, false)), [0xd9]);
        assert_eq!(bytes(text("é", Macintosh, false)), [0x8e]);
        assert_eq!(bytes(text("Hi 1", Ibm037, false)), [0xc8, 0x89, 0x40, 0xf1]);
        assert!(text("😀", Windows1250, false).is_err());
    }

    #[test]
    fn ignore_case_in_other_encodings() {
        let find = |query: &str, encoding, data: &[u8]| {
            let pattern = SearchQuery::Text {
                text: query.into(),
                encoding,
                big_endian: false,
                ignore_case: true,
            }
            .to_pattern()
            .unwrap();
            run(&pattern, data, 0, SearchDirection::All, 10).matches
        };

        // Non-ASCII letters fold too.
        assert_eq!(
            find("ä", TextInspectorEncoding::Latin1, b"x\xc4 \xe4"),
            vec![1, 3]
        );
        // EBCDIC letters fold by character, not by ASCII byte values.
        assert_eq!(
            find("a", TextInspectorEncoding::Ibm037, &[0xc1, 0x81, 0x41]),
            vec![0, 1]
        );
        // UTF-8: Ω (ce a9) and ω (cf 89) differ in both bytes; mixed bytes (ce 89 is Ή) don't match.
        let data = "Ω ω Ή".as_bytes();
        assert_eq!(find("ω", TextInspectorEncoding::Utf8, data), vec![0, 3]);
        // UTF-16: Д is 14 04 and д 34 04.
        assert_eq!(
            find(
                "д",
                TextInspectorEncoding::Utf16,
                &[0x14, 0x04, 0x34, 0x04, 0x14, 0x05]
            ),
            vec![0, 2]
        );
        // The pattern length counts the bytes of every case alternative once.
        let pattern = SearchQuery::Text {
            text: "aä".into(),
            encoding: TextInspectorEncoding::Utf8,
            big_endian: false,
            ignore_case: true,
        }
        .to_pattern()
        .unwrap();
        assert_eq!(pattern.len(), 3);
    }

    #[test]
    fn numbers_in_both_byte_orders() {
        let number = |text: &str, kind, big_endian| {
            SearchQuery::Number {
                text: text.into(),
                kind,
                big_endian,
            }
            .to_pattern()
            .map(|p| p.exact_bytes().unwrap())
        };

        use EditableType::*;
        assert_eq!(number("258", U16, false).unwrap(), [2, 1]);
        assert_eq!(number("258", U16, true).unwrap(), [1, 2]);
        assert_eq!(number("0x0102", U16, true).unwrap(), [1, 2]);
        assert_eq!(number("-1", I32, false).unwrap(), [0xff; 4]);
        assert_eq!(number("1.5", F32, false).unwrap(), 1.5f32.to_le_bytes());
        assert!(number("256", U8, false).is_err());
        assert!(number("-1", U32, false).is_err());
        assert!(number("abc", F64, false).is_err());
    }

    #[test]
    fn data_inspector_types() {
        let number = |text: &str, kind, big_endian| {
            SearchQuery::Number {
                text: text.into(),
                kind,
                big_endian,
            }
            .to_pattern()
            .map(|p| p.exact_bytes().unwrap())
        };

        use EditableType::*;
        assert_eq!(number("0x010203", U24, false).unwrap(), [3, 2, 1]);
        assert_eq!(number("-2", I24, true).unwrap(), [0xff, 0xff, 0xfe]);
        assert_eq!(number("1", U128, true).unwrap()[15], 1);
        assert_eq!(
            number("624485", Uleb128, false).unwrap(),
            [0xe5, 0x8e, 0x26]
        );
        assert_eq!(
            number("-123456", Sleb128, false).unwrap(),
            [0xc0, 0xbb, 0x78]
        );
        assert_eq!(number("1", F16, false).unwrap(), [0x00, 0x3c]);
        assert_eq!(number("1", Bf16, true).unwrap(), [0x3f, 0x80]);
        assert_eq!(number("0100 0001", Binary, false).unwrap(), [0x41]);
        assert_eq!(number("101", Octal, false).unwrap(), [0x41]);
        assert_eq!(
            number("{00112233-4455-6677-8899-aabbccddeeff}", Guid, false).unwrap(),
            [
                0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
                0xee, 0xff
            ]
        );
        assert!(number("1e10", F16, false).is_err());
        assert!(number("not a guid", Guid, false).is_err());
    }

    #[test]
    fn ignore_case_folds_ascii_letters() {
        let pattern = SearchQuery::Text {
            text: "Ab1".into(),
            encoding: TextInspectorEncoding::Ascii,
            big_endian: false,
            ignore_case: true,
        }
        .to_pattern()
        .unwrap();

        let result = run(&pattern, b"xxaB1 AB1 ab2", 0, SearchDirection::All, 10);
        assert_eq!(result.matches, vec![2, 6]);
    }

    #[test]
    fn find_next_previous_and_all() {
        let data = b"abcXYabcXYabc";
        let pattern = hex("61 62 63"); // "abc"

        assert_eq!(
            run(&pattern, data, 0, SearchDirection::Next, 0).matches,
            vec![0]
        );
        assert_eq!(
            run(&pattern, data, 1, SearchDirection::Next, 0).matches,
            vec![5]
        );
        assert!(run(&pattern, data, 11, SearchDirection::Next, 0)
            .matches
            .is_empty());

        assert_eq!(
            run(&pattern, data, 13, SearchDirection::Previous, 0).matches,
            vec![10]
        );
        assert_eq!(
            run(&pattern, data, 10, SearchDirection::Previous, 0).matches,
            vec![5]
        );
        assert!(run(&pattern, data, 0, SearchDirection::Previous, 0)
            .matches
            .is_empty());

        let all = run(&pattern, data, 0, SearchDirection::All, 10);
        assert_eq!(all.matches, vec![0, 5, 10]);
        assert_eq!(all.match_length, 3);
        assert!(!all.truncated);

        let limited = run(&pattern, data, 0, SearchDirection::All, 2);
        assert_eq!(limited.matches, vec![0, 5]);
        assert!(limited.truncated);
    }

    #[test]
    fn wildcard_search() {
        let data = [0x10, 0x41, 0x20, 0x4f, 0x30, 0x51];
        let result = run(&hex("4?"), &data, 0, SearchDirection::All, 10);
        assert_eq!(result.matches, vec![1, 3]);

        let result = run(&hex("?? 4f"), &data, 0, SearchDirection::All, 10);
        assert_eq!(result.matches, vec![2]);
    }

    #[test]
    fn matches_across_chunk_boundaries_are_found_once() {
        let chunk = SEARCH_CHUNK_LENGTH;
        let mut data = vec![0u8; chunk * 3 + 10];
        // One match straddling the first boundary, one exactly at the second, one at the end.
        let positions = [chunk - 2, chunk * 2, data.len() - 4];
        for &position in &positions {
            data[position..position + 4].copy_from_slice(b"FIND");
        }
        let pattern = hex("46 49 4e 44");

        let all = run(&pattern, &data, 0, SearchDirection::All, 100);
        assert_eq!(
            all.matches,
            positions.iter().map(|&p| p as u64).collect::<Vec<_>>()
        );

        assert_eq!(
            run(&pattern, &data, chunk as u64, SearchDirection::Next, 0).matches,
            vec![(chunk * 2) as u64]
        );
        assert_eq!(
            run(
                &pattern,
                &data,
                (chunk * 2) as u64,
                SearchDirection::Previous,
                0
            )
            .matches,
            vec![(chunk - 2) as u64]
        );
        assert_eq!(
            run(
                &pattern,
                &data,
                data.len() as u64,
                SearchDirection::Previous,
                0
            )
            .matches,
            vec![(data.len() - 4) as u64]
        );
    }

    #[test]
    fn overlapping_matches_are_all_found() {
        let result = run(&hex("61 61"), b"aaaa", 0, SearchDirection::All, 10);
        assert_eq!(result.matches, vec![0, 1, 2]);
    }

    #[test]
    fn pattern_longer_than_content_finds_nothing() {
        let result = run(&hex("01 02 03"), b"\x01\x02", 0, SearchDirection::All, 10);
        assert!(result.matches.is_empty());
    }

    #[test]
    fn cancelled_search_stops() {
        let data = vec![0u8; SEARCH_CHUNK_LENGTH * 2];
        let cancel = AtomicBool::new(true);
        let result = search(
            &hex("01"),
            data.len() as u64,
            SearchOptions {
                from: 0,
                direction: SearchDirection::All,
                limit: 10,
            },
            &cancel,
            |offset, length| {
                let start = offset as usize;
                Ok(data[start..(start + length).min(data.len())].to_vec())
            },
            |_| {},
        )
        .unwrap();
        assert!(result.cancelled);
    }

    /// The JSON shapes are part of the contract with the types in `TauriWrappers.ts`.
    #[test]
    fn queries_deserialize_from_frontend_json() {
        let query = |json: &str| serde_json::from_str::<SearchQuery>(json).unwrap();

        assert_eq!(
            query(r#"{"type":"hex","text":"48 ??"}"#),
            SearchQuery::Hex {
                text: "48 ??".into()
            }
        );
        assert_eq!(
            query(
                r#"{"type":"text","text":"Hi","encoding":"utf-16","bigEndian":false,"ignoreCase":true}"#
            ),
            SearchQuery::Text {
                text: "Hi".into(),
                encoding: TextInspectorEncoding::Utf16,
                big_endian: false,
                ignore_case: true,
            }
        );
        assert_eq!(
            query(r#"{"type":"number","text":"1","kind":"bf16","bigEndian":true}"#),
            SearchQuery::Number {
                text: "1".into(),
                kind: EditableType::Bf16,
                big_endian: true,
            }
        );
        assert_eq!(
            serde_json::from_str::<SearchDirection>(r#""previous""#).unwrap(),
            SearchDirection::Previous
        );
        assert!(serde_json::from_str::<SearchQuery>(r#"{"type":"regex","text":"a"}"#).is_err());
    }

    #[test]
    fn result_serializes_in_camel_case() {
        let result = SearchResult {
            matches: vec![1, 5],
            match_length: 2,
            truncated: false,
            cancelled: true,
        };
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({ "matches": [1, 5], "matchLength": 2, "truncated": false, "cancelled": true })
        );
    }

    #[test]
    fn pattern_length_is_limited() {
        let at_limit = "00".repeat(MAX_PATTERN_LENGTH);
        assert_eq!(
            SearchQuery::Hex { text: at_limit }
                .to_pattern()
                .unwrap()
                .len(),
            MAX_PATTERN_LENGTH
        );

        let too_long = "00".repeat(MAX_PATTERN_LENGTH + 1);
        assert!(SearchQuery::Hex { text: too_long }.to_pattern().is_err());
    }

    #[test]
    fn integer_limits_and_hex_negatives() {
        let number = |text: &str, kind| {
            SearchQuery::Number {
                text: text.into(),
                kind,
                big_endian: false,
            }
            .to_pattern()
            .map(|p| p.exact_bytes().unwrap())
        };

        assert_eq!(number("-128", EditableType::I8).unwrap(), [0x80]);
        assert!(number("-129", EditableType::I8).is_err());
        assert_eq!(number("-0x80", EditableType::I8).unwrap(), [0x80]);
        assert_eq!(number("0XFF", EditableType::U8).unwrap(), [0xff]);
        assert_eq!(
            number("18446744073709551615", EditableType::U64).unwrap(),
            [0xff; 8]
        );
        assert!(number("18446744073709551616", EditableType::U64).is_err());
        assert!(number("", EditableType::U16).is_err());
        assert!(number("1.5", EditableType::U32).is_err());
    }

    #[test]
    fn empty_text_is_an_error() {
        let query = SearchQuery::Text {
            text: String::new(),
            encoding: TextInspectorEncoding::Utf8,
            big_endian: false,
            ignore_case: false,
        };
        assert!(query.to_pattern().is_err());
    }
}
