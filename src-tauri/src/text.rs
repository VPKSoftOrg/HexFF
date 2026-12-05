//! Text decoding for the text inspector, and the character decoders shared with the data inspector.
//!
//! The text inspector shows one cell per byte: a character sits in the cell of its first byte and
//! the cells of its remaining bytes are empty (`Some("")`). Bytes that don't decode, and control
//! characters, are `None`, so the frontend can tell them from a real `.`.

use encoding_rs::Encoding;
use serde::Deserialize;
use std::collections::HashMap;

/// The bytes read before the requested range, so a character that starts above the view
/// (or a surrogate pair split by it) is decoded instead of shown as invalid bytes.
pub const TEXT_LOOKBACK: usize = 4;

/// A text encoding of the text inspector. The names are part of the contract with
/// `TextInspectorEncoding` in `TauriWrappers.ts`.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub enum TextInspectorEncoding {
    #[serde(rename = "ascii")]
    Ascii,
    #[serde(rename = "latin1")]
    Latin1,
    #[serde(rename = "windows-1250")]
    Windows1250,
    #[serde(rename = "windows-1251")]
    Windows1251,
    #[serde(rename = "windows-1252")]
    Windows1252,
    #[serde(rename = "windows-1253")]
    Windows1253,
    #[serde(rename = "windows-1254")]
    Windows1254,
    #[serde(rename = "windows-1257")]
    Windows1257,
    #[serde(rename = "iso-8859-2")]
    Iso8859_2,
    #[serde(rename = "iso-8859-5")]
    Iso8859_5,
    #[serde(rename = "iso-8859-7")]
    Iso8859_7,
    #[serde(rename = "iso-8859-15")]
    Iso8859_15,
    #[serde(rename = "koi8-r")]
    Koi8R,
    #[serde(rename = "ibm866")]
    Ibm866,
    #[serde(rename = "macintosh")]
    Macintosh,
    #[serde(rename = "ibm037")]
    Ibm037,
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "utf-16")]
    Utf16,
    #[serde(rename = "utf-32")]
    Utf32,
}

impl TextInspectorEncoding {
    /// The `encoding_rs` encoding for the single-byte encodings it supports.
    fn web_encoding(self) -> Option<&'static Encoding> {
        Some(match self {
            Self::Windows1250 => encoding_rs::WINDOWS_1250,
            Self::Windows1251 => encoding_rs::WINDOWS_1251,
            Self::Windows1252 => encoding_rs::WINDOWS_1252,
            Self::Windows1253 => encoding_rs::WINDOWS_1253,
            Self::Windows1254 => encoding_rs::WINDOWS_1254,
            Self::Windows1257 => encoding_rs::WINDOWS_1257,
            Self::Iso8859_2 => encoding_rs::ISO_8859_2,
            Self::Iso8859_5 => encoding_rs::ISO_8859_5,
            Self::Iso8859_7 => encoding_rs::ISO_8859_7,
            Self::Iso8859_15 => encoding_rs::ISO_8859_15,
            Self::Koi8R => encoding_rs::KOI8_R,
            Self::Ibm866 => encoding_rs::IBM866,
            Self::Macintosh => encoding_rs::MACINTOSH,
            _ => return None,
        })
    }

    /// The character of each byte value for single-byte encodings; `None` for multi-byte ones.
    fn byte_table(self) -> Option<[Option<char>; 256]> {
        let mut table = [None; 256];
        for (byte, entry) in (0..=255u8).zip(table.iter_mut()) {
            *entry = match self {
                Self::Ascii => byte.is_ascii().then_some(char::from(byte)),
                // ISO-8859-1 maps every byte to the code point of the same value.
                Self::Latin1 => Some(char::from(byte)),
                Self::Ibm037 => Some(IBM037[usize::from(byte)]),
                Self::Utf8 | Self::Utf16 | Self::Utf32 => return None,
                _ => {
                    let bytes = [byte];
                    let (text, had_errors) =
                        self.web_encoding()?.decode_without_bom_handling(&bytes);
                    if had_errors {
                        None
                    } else {
                        text.chars().next()
                    }
                }
            };
        }
        Some(table)
    }
}

