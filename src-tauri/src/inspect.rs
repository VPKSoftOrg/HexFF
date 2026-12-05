//! Interpretations of the bytes at the cursor for the data inspector.
//!
//! Every value is read in one byte order. A value that needs more bytes than are available
//! (for example a `u64` read three bytes before the end of the file), or whose bytes don't form a
//! valid value (an invalid date or character), is `None`.

use crate::text::{decode_utf16_char, decode_utf32_char, decode_utf8_char};
use serde::Serialize;

/// The number of bytes the data inspector needs at most (the size of a `u128` or a GUID).
pub const DATA_INSPECTOR_LENGTH: usize = 16;

/// One interpreted value: its text and the number of bytes it was read from.
#[derive(Debug, Serialize, PartialEq, Eq, Clone)]
pub struct InspectedValue {
    pub text: String,
    pub length: usize,
}

impl InspectedValue {
    fn new(text: impl Into<String>, length: usize) -> Self {
        Self {
            text: text.into(),
            length,
        }
    }
}

/// The bytes at a file position interpreted as different types in one byte order.
///
/// The field names are part of the contract with `DataInPosition` in `TauriWrappers.ts`.
#[derive(Debug, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataInPosition {
    pub binary: Option<InspectedValue>,
    pub octal: Option<InspectedValue>,
    pub u8: Option<InspectedValue>,
    pub i8: Option<InspectedValue>,
    pub u16: Option<InspectedValue>,
    pub i16: Option<InspectedValue>,
    pub u24: Option<InspectedValue>,
    pub i24: Option<InspectedValue>,
    pub u32: Option<InspectedValue>,
    pub i32: Option<InspectedValue>,
    pub u64: Option<InspectedValue>,
    pub i64: Option<InspectedValue>,
    pub u128: Option<InspectedValue>,
    pub i128: Option<InspectedValue>,
    pub uleb128: Option<InspectedValue>,
    pub sleb128: Option<InspectedValue>,
    pub f16: Option<InspectedValue>,
    pub bf16: Option<InspectedValue>,
    pub f32: Option<InspectedValue>,
    pub f64: Option<InspectedValue>,
    pub ascii: Option<InspectedValue>,
    pub utf8: Option<InspectedValue>,
    pub utf16: Option<InspectedValue>,
    pub utf32: Option<InspectedValue>,
    pub unix_time32: Option<InspectedValue>,
    pub unix_time64: Option<InspectedValue>,
    pub file_time: Option<InspectedValue>,
    pub dos_date_time: Option<InspectedValue>,
    pub guid: Option<InspectedValue>,
}

/// Takes the first `N` bytes of `data`, if there are that many.
fn take<const N: usize>(data: &[u8]) -> Option<[u8; N]> {
    data.get(..N)?.try_into().ok()
}

