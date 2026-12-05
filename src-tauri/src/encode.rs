//! Encoding of values typed in the data inspector into bytes, the reverse of [`crate::inspect`].
//!
//! Every multi-byte value is written in one byte order. Text that isn't a valid value of the type is
//! refused with an [`EncodeError`], which the frontend shows as a localized message.

use serde::{Deserialize, Serialize};

/// The data inspector types that can be edited. The names match `DATA_TYPES` in `TauriWrappers.ts`.
#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EditableType {
    Binary,
    Octal,
    U8,
    I8,
    U16,
    I16,
    U24,
    I24,
    U32,
    I32,
    U64,
    I64,
    U128,
    I128,
    Uleb128,
    Sleb128,
    F16,
    Bf16,
    F32,
    F64,
    Ascii,
    Utf8,
    Utf16,
    Utf32,
    Guid,
}

/// Why a text couldn't be encoded. Part of the contract with `EncodeError` in `TauriWrappers.ts`.
#[derive(Debug, Serialize, PartialEq, Eq, Clone)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EncodeError {
    /// Nothing was typed.
    Empty,
    /// The text isn't an integer (decimal, or with a `0x`, `0o` or `0b` prefix).
    InvalidNumber,
    /// The integer doesn't fit in the type.
    OutOfRange { min: String, max: String },
    /// The text isn't a floating point number.
    InvalidFloat,
    /// The number is too large for the floating point type.
    FloatOutOfRange,
    /// The text isn't one binary byte (up to eight digits 0 and 1).
    InvalidBinary,
    /// The text isn't one octal byte (0 to 377).
    InvalidOctal,
    /// The text isn't one character or one escape such as `\n` or `\u{1F600}`.
    OneCharacter,
    /// The character isn't an ASCII character.
    NotAscii,
    /// The text isn't a GUID.
    InvalidGuid,
}

/// The result of encoding a value, as sent to the frontend.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum EncodedValue {
    Encoded { bytes: Vec<u8> },
    Invalid { reason: EncodeError },
}

impl From<Result<Vec<u8>, EncodeError>> for EncodedValue {
    fn from(result: Result<Vec<u8>, EncodeError>) -> Self {
        match result {
            Ok(bytes) => Self::Encoded { bytes },
            Err(reason) => Self::Invalid { reason },
        }
    }
}

/// Encodes `text` as a value of `data_type` in the given byte order.
pub fn encode_value(
    data_type: EditableType,
    text: &str,
    big_endian: bool,
) -> Result<Vec<u8>, EncodeError> {
    use EditableType::*;

    // Characters keep their spaces; other values ignore surrounding whitespace.
    let trimmed = text.trim();
    if text.is_empty() || (trimmed.is_empty() && !matches!(data_type, Ascii | Utf8 | Utf16 | Utf32))
    {
        return Err(EncodeError::Empty);
    }

    match data_type {
        Binary => encode_radix_byte(trimmed, 2, &["0b", "0B"], EncodeError::InvalidBinary),
        Octal => encode_radix_byte(trimmed, 8, &["0o", "0O"], EncodeError::InvalidOctal),
        U8 => encode_integer(trimmed, 8, false, big_endian),
        I8 => encode_integer(trimmed, 8, true, big_endian),
        U16 => encode_integer(trimmed, 16, false, big_endian),
        I16 => encode_integer(trimmed, 16, true, big_endian),
        U24 => encode_integer(trimmed, 24, false, big_endian),
        I24 => encode_integer(trimmed, 24, true, big_endian),
        U32 => encode_integer(trimmed, 32, false, big_endian),
        I32 => encode_integer(trimmed, 32, true, big_endian),
        U64 => encode_integer(trimmed, 64, false, big_endian),
        I64 => encode_integer(trimmed, 64, true, big_endian),
        U128 => encode_integer(trimmed, 128, false, big_endian),
        I128 => encode_integer(trimmed, 128, true, big_endian),
        Uleb128 => Ok(write_uleb128(parse_integer(trimmed, 64, false)?.1 as u64)),
        Sleb128 => {
            let value = parse_integer(trimmed, 64, true)?;
            Ok(write_sleb128(twos_complement(value) as i64))
        }
        F16 => encode_small_float(trimmed, 5, 10, big_endian),
        Bf16 => encode_small_float(trimmed, 8, 7, big_endian),
        F32 => {
            let value = parse_float(trimmed)?;
            let single = value as f32;
            if single.is_infinite() && value.is_finite() {
                return Err(EncodeError::FloatOutOfRange);
            }
            Ok(ordered(single.to_le_bytes(), big_endian))
        }
        F64 => Ok(ordered(parse_float(trimmed)?.to_le_bytes(), big_endian)),
        Ascii => {
            let c = parse_char(text)?;
            if !c.is_ascii() {
                return Err(EncodeError::NotAscii);
            }
            Ok(vec![c as u8])
        }
        Utf8 => Ok(parse_char(text)?.to_string().into_bytes()),
        Utf16 => {
            let mut units = [0u16; 2];
            let units = parse_char(text)?.encode_utf16(&mut units);
            Ok(units
                .iter()
                .flat_map(|unit| ordered(unit.to_le_bytes(), big_endian))
                .collect())
        }
        Utf32 => Ok(ordered(
            (parse_char(text)? as u32).to_le_bytes(),
            big_endian,
        )),
        Guid => encode_guid(trimmed, big_endian),
    }
}