/// Encodes characters in a [`TextInspectorEncoding`], the reverse of [`decode_text`]; used by text
/// searches.
pub struct CharEncoder {
    encoding: TextInspectorEncoding,
    big_endian: bool,
    /// The byte of each character of a single-byte encoding.
    bytes: HashMap<char, u8>,
}

impl CharEncoder {
    /// Creates an encoder; `big_endian` applies to UTF-16 and UTF-32.
    pub fn new(encoding: TextInspectorEncoding, big_endian: bool) -> Self {
        let mut bytes = HashMap::new();
        if let Some(table) = encoding.byte_table() {
            // Iterate backwards so a character that two bytes decode to maps to the lower byte.
            for (byte, c) in table.iter().enumerate().rev() {
                if let Some(c) = c {
                    bytes.insert(*c, byte as u8);
                }
            }
        }
        Self {
            encoding,
            big_endian,
            bytes,
        }
    }

    /// Encodes one character; `None` if the encoding has no such character.
    pub fn encode(&self, c: char) -> Option<Vec<u8>> {
        let ordered = |bytes: &[u8]| {
            let mut bytes = bytes.to_vec();
            if self.big_endian {
                bytes.reverse();
            }
            bytes
        };
        match self.encoding {
            TextInspectorEncoding::Utf8 => Some(c.to_string().into_bytes()),
            TextInspectorEncoding::Utf16 => {
                let mut units = [0u16; 2];
                Some(
                    c.encode_utf16(&mut units)
                        .iter()
                        .flat_map(|unit| ordered(&unit.to_le_bytes()))
                        .collect(),
                )
            }
            TextInspectorEncoding::Utf32 => Some(ordered(&(c as u32).to_le_bytes())),
            _ => self.bytes.get(&c).map(|byte| vec![*byte]),
        }
    }
}

/// Decodes `data[skip..]` as text, one cell per byte. The bytes before `skip` are read only to
/// decode a character that starts before the range. For UTF-16 and UTF-32, `phase` (less than the
/// unit size) moves the decoding start, so text at an offset that isn't a multiple of the unit
/// size can be read; for other encodings it is ignored.
pub fn decode_text(
    data: &[u8],
    skip: usize,
    encoding: TextInspectorEncoding,
    big_endian: bool,
    phase: usize,
) -> Vec<Option<String>> {
    let skip = skip.min(data.len());
    let cells = match encoding {
        TextInspectorEncoding::Utf8 => {
            decode_cells(data, utf8_start(data, skip), 1, decode_utf8_char)
        }
        TextInspectorEncoding::Utf16 => decode_cells(data, unit_start(skip, phase, 2), 2, |d| {
            decode_utf16_char(d, big_endian)
        }),
        TextInspectorEncoding::Utf32 => decode_cells(data, unit_start(skip, phase, 4), 4, |d| {
            decode_utf32_char(d, big_endian).map(|c| (c, 4))
        }),
        _ => {
            let table = encoding.byte_table().unwrap_or([None; 256]);
            return data[skip..]
                .iter()
                .map(|b| table[usize::from(*b)].and_then(display_char))
                .collect();
        }
    };
    cells.into_iter().skip(skip).collect()
}

/// Where UTF-8 decoding starts: at `skip`, or at the lead byte of a character it is inside of.
fn utf8_start(data: &[u8], skip: usize) -> usize {
    let is_continuation = |b: u8| (0x80..=0xbf).contains(&b);
    if !data.get(skip).is_some_and(|b| is_continuation(*b)) {
        return skip;
    }
    (1..=skip.min(3))
        .map(|back| skip - back)
        .find(|&position| !is_continuation(data[position]))
        .unwrap_or(skip)
}