/// Reads the bytes at the start of `data` as different types in the given byte order.
pub fn inspect_data(data: &[u8], big_endian: bool) -> DataInPosition {
    macro_rules! read {
        ($type:ty) => {
            take::<{ std::mem::size_of::<$type>() }>(data).map(|b| {
                if big_endian {
                    <$type>::from_be_bytes(b)
                } else {
                    <$type>::from_le_bytes(b)
                }
            })
        };
    }
    macro_rules! number {
        ($type:ty) => {
            read!($type).map(|v| InspectedValue::new(v.to_string(), std::mem::size_of::<$type>()))
        };
    }

    let u16_value = read!(u16);
    let u24_value = read_u24(data, big_endian);
    let u32_value = read!(u32);
    let i32_value = read!(i32);
    let u64_value = read!(u64);
    let i64_value = read!(i64);

    DataInPosition {
        binary: data
            .first()
            .map(|b| InspectedValue::new(format!("{:04b} {:04b}", b >> 4, b & 0x0f), 1)),
        octal: data
            .first()
            .map(|b| InspectedValue::new(format!("{b:03o}"), 1)),
        u8: number!(u8),
        i8: number!(i8),
        u16: number!(u16),
        i16: number!(i16),
        u24: u24_value.map(|v| InspectedValue::new(v.to_string(), 3)),
        // Sign-extend the 24-bit value.
        i24: u24_value.map(|v| InspectedValue::new((((v << 8) as i32) >> 8).to_string(), 3)),
        u32: u32_value.map(|v| InspectedValue::new(v.to_string(), 4)),
        i32: i32_value.map(|v| InspectedValue::new(v.to_string(), 4)),
        u64: u64_value.map(|v| InspectedValue::new(v.to_string(), 8)),
        i64: i64_value.map(|v| InspectedValue::new(v.to_string(), 8)),
        u128: number!(u128),
        i128: number!(i128),
        uleb128: read_uleb128(data).map(|(v, n)| InspectedValue::new(v.to_string(), n)),
        sleb128: read_sleb128(data).map(|(v, n)| InspectedValue::new(v.to_string(), n)),
        f16: u16_value.map(|v| InspectedValue::new(format_float(f16_to_f32(v)), 2)),
        bf16: u16_value.map(|v| {
            let value = f32::from_bits(u32::from(v) << 16);
            InspectedValue::new(format_float(value), 2)
        }),
        f32: read!(f32).map(|v| InspectedValue::new(format_float(v), 4)),
        f64: read!(f64).map(|v| InspectedValue::new(format_float(v), 8)),
        ascii: data
            .first()
            .filter(|b| b.is_ascii())
            .map(|b| InspectedValue::new(escape_char(char::from(*b)), 1)),
        utf8: decode_utf8_char(data).map(|(c, n)| InspectedValue::new(escape_char(c), n)),
        utf16: decode_utf16_char(data, big_endian)
            .map(|(c, n)| InspectedValue::new(escape_char(c), n)),
        utf32: decode_utf32_char(data, big_endian).map(|c| InspectedValue::new(escape_char(c), 4)),
        unix_time32: i32_value
            .and_then(|v| format_utc(i64::from(v), None))
            .map(|t| InspectedValue::new(t, 4)),
        unix_time64: i64_value
            .and_then(|v| format_utc(v, None))
            .map(|t| InspectedValue::new(t, 8)),
        file_time: u64_value
            .and_then(format_file_time)
            .map(|t| InspectedValue::new(t, 8)),
        dos_date_time: u32_value
            .and_then(|_| format_dos_date_time(data, big_endian))
            .map(|t| InspectedValue::new(t, 4)),
        guid: take::<16>(data).map(|b| InspectedValue::new(format_guid(b, big_endian), 16)),
    }
}

/// Reads a 24-bit unsigned integer.
fn read_u24(data: &[u8], big_endian: bool) -> Option<u32> {
    let [a, b, c] = take::<3>(data)?;
    Some(if big_endian {
        u32::from_be_bytes([0, a, b, c])
    } else {
        u32::from_le_bytes([a, b, c, 0])
    })
}

/// The most bytes a LEB128 value can use; ten 7-bit groups hold 64 bits.
const MAX_LEB128_LENGTH: usize = 10;

/// Reads an unsigned LEB128 value that fits in a `u64`, and the number of bytes it used.
fn read_uleb128(data: &[u8]) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    for (index, byte) in data.iter().take(MAX_LEB128_LENGTH).enumerate() {
        let group = u64::from(byte & 0x7f);
        let shift = 7 * index as u32;
        // The tenth byte may only hold the 64th bit.
        if index == MAX_LEB128_LENGTH - 1 && group > 1 {
            return None;
        }
        value |= group << shift;
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

/// Reads a signed LEB128 value that fits in an `i64`, and the number of bytes it used.
fn read_sleb128(data: &[u8]) -> Option<(i64, usize)> {
    let mut value: i64 = 0;
    for (index, byte) in data.iter().take(MAX_LEB128_LENGTH).enumerate() {
        let shift = 7 * index as u32;
        value |= i64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            let used = shift + 7;
            // Sign-extend from the last group's sign bit.
            if used < 64 && byte & 0x40 != 0 {
                value |= -1i64 << used;
            }
            return Some((value, index + 1));
        }
    }
    None
}

/// Converts an IEEE 754 half-precision value to `f32`.
fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f32::from(bits & 0x03ff);
    match exponent {
        0 => sign * fraction * 2f32.powi(-24),
        0x1f if fraction == 0.0 => sign * f32::INFINITY,
        0x1f => f32::NAN,
        _ => sign * (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
    }
}

