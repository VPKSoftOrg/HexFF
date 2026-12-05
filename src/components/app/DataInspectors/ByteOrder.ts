import type { DataInPositionResult } from "../../../utilities/app/TauriWrappers";
import { CharacterMode } from "../../Types";

/**
 * A row of the data inspector: its label and the field of {@link DataInPositionResult} holding its value.
 */
export type DataInspectorRow = {
    label: string;
    key: keyof DataInPositionResult;
};

/** The data inspector's value types in display order, and whether their bytes have an order. */
const valueTypes = [
    { type: "u8", label: "u8", ordered: false },
    { type: "i8", label: "i8", ordered: false },
    { type: "u16", label: "u16", ordered: true },
    { type: "i16", label: "i16", ordered: true },
    { type: "u32", label: "u32", ordered: true },
    { type: "i32", label: "i32", ordered: true },
    { type: "u64", label: "u64", ordered: true },
    { type: "i64", label: "i64", ordered: true },
    { type: "u128", label: "u128", ordered: true },
    { type: "i128", label: "i128", ordered: true },
    { type: "f32", label: "f32", ordered: true },
    { type: "f64", label: "f64", ordered: true },
] as const;

/** The data inspector's character types in display order, and whether their bytes have an order. */
const charTypes = [
    { type: "ascii", label: "ASCII", ordered: false },
    { type: "utf8", label: "UTF-8", ordered: false },
    { type: "utf16", label: "UTF-16", ordered: true },
    { type: "utf32", label: "UTF-32", ordered: true },
] as const;

/**
 * Gets the data inspector rows for a byte order. Types with a byte order are labelled with it
 * (e.g. `u16 BE`); single-byte types, ASCII and UTF-8 have none and read the same in both orders.
 * @param bigEndian A value indicating whether to read multi-byte values in big-endian order.
 * @returns The rows in display order.
 */
const dataInspectorRows = (bigEndian: boolean): DataInspectorRow[] => {
    const order = bigEndian ? "be" : "le";
    const suffix = bigEndian ? " BE" : " LE";
    return [
        ...valueTypes.map(({ type, label, ordered }) => ({
            label: ordered ? label + suffix : label,
            key: `value_${order}_${type}` as const,
        })),
        ...charTypes.map(({ type, label, ordered }) => ({
            label: ordered ? label + suffix : label,
            key: `char_${order}_${type}` as const,
        })),
    ];
};

/**
 * Gets a value indicating whether a text encoding has a byte order. ASCII and UTF-8 don't, so the
 * byte order setting doesn't change how they decode.
 * @param mode The text encoding.
 * @returns `true` for UTF-16 and UTF-32; otherwise `false`.
 */
const encodingHasByteOrder = (mode: CharacterMode) => mode === CharacterMode.Utf16 || mode === CharacterMode.Utf32;

export { dataInspectorRows, encodingHasByteOrder };