/// Where UTF-16 or UTF-32 decoding starts: one unit before the aligned start, when there is one,
/// so a surrogate pair split by the range start is decoded.
fn unit_start(skip: usize, phase: usize, unit: usize) -> usize {
    let aligned = skip + phase % unit;
    aligned.checked_sub(unit).unwrap_or(aligned)
}

/// Decodes `data` from `start` into one cell per byte using `decode`, which returns a character
/// and the number of bytes it used. When decoding fails, `unit` bytes are skipped. Cells before
/// `start` are `None`; a trailing partial unit is empty.
fn decode_cells(
    data: &[u8],
    start: usize,
    unit: usize,
    decode: impl Fn(&[u8]) -> Option<(char, usize)>,
) -> Vec<Option<String>> {
    let mut cells = vec![Some(String::new()); data.len()];
    for cell in cells.iter_mut().take(start) {
        *cell = None;
    }
    let mut position = start;

    while position < data.len() {
        match decode(&data[position..]) {
            Some((c, used)) => {
                cells[position] = display_char(c);
                position += used;
            }
            None if data.len() - position < unit => break,
            None => {
                cells[position] = None;
                position += unit;
            }
        }
    }

    cells
}

/// The cell text of a character; `None` for control characters.
fn display_char(c: char) -> Option<String> {
    (!c.is_control()).then(|| c.to_string())
}