/// Puts little-endian bytes into the requested byte order.
fn ordered<const N: usize>(mut bytes: [u8; N], big_endian: bool) -> Vec<u8> {
    if big_endian {
        bytes.reverse();
    }
    bytes.to_vec()
}

/// An integer as its sign (`true` when negative) and magnitude.
type SignedMagnitude = (bool, u128);

/// Parses an integer that fits in a type with `bits` bits: decimal, or hexadecimal, octal or binary
/// with a `0x`, `0o` or `0b` prefix. A leading `-` or `+` sign and `_` digit separators are allowed.
fn parse_integer(text: &str, bits: u32, signed: bool) -> Result<SignedMagnitude, EncodeError> {
    let (negative, rest) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let lower = rest.to_ascii_lowercase();
    let (radix, digits) = if let Some(d) = lower.strip_prefix("0x") {
        (16, d)
    } else if let Some(d) = lower.strip_prefix("0o") {
        (8, d)
    } else if let Some(d) = lower.strip_prefix("0b") {
        (2, d)
    } else {
        (10, lower.as_str())
    };
    let digits = digits.replace('_', "");
    // `from_str_radix` would accept another sign after the prefix.
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return Err(EncodeError::InvalidNumber);
    }

    let (min, max) = integer_range(bits, signed);
    let out_of_range = || EncodeError::OutOfRange {
        min: min.to_string(),
        max: max.to_string(),
    };
    // Only valid digits are left, so a parse error means the value is too large even for a u128.
    let magnitude = u128::from_str_radix(&digits, radix).map_err(|_| out_of_range())?;
    let negative = negative && magnitude != 0;
    let fits = if negative {
        // The magnitude of the smallest signed value is one more than the largest.
        signed && magnitude <= max + 1
    } else {
        magnitude <= max
    };
    if fits {
        Ok((negative, magnitude))
    } else {
        Err(out_of_range())
    }
}

/// The smallest and largest values of an integer type with `bits` bits.
fn integer_range(bits: u32, signed: bool) -> (i128, u128) {
    if signed {
        let max = (1u128 << (bits - 1)) - 1;
        (-(max as i128) - 1, max)
    } else {
        (0, u128::MAX >> (128 - bits))
    }
}

/// The two's complement bits of a value in 128 bits.
fn twos_complement((negative, magnitude): SignedMagnitude) -> u128 {
    if negative {
        magnitude.wrapping_neg()
    } else {
        magnitude
    }
}

/// Encodes an integer type of `bits` bits.
fn encode_integer(
    text: &str,
    bits: u32,
    signed: bool,
    big_endian: bool,
) -> Result<Vec<u8>, EncodeError> {
    let value = parse_integer(text, bits, signed)?;
    let length = bits as usize / 8;
    let mut bytes = twos_complement(value).to_le_bytes()[..length].to_vec();
    if big_endian {
        bytes.reverse();
    }
    Ok(bytes)
}