/// Formats a floating point number without an exponent unless it is very large or small. Each type
/// is formatted in its own precision, so `0.1f32` shows as `0.1`.
fn format_float<T>(value: T) -> String
where
    T: Copy + std::fmt::Display + std::fmt::LowerExp + Into<f64>,
{
    let magnitude = value.into().abs();
    if magnitude.is_finite() && magnitude != 0.0 && !(1e-5..1e15).contains(&magnitude) {
        format!("{value:e}")
    } else {
        value.to_string()
    }
}

/// The number of days from 0000-03-01 to 1970-01-01, used by the civil date conversion.
const DAYS_FROM_ERA_START_TO_UNIX_EPOCH: i64 = 719_468;

/// Converts days since 1970-01-01 to a (year, month, day) date in the proleptic Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + DAYS_FROM_ERA_START_TO_UNIX_EPOCH;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Formats seconds since 1970-01-01 UTC as `YYYY-MM-DD hh:mm:ss UTC`, with an optional
/// seven-digit fraction (100 ns units). Years outside 1..=9999 give `None`.
fn format_utc(seconds: i64, fraction: Option<u32>) -> Option<String> {
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    if !(1..=9999).contains(&year) {
        return None;
    }
    let (hour, minute, second) = (time / 3600, time % 3600 / 60, time % 60);
    let fraction = fraction.map_or(String::new(), |f| format!(".{f:07}"));
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}{fraction} UTC"
    ))
}

/// Seconds from 1601-01-01 (the Windows FILETIME epoch) to 1970-01-01.
const FILE_TIME_EPOCH_OFFSET: i64 = 11_644_473_600;

/// Formats a Windows FILETIME (100 ns intervals since 1601-01-01 UTC).
fn format_file_time(value: u64) -> Option<String> {
    let seconds = i64::try_from(value / 10_000_000).ok()? - FILE_TIME_EPOCH_OFFSET;
    format_utc(seconds, Some((value % 10_000_000) as u32))
}

/// Formats an MS-DOS date and time as stored in FAT and ZIP: the time (`u16`) followed by the
/// date (`u16`). The time has two-second precision and no time zone.
fn format_dos_date_time(data: &[u8], big_endian: bool) -> Option<String> {
    let word = |bytes: [u8; 2]| {
        if big_endian {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        }
    };
    let time = word(take::<2>(data)?);
    let date = word(take::<2>(data.get(2..)?)?);

    let (hour, minute, second) = (time >> 11, (time >> 5) & 0x3f, (time & 0x1f) * 2);
    let (year, month, day) = (1980 + (date >> 9), (date >> 5) & 0x0f, date & 0x1f);
    if hour > 23 || minute > 59 || second > 59 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    if u32::from(day) > days_in_month(year, month) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"
    ))
}