/// Decodes the UTF-8 character at the start of `data`, and the number of bytes it used.
pub fn decode_utf8_char(data: &[u8]) -> Option<(char, usize)> {
    let width = match data.first()? {
        0x00..=0x7f => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    let text = std::str::from_utf8(data.get(..width)?).ok()?;
    text.chars().next().map(|c| (c, width))
}

/// Decodes the UTF-16 character at the start of `data`, including surrogate pairs, and the number
/// of bytes it used.
pub fn decode_utf16_char(data: &[u8], big_endian: bool) -> Option<(char, usize)> {
    let unit = |bytes: &[u8]| -> Option<u16> {
        let bytes: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(if big_endian {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    };

    let first = unit(data)?;
    if let Some(c) = char::from_u32(u32::from(first)) {
        return Some((c, 2));
    }

    let second = unit(data.get(2..)?)?;
    char::decode_utf16([first, second])
        .next()?
        .ok()
        .map(|c| (c, 4))
}

/// Decodes the UTF-32 character at the start of `data`.
pub fn decode_utf32_char(data: &[u8], big_endian: bool) -> Option<char> {
    let bytes: [u8; 4] = data.get(..4)?.try_into().ok()?;
    let value = if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    };
    char::from_u32(value)
}

/// The characters of EBCDIC code page 037 (US/Canada), by byte value.
#[rustfmt::skip]
const IBM037: [char; 256] = [
    '\u{0000}', '\u{0001}', '\u{0002}', '\u{0003}', '\u{009c}', '\u{0009}', '\u{0086}', '\u{007f}',
    '\u{0097}', '\u{008d}', '\u{008e}', '\u{000b}', '\u{000c}', '\u{000d}', '\u{000e}', '\u{000f}',
    '\u{0010}', '\u{0011}', '\u{0012}', '\u{0013}', '\u{009d}', '\u{0085}', '\u{0008}', '\u{0087}',
    '\u{0018}', '\u{0019}', '\u{0092}', '\u{008f}', '\u{001c}', '\u{001d}', '\u{001e}', '\u{001f}',
    '\u{0080}', '\u{0081}', '\u{0082}', '\u{0083}', '\u{0084}', '\u{000a}', '\u{0017}', '\u{001b}',
    '\u{0088}', '\u{0089}', '\u{008a}', '\u{008b}', '\u{008c}', '\u{0005}', '\u{0006}', '\u{0007}',
    '\u{0090}', '\u{0091}', '\u{0016}', '\u{0093}', '\u{0094}', '\u{0095}', '\u{0096}', '\u{0004}',
    '\u{0098}', '\u{0099}', '\u{009a}', '\u{009b}', '\u{0014}', '\u{0015}', '\u{009e}', '\u{001a}',
    '\u{0020}', '\u{00a0}', '\u{00e2}', '\u{00e4}', '\u{00e0}', '\u{00e1}', '\u{00e3}', '\u{00e5}',
    '\u{00e7}', '\u{00f1}', '\u{00a2}', '\u{002e}', '\u{003c}', '\u{0028}', '\u{002b}', '\u{007c}',
    '\u{0026}', '\u{00e9}', '\u{00ea}', '\u{00eb}', '\u{00e8}', '\u{00ed}', '\u{00ee}', '\u{00ef}',
    '\u{00ec}', '\u{00df}', '\u{0021}', '\u{0024}', '\u{002a}', '\u{0029}', '\u{003b}', '\u{00ac}',
    '\u{002d}', '\u{002f}', '\u{00c2}', '\u{00c4}', '\u{00c0}', '\u{00c1}', '\u{00c3}', '\u{00c5}',
    '\u{00c7}', '\u{00d1}', '\u{00a6}', '\u{002c}', '\u{0025}', '\u{005f}', '\u{003e}', '\u{003f}',
    '\u{00f8}', '\u{00c9}', '\u{00ca}', '\u{00cb}', '\u{00c8}', '\u{00cd}', '\u{00ce}', '\u{00cf}',
    '\u{00cc}', '\u{0060}', '\u{003a}', '\u{0023}', '\u{0040}', '\u{0027}', '\u{003d}', '\u{0022}',
    '\u{00d8}', '\u{0061}', '\u{0062}', '\u{0063}', '\u{0064}', '\u{0065}', '\u{0066}', '\u{0067}',
    '\u{0068}', '\u{0069}', '\u{00ab}', '\u{00bb}', '\u{00f0}', '\u{00fd}', '\u{00fe}', '\u{00b1}',
    '\u{00b0}', '\u{006a}', '\u{006b}', '\u{006c}', '\u{006d}', '\u{006e}', '\u{006f}', '\u{0070}',
    '\u{0071}', '\u{0072}', '\u{00aa}', '\u{00ba}', '\u{00e6}', '\u{00b8}', '\u{00c6}', '\u{00a4}',
    '\u{00b5}', '\u{007e}', '\u{0073}', '\u{0074}', '\u{0075}', '\u{0076}', '\u{0077}', '\u{0078}',
    '\u{0079}', '\u{007a}', '\u{00a1}', '\u{00bf}', '\u{00d0}', '\u{00dd}', '\u{00de}', '\u{00ae}',
    '\u{005e}', '\u{00a3}', '\u{00a5}', '\u{00b7}', '\u{00a9}', '\u{00a7}', '\u{00b6}', '\u{00bc}',
    '\u{00bd}', '\u{00be}', '\u{005b}', '\u{005d}', '\u{00af}', '\u{00a8}', '\u{00b4}', '\u{00d7}',
    '\u{007b}', '\u{0041}', '\u{0042}', '\u{0043}', '\u{0044}', '\u{0045}', '\u{0046}', '\u{0047}',
    '\u{0048}', '\u{0049}', '\u{00ad}', '\u{00f4}', '\u{00f6}', '\u{00f2}', '\u{00f3}', '\u{00f5}',
    '\u{007d}', '\u{004a}', '\u{004b}', '\u{004c}', '\u{004d}', '\u{004e}', '\u{004f}', '\u{0050}',
    '\u{0051}', '\u{0052}', '\u{00b9}', '\u{00fb}', '\u{00fc}', '\u{00f9}', '\u{00fa}', '\u{00ff}',
    '\u{005c}', '\u{00f7}', '\u{0053}', '\u{0054}', '\u{0055}', '\u{0056}', '\u{0057}', '\u{0058}',
    '\u{0059}', '\u{005a}', '\u{00b2}', '\u{00d4}', '\u{00d6}', '\u{00d2}', '\u{00d3}', '\u{00d5}',
    '\u{0030}', '\u{0031}', '\u{0032}', '\u{0033}', '\u{0034}', '\u{0035}', '\u{0036}', '\u{0037}',
    '\u{0038}', '\u{0039}', '\u{00b3}', '\u{00db}', '\u{00dc}', '\u{00d9}', '\u{00da}', '\u{009f}',
];

#[cfg(test)]
mod tests {
    use super::*;
    use TextInspectorEncoding as E;

    fn cells(values: &[Option<&str>]) -> Vec<Option<String>> {
        values.iter().map(|s| s.map(str::to_string)).collect()
    }

    fn decode(data: &[u8], encoding: TextInspectorEncoding) -> Vec<Option<String>> {
        decode_text(data, 0, encoding, false, 0)
    }

    #[test]
    fn ascii_marks_non_printable_as_none() {
        assert_eq!(
            decode(b"A\n\x80.", E::Ascii),
            cells(&[Some("A"), None, None, Some(".")])
        );
    }

    #[test]
    fn single_byte_encodings() {
        assert_eq!(decode(&[0xe9], E::Latin1), cells(&[Some("é")]));
        assert_eq!(decode(&[0x80], E::Windows1252), cells(&[Some("€")]));
        assert_eq!(decode(&[0xc0], E::Windows1251), cells(&[Some("А")]));
        assert_eq!(decode(&[0xa4], E::Iso8859_15), cells(&[Some("€")]));
        assert_eq!(
            decode(&[0xc1, 0x40], E::Ibm037),
            cells(&[Some("A"), Some(" ")])
        );
        // Latin-1 control characters (0x80..0x9F) aren't printable.
        assert_eq!(decode(&[0x85], E::Latin1), cells(&[None]));
    }

    #[test]
    fn single_byte_encodings_decode_every_byte() {
        let data: Vec<u8> = (0..=255).collect();
        for encoding in [E::Windows1250, E::Koi8R, E::Ibm866, E::Macintosh, E::Ibm037] {
            assert_eq!(decode(&data, encoding).len(), 256);
        }
    }

    #[test]
    fn char_encoder_reverses_single_byte_tables() {
        for encoding in [
            E::Ascii,
            E::Latin1,
            E::Windows1250,
            E::Windows1251,
            E::Windows1252,
            E::Windows1253,
            E::Windows1254,
            E::Windows1257,
            E::Iso8859_2,
            E::Iso8859_5,
            E::Iso8859_7,
            E::Iso8859_15,
            E::Koi8R,
            E::Ibm866,
            E::Macintosh,
            E::Ibm037,
        ] {
            let table = encoding.byte_table().unwrap();
            let encoder = CharEncoder::new(encoding, false);
            for c in table.iter().flatten() {
                let bytes = encoder.encode(*c).unwrap();
                assert_eq!(bytes.len(), 1);
                assert_eq!(table[usize::from(bytes[0])], Some(*c), "{encoding:?} {c:?}");
            }
        }
        assert_eq!(CharEncoder::new(E::Ascii, false).encode('é'), None);
    }

    #[test]
    fn char_encoder_unicode_byte_orders() {
        assert_eq!(
            CharEncoder::new(E::Utf8, true).encode('€').unwrap(),
            [0xe2, 0x82, 0xac]
        );
        assert_eq!(
            CharEncoder::new(E::Utf16, false).encode('€').unwrap(),
            [0xac, 0x20]
        );
        assert_eq!(
            CharEncoder::new(E::Utf16, true).encode('€').unwrap(),
            [0x20, 0xac]
        );
        assert_eq!(
            CharEncoder::new(E::Utf32, true).encode('€').unwrap(),
            [0, 0, 0x20, 0xac]
        );
    }

    #[test]
    fn utf8_multi_byte_characters() {
        // "a€b" = 61 E2 82 AC 62
        assert_eq!(
            decode("a€b".as_bytes(), E::Utf8),
            cells(&[Some("a"), Some("€"), Some(""), Some(""), Some("b")])
        );
        assert_eq!(decode(&[0xff, 0x41], E::Utf8), cells(&[None, Some("A")]));
    }

    #[test]
    fn utf8_character_started_before_the_range() {
        // The range starts at the second byte of "€" (E2 82 AC): its bytes are continuations.
        let data = "€b".as_bytes();
        assert_eq!(
            decode_text(data, 1, E::Utf8, false, 0),
            cells(&[Some(""), Some(""), Some("b")])
        );
        // Without the lead byte the continuation bytes are invalid.
        assert_eq!(decode(&data[1..], E::Utf8), cells(&[None, None, Some("b")]));
    }

    #[test]
    fn utf16_byte_orders() {
        let data = [0x41, 0x00, 0x42, 0x00];
        assert_eq!(
            decode_text(&data, 0, E::Utf16, false, 0),
            cells(&[Some("A"), Some(""), Some("B"), Some("")])
        );
        assert_eq!(
            decode_text(&data, 0, E::Utf16, true, 0),
            cells(&[Some("\u{4100}"), Some(""), Some("\u{4200}"), Some("")])
        );
    }

    #[test]
    fn utf16_surrogate_pair_split_by_the_range_start() {
        // U+1F600 in UTF-16 LE is 3D D8 00 DE; the range starts at the low surrogate.
        let data = [0x3d, 0xd8, 0x00, 0xde, 0x41, 0x00];
        assert_eq!(
            decode_text(&data, 2, E::Utf16, false, 0),
            cells(&[Some(""), Some(""), Some("A"), Some("")])
        );
        assert_eq!(
            decode_text(&data, 0, E::Utf16, false, 0),
            cells(&[
                Some("😀"),
                Some(""),
                Some(""),
                Some(""),
                Some("A"),
                Some("")
            ])
        );
    }

    #[test]
    fn utf16_phase_reads_text_at_odd_offsets() {
        // "AB" in UTF-16 LE starting at offset 1.
        let data = [0xff, 0x41, 0x00, 0x42, 0x00];
        assert_eq!(
            decode_text(&data, 0, E::Utf16, false, 1),
            cells(&[None, Some("A"), Some(""), Some("B"), Some("")])
        );
    }

    #[test]
    fn utf32_and_trailing_partial_unit() {
        assert_eq!(
            decode(&[0x41, 0x00, 0x00, 0x00, 0x42], E::Utf32),
            cells(&[Some("A"), Some(""), Some(""), Some(""), Some("")])
        );
        assert_eq!(
            decode_text(&[0, 0, 0, 0x41], 0, E::Utf32, true, 0),
            cells(&[Some("A"), Some(""), Some(""), Some("")])
        );
    }

    #[test]
    fn cells_match_the_range_length() {
        let data: Vec<u8> = (0..=255).collect();
        for encoding in [E::Ascii, E::Utf8, E::Utf16, E::Utf32, E::Windows1252] {
            assert_eq!(decode_text(&data, 3, encoding, false, 1).len(), 253);
        }
    }

    #[test]
    fn encoding_names_match_the_frontend() {
        let names = [
            "ascii",
            "latin1",
            "windows-1250",
            "windows-1251",
            "windows-1252",
            "windows-1253",
            "windows-1254",
            "windows-1257",
            "iso-8859-2",
            "iso-8859-5",
            "iso-8859-7",
            "iso-8859-15",
            "koi8-r",
            "ibm866",
            "macintosh",
            "ibm037",
            "utf-8",
            "utf-16",
            "utf-32",
        ];
        for name in names {
            let parsed: Result<TextInspectorEncoding, _> =
                serde_json::from_value(serde_json::json!(name));
            assert!(parsed.is_ok(), "{name}");
        }
    }
}