/// Encodes one byte written in base 2 or 8, as the binary and octal rows show it. Spaces and `_`
/// between digits are allowed (the binary row shows `0100 0001`).
fn encode_radix_byte(
    text: &str,
    radix: u32,
    prefixes: &[&str],
    error: EncodeError,
) -> Result<Vec<u8>, EncodeError> {
    let digits = prefixes
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text);
    let digits: String = digits.chars().filter(|c| *c != ' ' && *c != '_').collect();
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return Err(error);
    }
    match u32::from_str_radix(&digits, radix) {
        Ok(value) if value <= 0xff => Ok(vec![value as u8]),
        _ => Err(error),
    }
}

/// Parses a floating point number such as `1.5`, `-2e-3`, `inf` or `NaN`.
fn parse_float(text: &str) -> Result<f64, EncodeError> {
    let value: f64 = text.parse().map_err(|_| EncodeError::InvalidFloat)?;
    // A finite number with too large an exponent parses as infinity.
    if value.is_infinite() && !text.to_ascii_lowercase().contains("inf") {
        return Err(EncodeError::FloatOutOfRange);
    }
    Ok(value)
}

/// Encodes a 16-bit floating point type: IEEE 754 half precision (5 exponent and 10 fraction bits)
/// or bfloat16 (8 and 7).
fn encode_small_float(
    text: &str,
    exponent_bits: u32,
    fraction_bits: u32,
    big_endian: bool,
) -> Result<Vec<u8>, EncodeError> {
    let value = parse_float(text)?;
    let bits = f64_to_small_float(value, exponent_bits, fraction_bits);
    let infinity = ((1u16 << exponent_bits) - 1) << fraction_bits;
    if bits & 0x7fff == infinity && value.is_finite() {
        return Err(EncodeError::FloatOutOfRange);
    }
    Ok(ordered(bits.to_le_bytes(), big_endian))
}

/// Rounds an `f64` to the nearest value (ties to even) of a 16-bit floating point format with a sign
/// bit, `exponent_bits` exponent bits and `fraction_bits` fraction bits. Too large values become
/// infinity, too small ones zero.
fn f64_to_small_float(value: f64, exponent_bits: u32, fraction_bits: u32) -> u16 {
    let sign: u16 = if value.is_sign_negative() { 0x8000 } else { 0 };
    let all_ones = (1u16 << exponent_bits) - 1;
    let infinity = all_ones << fraction_bits;
    if value.is_nan() {
        // A quiet NaN.
        return infinity | (1 << (fraction_bits - 1));
    }
    if value.is_infinite() {
        return sign | infinity;
    }
    if value == 0.0 {
        return sign;
    }

    let bits = value.to_bits();
    let bias = i32::from(all_ones >> 1);
    let raw_exponent = ((bits >> 52) & 0x7ff) as i32;
    if raw_exponent == 0 {
        // An f64 subnormal is far below the smallest 16-bit value.
        return sign;
    }
    let exponent = raw_exponent - 1023;
    if exponent > bias {
        return sign | infinity;
    }
    // The significand with its implicit leading bit.
    let significand = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    let min_exponent = 1 - bias;
    let shift = (52 - fraction_bits) as i32 + (min_exponent - exponent).max(0);
    if shift > 53 {
        return sign;
    }
    let shift = shift as u32;
    let mut rounded = significand >> shift;
    let remainder = significand & ((1u64 << shift) - 1);
    let half = 1u64 << (shift - 1);
    if remainder > half || (remainder == half && rounded & 1 == 1) {
        rounded += 1;
    }
    // A carry out of the fraction moves into the exponent, up to infinity.
    let magnitude = if exponent < min_exponent {
        rounded
    } else {
        (((exponent + bias) as u64) << fraction_bits) + rounded - (1u64 << fraction_bits)
    };
    sign | magnitude.min(u64::from(infinity)) as u16
}

