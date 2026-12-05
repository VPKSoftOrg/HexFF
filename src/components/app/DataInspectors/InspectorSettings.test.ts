import { describe, expect, it } from "vitest";
import type { LocalizationNames } from "../../../localization/Localization";
import type { Settings } from "../../../utilities/app/Settings";
import { DATA_TYPES, EDITABLE_DATA_TYPES } from "../../../utilities/app/TauriWrappers";
import {
    DEFAULT_HIDDEN_DATA_TYPES,
    dataInspectorRows,
    dataTypeGroups,
    encodeErrorMessage,
    encodingUnit,
    type InspectorSettings,
    inspectorSettingsFrom,
    isEditableDataType,
    isOrderedDataType,
    SEARCH_DATA_TYPES,
    TEXT_ENCODINGS,
    textPhase,
    withInspectorSettings,
} from "./InspectorSettings";

const translate = (name: LocalizationNames) => `[${name}]`;

const baseSettings: Settings = {
    locale: "en",
    save_window_state: false,
    dark_mode: false,
    error: false,
    error_message: "",
};

const inspector = (changes: Partial<InspectorSettings> = {}): InspectorSettings => ({
    bigEndian: false,
    textEncoding: "ascii",
    alignToCursor: false,
    hiddenDataTypes: [],
    ...changes,
});

describe("dataInspectorRows", () => {
    it("labels types with a byte order LE or BE", () => {
        const le = dataInspectorRows(false, [], translate);
        const be = dataInspectorRows(true, [], translate);

        expect(le.find(r => r.type === "u16")?.label).toBe("u16 LE");
        expect(be.find(r => r.type === "utf16")?.label).toBe("UTF-16 BE");
        expect(be.find(r => r.type === "guid")?.label).toBe("GUID BE");
    });

    it("gives types without a byte order no suffix", () => {
        const rows = dataInspectorRows(true, [], translate);

        for (const type of ["u8", "i8", "uleb128", "ascii", "utf8"] as const) {
            expect(rows.find(r => r.type === type)?.label).not.toMatch(/ (LE|BE)$/);
        }
    });

    it("uses localized labels where there are some", () => {
        const rows = dataInspectorRows(false, [], translate);

        expect(rows.find(r => r.type === "binary")?.label).toBe("[typeBinary]");
        expect(rows.find(r => r.type === "unixTime32")?.label).toBe("[typeUnixTime32] LE");
    });

    it("leaves out hidden types and keeps the order", () => {
        const rows = dataInspectorRows(false, ["u16", "guid"], translate);

        expect(rows.map(r => r.type)).toEqual(DATA_TYPES.filter(t => t !== "u16" && t !== "guid"));
    });
});

describe("dataTypeGroups", () => {
    it("puts every type in exactly one group", () => {
        const grouped = dataTypeGroups().flatMap(g => g.types);

        expect([...grouped].sort()).toEqual([...DATA_TYPES].sort());
    });
});

describe("text encodings", () => {
    it("has unit sizes for UTF-16 and UTF-32 only", () => {
        expect(encodingUnit("utf-16")).toBe(2);
        expect(encodingUnit("utf-32")).toBe(4);
        expect(TEXT_ENCODINGS.filter(e => e.unit !== 1).map(e => e.value)).toEqual(["utf-16", "utf-32"]);
    });

    it("aligns decoding to the cursor only when asked to", () => {
        expect(textPhase(inspector({ textEncoding: "utf-16" }), 7)).toBe(0);
        expect(textPhase(inspector({ textEncoding: "utf-16", alignToCursor: true }), 7)).toBe(1);
        expect(textPhase(inspector({ textEncoding: "utf-32", alignToCursor: true }), 7)).toBe(3);
        expect(textPhase(inspector({ textEncoding: "utf-8", alignToCursor: true }), 7)).toBe(0);
    });
});

describe("inspector settings", () => {
    it("uses defaults for settings cached by an older version", () => {
        expect(inspectorSettingsFrom(baseSettings)).toEqual(inspector({ hiddenDataTypes: DEFAULT_HIDDEN_DATA_TYPES }));
    });

    it("ignores unknown encodings and types", () => {
        const settings = { ...baseSettings, text_encoding: "klingon", hidden_data_types: ["u8", "u256"] };

        expect(inspectorSettingsFrom(settings)).toMatchObject({ textEncoding: "ascii", hiddenDataTypes: ["u8"] });
    });

    it("round-trips through the application settings", () => {
        const value = inspector({
            bigEndian: true,
            textEncoding: "utf-32",
            alignToCursor: true,
            hiddenDataTypes: ["guid"],
        });
        const settings = withInspectorSettings(baseSettings, value);

        expect(settings.locale).toBe("en");
        expect(inspectorSettingsFrom(settings)).toEqual(value);
    });
});

describe("value editing", () => {
    it("edits numbers, characters and GUIDs but not dates", () => {
        expect(isEditableDataType("u32")).toBe(true);
        expect(isEditableDataType("f16")).toBe(true);
        expect(isEditableDataType("utf16")).toBe(true);
        expect(isEditableDataType("guid")).toBe(true);
        expect(isEditableDataType("unixTime32")).toBe(false);
        expect(isEditableDataType("dosDateTime")).toBe(false);
        // The editable types keep the data inspector's order.
        expect(DATA_TYPES.filter(isEditableDataType)).toEqual([...EDITABLE_DATA_TYPES]);
    });

    it("localizes the reasons a value is refused", () => {
        const withParams = (name: LocalizationNames, _fallback?: string, params?: unknown) =>
            `[${name}]${params ? JSON.stringify(params) : ""}`;

        expect(encodeErrorMessage({ kind: "invalidNumber" }, withParams)).toBe("[valueInvalidNumber]");
        expect(encodeErrorMessage({ kind: "outOfRange", min: "0", max: "255" }, withParams)).toBe(
            '[valueOutOfRange]{"min":"0","max":"255"}'
        );
    });
});

describe("SEARCH_DATA_TYPES should", () => {
    it("offer the editable types except characters", () => {
        expect(SEARCH_DATA_TYPES).toContain("u24");
        expect(SEARCH_DATA_TYPES).toContain("sleb128");
        expect(SEARCH_DATA_TYPES).toContain("bf16");
        expect(SEARCH_DATA_TYPES).toContain("guid");
        for (const type of ["ascii", "utf8", "utf16", "utf32"] as const) {
            expect(SEARCH_DATA_TYPES).not.toContain(type);
        }
        expect(SEARCH_DATA_TYPES.length).toBe(EDITABLE_DATA_TYPES.length - 4);
    });

    it("know which types have a byte order", () => {
        expect(isOrderedDataType("u16")).toBe(true);
        expect(isOrderedDataType("guid")).toBe(true);
        expect(isOrderedDataType("u8")).toBe(false);
        expect(isOrderedDataType("uleb128")).toBe(false);
    });
});
