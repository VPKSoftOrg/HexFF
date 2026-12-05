import { describe, expect, it } from "vitest";
import { CharacterMode } from "../../Types";
import { dataInspectorRows, encodingHasByteOrder } from "./ByteOrder";

describe("dataInspectorRows", () => {
    it("reads little-endian fields and labels ordered types LE", () => {
        const rows = dataInspectorRows(false);

        expect(rows.find(r => r.label === "u16 LE")?.key).toBe("value_le_u16");
        expect(rows.find(r => r.label === "UTF-16 LE")?.key).toBe("char_le_utf16");
        expect(rows.every(r => r.key.includes("_le_"))).toBe(true);
    });

    it("reads big-endian fields and labels ordered types BE", () => {
        const rows = dataInspectorRows(true);

        expect(rows.find(r => r.label === "f64 BE")?.key).toBe("value_be_f64");
        expect(rows.find(r => r.label === "UTF-32 BE")?.key).toBe("char_be_utf32");
        expect(rows.every(r => r.key.includes("_be_"))).toBe(true);
    });

    it("gives types without a byte order no suffix", () => {
        const labels = dataInspectorRows(true).map(r => r.label);

        expect(labels).toContain("u8");
        expect(labels).toContain("i8");
        expect(labels).toContain("ASCII");
        expect(labels).toContain("UTF-8");
    });

    it("lists the same types in the same order for both byte orders", () => {
        const strip = (label: string) => label.replace(/ (LE|BE)$/, "");

        expect(dataInspectorRows(true).map(r => strip(r.label))).toEqual(
            dataInspectorRows(false).map(r => strip(r.label))
        );
        expect(dataInspectorRows(false)).toHaveLength(16);
    });
});

describe("encodingHasByteOrder", () => {
    it("is true only for UTF-16 and UTF-32", () => {
        expect(encodingHasByteOrder(CharacterMode.Ascii)).toBe(false);
        expect(encodingHasByteOrder(CharacterMode.Utf8)).toBe(false);
        expect(encodingHasByteOrder(CharacterMode.Utf16)).toBe(true);
        expect(encodingHasByteOrder(CharacterMode.Utf32)).toBe(true);
    });
});