/// The number of days in a month of the Gregorian calendar.
fn days_in_month(year: u16, month: u16) -> u32 {
    match month {
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Formats a GUID. In little-endian order the first three groups are stored little-endian, as
/// Windows does; in big-endian order all bytes are in order, as RFC 9562 does.
fn format_guid(mut bytes: [u8; 16], big_endian: bool) -> String {
    if !big_endian {
        bytes[0..4].reverse();
        bytes[4..6].reverse();
        bytes[6..8].reverse();
    }
    let hex = |range: std::ops::Range<usize>| {
        bytes[range]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    format!(
        "{}-{}-{}-{}-{}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

/// Formats a character for the data inspector, escaping control characters (e.g. `\n`).
fn escape_char(c: char) -> String {
    if c.is_control() {
        c.escape_debug().to_string()
    } else {
        c.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: Option<InspectedValue>) -> Option<String> {
        value.map(|v| v.text)
    }

    #[test]
    fn numbers_in_both_byte_orders() {
        let bytes = [0x01, 0x02, 0x03, 0x04];
        let le = inspect_data(&bytes, false);
        let be = inspect_data(&bytes, true);

        assert_eq!(text(le.u8).as_deref(), Some("1"));
        assert_eq!(text(le.u16).as_deref(), Some("513"));
        assert_eq!(text(be.u16).as_deref(), Some("258"));
        assert_eq!(text(le.u24).as_deref(), Some("197121"));
        assert_eq!(text(be.u24).as_deref(), Some("66051"));
        assert_eq!(text(le.u32).as_deref(), Some("67305985"));
        assert_eq!(text(be.u32).as_deref(), Some("16909060"));
    }

    #[test]
    fn signed_numbers() {
        let data = inspect_data(&[0xff, 0xff, 0xff], false);

        assert_eq!(text(data.i8).as_deref(), Some("-1"));
        assert_eq!(text(data.i16).as_deref(), Some("-1"));
        assert_eq!(text(data.u16).as_deref(), Some("65535"));
        assert_eq!(text(data.i24).as_deref(), Some("-1"));
        assert_eq!(text(data.u24).as_deref(), Some("16777215"));
    }

    #[test]
    fn values_carry_their_length() {
        let data = inspect_data(&[0u8; 16], false);

        assert_eq!(data.u8.unwrap().length, 1);
        assert_eq!(data.u24.unwrap().length, 3);
        assert_eq!(data.f64.unwrap().length, 8);
        assert_eq!(data.guid.unwrap().length, 16);
    }

    #[test]
    fn values_needing_more_bytes_than_available_are_none() {
        let data = inspect_data(&[0x01, 0x02, 0x03], false);

        assert!(data.u16.is_some());
        assert!(data.u24.is_some());
        assert!(data.u32.is_none());
        assert!(data.u64.is_none());
        assert!(data.f32.is_none());
        assert!(data.u128.is_none());
        assert!(data.guid.is_none());
    }

    #[test]
    fn empty_data_has_no_values() {
        assert_eq!(inspect_data(&[], false), DataInPosition::default());
    }

    #[test]
    fn binary_and_octal() {
        let data = inspect_data(&[0x41], false);

        assert_eq!(text(data.binary).as_deref(), Some("0100 0001"));
        assert_eq!(text(data.octal).as_deref(), Some("101"));
    }

    #[test]
    fn floats_without_exponent_for_ordinary_values() {
        assert_eq!(
            text(inspect_data(&1.5f32.to_le_bytes(), false).f32).as_deref(),
            Some("1.5")
        );
        assert_eq!(
            text(inspect_data(&(-0.25f64).to_be_bytes(), true).f64).as_deref(),
            Some("-0.25")
        );
        assert_eq!(
            text(inspect_data(&1e300f64.to_le_bytes(), false).f64).as_deref(),
            Some("1e300")
        );
        assert_eq!(
            text(inspect_data(&0.1f32.to_le_bytes(), false).f32).as_deref(),
            Some("0.1")
        );
        assert_eq!(
            text(inspect_data(&f32::NAN.to_le_bytes(), false).f32).as_deref(),
            Some("NaN")
        );
    }

    #[test]
    fn half_and_brain_floats() {
        // 1.5 in half precision is 0x3E00; in bfloat16 it is 0x3FC0.
        assert_eq!(
            text(inspect_data(&[0x00, 0x3e], false).f16).as_deref(),
            Some("1.5")
        );
        assert_eq!(
            text(inspect_data(&[0x3f, 0xc0], true).bf16).as_deref(),
            Some("1.5")
        );
        // The smallest subnormal half and infinity.
        assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24));
        assert_eq!(f16_to_f32(0xfc00), f32::NEG_INFINITY);
    }

    #[test]
    fn leb128() {
        // 624485 = E5 8E 26; -123456 = C0 BB 78.
        let unsigned = inspect_data(&[0xe5, 0x8e, 0x26, 0xff], false);
        assert_eq!(unsigned.uleb128, Some(InspectedValue::new("624485", 3)));
        let signed = inspect_data(&[0xc0, 0xbb, 0x78], false);
        assert_eq!(signed.sleb128, Some(InspectedValue::new("-123456", 3)));
        assert_eq!(read_sleb128(&[0x7f]), Some((-1, 1)));

        // Unterminated and too long values have no value.
        assert_eq!(read_uleb128(&[0x80, 0x80]), None);
        assert_eq!(read_uleb128(&[0xff; 11]), None);
        assert_eq!(
            read_uleb128(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01]),
            Some((u64::MAX, 10))
        );
    }

    #[test]
    fn unix_times() {
        let data = inspect_data(&1_700_000_000i64.to_le_bytes(), false);
        assert_eq!(
            text(data.unix_time64).as_deref(),
            Some("2023-11-14 22:13:20 UTC")
        );
        assert_eq!(
            text(inspect_data(&(-1i32).to_be_bytes(), true).unix_time32).as_deref(),
            Some("1969-12-31 23:59:59 UTC")
        );
        assert_eq!(
            format_utc(951_782_400, None).as_deref(),
            Some("2000-02-29 00:00:00 UTC")
        );
        // Year 10000 and later are out of range.
        assert_eq!(format_utc(253_402_300_800, None), None);
    }

    #[test]
    fn file_time() {
        // 1970-01-01 00:00:00.5 UTC.
        let value = 116_444_736_005_000_000u64;
        assert_eq!(
            text(inspect_data(&value.to_le_bytes(), false).file_time).as_deref(),
            Some("1970-01-01 00:00:00.5000000 UTC")
        );
    }

    #[test]
    fn dos_date_time() {
        // 2024-03-15 13:45:30: time 0x6DAF, date 0x586F.
        let data = inspect_data(&[0xaf, 0x6d, 0x6f, 0x58], false);
        assert_eq!(
            text(data.dos_date_time).as_deref(),
            Some("2024-03-15 13:45:30")
        );
        // Month 0 isn't a date.
        assert_eq!(inspect_data(&[0, 0, 0, 0], false).dos_date_time, None);
        // 2023-02-29 doesn't exist: date (43 << 9) | (2 << 5) | 29.
        let date: u16 = (43 << 9) | (2 << 5) | 29;
        let mut bytes = vec![0, 0];
        bytes.extend_from_slice(&date.to_le_bytes());
        assert_eq!(inspect_data(&bytes, false).dos_date_time, None);
    }

    #[test]
    fn guid_in_both_byte_orders() {
        let bytes: Vec<u8> = (0..16).collect();

        assert_eq!(
            text(inspect_data(&bytes, false).guid).as_deref(),
            Some("03020100-0504-0706-0809-0a0b0c0d0e0f")
        );
        assert_eq!(
            text(inspect_data(&bytes, true).guid).as_deref(),
            Some("00010203-0405-0607-0809-0a0b0c0d0e0f")
        );
    }

    #[test]
    fn characters_at_position() {
        // "é" in UTF-8 is C3 A9.
        let data = inspect_data(&[0xc3, 0xa9], false);
        assert_eq!(data.ascii, None);
        assert_eq!(data.utf8, Some(InspectedValue::new("é", 2)));

        let le = inspect_data(&[0x41, 0x00, 0x00, 0x00], false);
        assert_eq!(text(le.ascii).as_deref(), Some("A"));
        assert_eq!(text(le.utf16).as_deref(), Some("A"));
        assert_eq!(text(le.utf32).as_deref(), Some("A"));
        let be = inspect_data(&[0x41, 0x00, 0x00, 0x00], true);
        assert_eq!(text(be.utf16).as_deref(), Some("\u{4100}"));
        assert_eq!(be.utf32, None);

        // U+1F600 in UTF-16 LE is a surrogate pair of four bytes.
        let pair = inspect_data(&[0x3d, 0xd8, 0x00, 0xde], false);
        assert_eq!(pair.utf16, Some(InspectedValue::new("😀", 4)));
    }

    #[test]
    fn control_characters_are_escaped() {
        assert_eq!(
            text(inspect_data(b"\n", false).ascii).as_deref(),
            Some("\\n")
        );
    }

    /// The field names are part of the contract with `DataInPosition` in `TauriWrappers.ts`.
    #[test]
    fn serialized_field_names_match_the_frontend() {
        let value = serde_json::to_value(inspect_data(&[0x41; 16], false)).unwrap();
        let object = value.as_object().unwrap();
        for key in [
            "binary",
            "uleb128",
            "f16",
            "bf16",
            "unixTime32",
            "unixTime64",
            "fileTime",
            "dosDateTime",
            "guid",
        ] {
            assert!(object.contains_key(key), "missing {key}");
        }
        assert_eq!(
            object["u8"],
            serde_json::json!({ "text": "65", "length": 1 })
        );
        assert_eq!(object.len(), 29);
    }
}