/// Writes an unsigned LEB128 value.
fn write_uleb128(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let group = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            bytes.push(group);
            return bytes;
        }
        bytes.push(group | 0x80);
    }
}

/// Writes a signed LEB128 value.
fn write_sleb128(mut value: i64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let group = (value & 0x7f) as u8;
        value >>= 7;
        // Done when the rest is only sign bits and the group's sign bit agrees.
        if (value == 0 && group & 0x40 == 0) || (value == -1 && group & 0x40 != 0) {
            bytes.push(group);
            return bytes;
        }
        bytes.push(group | 0x80);
    }
}

/// Parses one character, or one escape as the data inspector shows control characters: `\n`, `\r`,
/// `\t`, `\0`, `\\`, `\'`, `\"` or `\u{…}`. A lone `\` is the backslash itself.
fn parse_char(text: &str) -> Result<char, EncodeError> {
    let mut chars = text.chars();
    let first = chars.next().ok_or(EncodeError::Empty)?;
    let rest = chars.as_str();
    if rest.is_empty() {
        return Ok(first);
    }
    if first != '\\' {
        return Err(EncodeError::OneCharacter);
    }
    match rest {
        "n" => Ok('\n'),
        "r" => Ok('\r'),
        "t" => Ok('\t'),
        "0" => Ok('\0'),
        "\\" => Ok('\\'),
        "'" => Ok('\''),
        "\"" => Ok('"'),
        _ => rest
            .strip_prefix("u{")
            .and_then(|r| r.strip_suffix('}'))
            .filter(|hex| (1..=6).contains(&hex.len()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .and_then(char::from_u32)
            .ok_or(EncodeError::OneCharacter),
    }
}

/// Encodes a GUID written as `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`, optionally in braces, or as 32
/// hex digits. In little-endian order the first three groups are stored little-endian, as Windows does
/// (see `format_guid` in `inspect.rs`).
fn encode_guid(text: &str, big_endian: bool) -> Result<Vec<u8>, EncodeError> {
    let inner = text
        .strip_prefix('{')
        .and_then(|t| t.strip_suffix('}'))
        .unwrap_or(text);
    let hex: String = if inner.len() == 36 {
        let groups: Vec<&str> = inner.split('-').collect();
        let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        if lengths != [8, 4, 4, 4, 12] {
            return Err(EncodeError::InvalidGuid);
        }
        groups.concat()
    } else {
        inner.to_string()
    };
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(EncodeError::InvalidGuid);
    }
    let mut bytes: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16))
        .collect::<Result<_, _>>()
        .map_err(|_| EncodeError::InvalidGuid)?;
    if !big_endian {
        bytes[0..4].reverse();
        bytes[4..6].reverse();
        bytes[6..8].reverse();
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspect::inspect_data;
    use EditableType::*;

    fn encode(data_type: EditableType, text: &str) -> Result<Vec<u8>, EncodeError> {
        encode_value(data_type, text, false)
    }

    fn out_of_range(min: &str, max: &str) -> EncodeError {
        EncodeError::OutOfRange {
            min: min.to_string(),
            max: max.to_string(),
        }
    }

    #[test]
    fn integers_in_both_byte_orders() {
        assert_eq!(encode(U16, "258"), Ok(vec![0x02, 0x01]));
        assert_eq!(encode_value(U16, "258", true), Ok(vec![0x01, 0x02]));
        assert_eq!(encode(U24, "66051"), Ok(vec![0x03, 0x02, 0x01]));
        assert_eq!(encode_value(U24, "66051", true), Ok(vec![0x01, 0x02, 0x03]));
        assert_eq!(encode(U32, " 16909060 "), Ok(vec![0x04, 0x03, 0x02, 0x01]));
        assert_eq!(encode(U128, "1").unwrap().len(), 16);
    }

    #[test]
    fn negative_numbers() {
        assert_eq!(encode(I8, "-1"), Ok(vec![0xff]));
        assert_eq!(encode(I8, "-128"), Ok(vec![0x80]));
        assert_eq!(encode(I16, "-2"), Ok(vec![0xfe, 0xff]));
        assert_eq!(encode(I24, "-1"), Ok(vec![0xff, 0xff, 0xff]));
        assert_eq!(
            encode_value(I32, "-2", true),
            Ok(vec![0xff, 0xff, 0xff, 0xfe])
        );
        assert_eq!(
            encode(I128, &i128::MIN.to_string()),
            Ok(i128::MIN.to_le_bytes().to_vec())
        );
        // Minus zero is zero, also for unsigned types.
        assert_eq!(encode(U8, "-0"), Ok(vec![0]));
    }

    #[test]
    fn ranges_are_checked() {
        assert_eq!(encode(U8, "255"), Ok(vec![0xff]));
        assert_eq!(encode(U8, "256"), Err(out_of_range("0", "255")));
        assert_eq!(encode(U8, "-1"), Err(out_of_range("0", "255")));
        assert_eq!(encode(I8, "128"), Err(out_of_range("-128", "127")));
        assert_eq!(encode(I8, "-129"), Err(out_of_range("-128", "127")));
        assert_eq!(encode(U24, "16777216"), Err(out_of_range("0", "16777215")));
        assert_eq!(
            encode(I24, "-8388609"),
            Err(out_of_range("-8388608", "8388607"))
        );
        assert_eq!(
            encode(U128, "340282366920938463463374607431768211456"),
            Err(out_of_range("0", "340282366920938463463374607431768211455"))
        );
        assert_eq!(
            encode(U64, "99999999999999999999999999999999999999999999"),
            Err(out_of_range("0", "18446744073709551615"))
        );
    }

    #[test]
    fn hex_octal_and_binary_input() {
        assert_eq!(encode(U16, "0x1234"), Ok(vec![0x34, 0x12]));
        assert_eq!(encode(U16, "0XABcd"), Ok(vec![0xcd, 0xab]));
        assert_eq!(encode(I16, "-0x10"), Ok(vec![0xf0, 0xff]));
        assert_eq!(encode(U8, "0o17"), Ok(vec![15]));
        assert_eq!(encode(U8, "0b1010"), Ok(vec![10]));
        assert_eq!(
            encode(U32, "1_000_000"),
            Ok(1_000_000u32.to_le_bytes().to_vec())
        );
        // Hex input is a value, not a bit pattern: 0xFF doesn't fit in an i8.
        assert_eq!(encode(I8, "0xff"), Err(out_of_range("-128", "127")));
    }

    #[test]
    fn invalid_numbers() {
        for text in ["abc", "0x", "1.5", "--1", "0x-1", "+", "12a", "0xg"] {
            assert_eq!(encode(U32, text), Err(EncodeError::InvalidNumber), "{text}");
        }
        assert_eq!(encode(U32, "   "), Err(EncodeError::Empty));
        assert_eq!(encode(U32, ""), Err(EncodeError::Empty));
    }

    #[test]
    fn binary_and_octal_bytes() {
        assert_eq!(encode(Binary, "0100 0001"), Ok(vec![0x41]));
        assert_eq!(encode(Binary, "0b101"), Ok(vec![5]));
        assert_eq!(
            encode(Binary, "1 0000 0000"),
            Err(EncodeError::InvalidBinary)
        );
        assert_eq!(encode(Binary, "012"), Err(EncodeError::InvalidBinary));
        assert_eq!(encode(Octal, "101"), Ok(vec![0x41]));
        assert_eq!(encode(Octal, "377"), Ok(vec![0xff]));
        assert_eq!(encode(Octal, "400"), Err(EncodeError::InvalidOctal));
        assert_eq!(encode(Octal, "8"), Err(EncodeError::InvalidOctal));
    }

    #[test]
    fn leb128() {
        assert_eq!(encode(Uleb128, "624485"), Ok(vec![0xe5, 0x8e, 0x26]));
        assert_eq!(encode(Uleb128, "0"), Ok(vec![0]));
        assert_eq!(encode(Uleb128, &u64::MAX.to_string()).unwrap().len(), 10);
        assert_eq!(
            encode(Uleb128, "-1"),
            Err(out_of_range("0", "18446744073709551615"))
        );
        assert_eq!(encode(Sleb128, "-123456"), Ok(vec![0xc0, 0xbb, 0x78]));
        assert_eq!(encode(Sleb128, "-1"), Ok(vec![0x7f]));
        assert_eq!(encode(Sleb128, "63"), Ok(vec![0x3f]));
        assert_eq!(encode(Sleb128, "64"), Ok(vec![0xc0, 0x00]));
        for value in [i64::MIN, i64::MAX, -64, -65, 0] {
            let bytes = encode(Sleb128, &value.to_string()).unwrap();
            let inspected = inspect_data(&bytes, false).sleb128.unwrap();
            assert_eq!(inspected.text, value.to_string());
            assert_eq!(inspected.length, bytes.len());
        }
    }

    #[test]
    fn float_parsing() {
        assert_eq!(encode(F32, "1.5"), Ok(1.5f32.to_le_bytes().to_vec()));
        assert_eq!(
            encode_value(F64, "-0.25", true),
            Ok((-0.25f64).to_be_bytes().to_vec())
        );
        assert_eq!(encode(F64, "1e300"), Ok(1e300f64.to_le_bytes().to_vec()));
        assert_eq!(
            encode(F32, "-inf"),
            Ok(f32::NEG_INFINITY.to_le_bytes().to_vec())
        );
        assert!(f32::from_le_bytes(encode(F32, "NaN").unwrap().try_into().unwrap()).is_nan());
        assert_eq!(encode(F32, "1e39"), Err(EncodeError::FloatOutOfRange));
        assert_eq!(encode(F64, "1e400"), Err(EncodeError::FloatOutOfRange));
        assert_eq!(encode(F32, "1,5"), Err(EncodeError::InvalidFloat));
        assert_eq!(encode(F64, "0x10"), Err(EncodeError::InvalidFloat));
    }

    #[test]
    fn half_and_brain_floats() {
        assert_eq!(encode(F16, "1.5"), Ok(vec![0x00, 0x3e]));
        assert_eq!(encode_value(Bf16, "1.5", true), Ok(vec![0x3f, 0xc0]));
        assert_eq!(encode(F16, "65504"), Ok(vec![0xff, 0x7b]));
        // 65520 rounds up to infinity.
        assert_eq!(encode(F16, "65520"), Err(EncodeError::FloatOutOfRange));
        assert_eq!(encode(F16, "-inf"), Ok(vec![0x00, 0xfc]));
        // The smallest subnormal half, and a value rounding to it.
        assert_eq!(encode(F16, "5.960464477539063e-8"), Ok(vec![0x01, 0x00]));
        assert_eq!(encode(F16, "1e-10"), Ok(vec![0x00, 0x00]));
        assert_eq!(encode(F16, "-0"), Ok(vec![0x00, 0x80]));
        // Ties round to even: 1 + 2^-11 is halfway between 1 and the next half.
        assert_eq!(encode(F16, "1.00048828125"), Ok(vec![0x00, 0x3c]));
        assert_eq!(f64_to_small_float(f64::NAN, 5, 10) & 0x7c00, 0x7c00);
        // Every finite half round-trips through its displayed text.
        for bits in 0..=0xffffu16 {
            let data = inspect_data(&bits.to_le_bytes(), false);
            let text = data.f16.unwrap().text;
            if (bits & 0x7c00) != 0x7c00 {
                assert_eq!(
                    encode(F16, &text),
                    Ok(bits.to_le_bytes().to_vec()),
                    "{bits:#06x}"
                );
            }
            let text = data.bf16.unwrap().text;
            if (bits & 0x7f80) != 0x7f80 {
                assert_eq!(
                    encode(Bf16, &text),
                    Ok(bits.to_le_bytes().to_vec()),
                    "{bits:#06x}"
                );
            }
        }
    }

    #[test]
    fn characters() {
        assert_eq!(encode(Ascii, "A"), Ok(vec![0x41]));
        assert_eq!(encode(Ascii, " "), Ok(vec![0x20]));
        assert_eq!(encode(Ascii, "\\n"), Ok(vec![0x0a]));
        assert_eq!(encode(Ascii, "\\"), Ok(vec![b'\\']));
        assert_eq!(encode(Ascii, "\\u{1b}"), Ok(vec![0x1b]));
        assert_eq!(encode(Ascii, "é"), Err(EncodeError::NotAscii));
        assert_eq!(encode(Ascii, "AB"), Err(EncodeError::OneCharacter));
        assert_eq!(encode(Ascii, "\\q"), Err(EncodeError::OneCharacter));
        assert_eq!(encode(Utf8, "é"), Ok(vec![0xc3, 0xa9]));
        assert_eq!(encode(Utf16, "A"), Ok(vec![0x41, 0x00]));
        assert_eq!(encode_value(Utf16, "A", true), Ok(vec![0x00, 0x41]));
        assert_eq!(encode(Utf16, "😀"), Ok(vec![0x3d, 0xd8, 0x00, 0xde]));
        assert_eq!(encode(Utf32, "A"), Ok(vec![0x41, 0, 0, 0]));
        assert_eq!(
            encode_value(Utf32, "\\u{1F600}", true),
            Ok(vec![0, 0x01, 0xf6, 0x00])
        );
        assert_eq!(encode(Utf32, "\\u{D800}"), Err(EncodeError::OneCharacter));
    }

    #[test]
    fn guids_in_both_byte_orders() {
        let bytes: Vec<u8> = (0..16).collect();
        assert_eq!(
            encode(Guid, "03020100-0504-0706-0809-0a0b0c0d0e0f"),
            Ok(bytes.clone())
        );
        assert_eq!(
            encode_value(Guid, "{00010203-0405-0607-0809-0A0B0C0D0E0F}", true),
            Ok(bytes.clone())
        );
        assert_eq!(
            encode_value(Guid, "000102030405060708090a0b0c0d0e0f", true),
            Ok(bytes)
        );
        assert_eq!(
            encode(Guid, "0001020-30405-0607-0809-0a0b0c0d0e0f"),
            Err(EncodeError::InvalidGuid)
        );
        assert_eq!(
            encode(Guid, "xx010203-0405-0607-0809-0a0b0c0d0e0f"),
            Err(EncodeError::InvalidGuid)
        );
        assert_eq!(encode(Guid, "0001"), Err(EncodeError::InvalidGuid));
    }

    #[test]
    fn encoded_values_read_back_as_typed() {
        for big_endian in [false, true] {
            for (data_type, text) in [
                (U32, "4000000000"),
                (I64, "-5"),
                (F32, "0.1"),
                (F64, "-2.5"),
                (Utf8, "€"),
                (Guid, "00112233-4455-6677-8899-aabbccddeeff"),
            ] {
                let bytes = encode_value(data_type, text, big_endian).unwrap();
                let data = serde_json::to_value(inspect_data(&bytes, big_endian)).unwrap();
                let name = serde_json::to_value(data_type).unwrap();
                assert_eq!(data[name.as_str().unwrap()]["text"], text, "{data_type:?}");
            }
        }
    }

    /// The names and shapes are part of the contract with `TauriWrappers.ts`.
    #[test]
    fn serialized_shapes_match_the_frontend() {
        let types: Vec<EditableType> = serde_json::from_value(serde_json::json!([
            "binary", "u8", "i128", "uleb128", "sleb128", "f16", "bf16", "utf16", "guid"
        ]))
        .unwrap();
        assert_eq!(types.len(), 9);
        assert_eq!(
            serde_json::to_value(EncodedValue::from(encode(U8, "1"))).unwrap(),
            serde_json::json!({ "status": "encoded", "bytes": [1] })
        );
        assert_eq!(
            serde_json::to_value(EncodedValue::from(encode(U8, "300"))).unwrap(),
            serde_json::json!({
                "status": "invalid",
                "reason": { "kind": "outOfRange", "min": "0", "max": "255" }
            })
        );
        assert_eq!(
            serde_json::to_value(EncodedValue::from(encode(F32, "x"))).unwrap(),
            serde_json::json!({ "status": "invalid", "reason": { "kind": "invalidFloat" } })
        );
    }
}
