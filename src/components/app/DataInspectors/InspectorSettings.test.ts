import { describe, expect, it } from "vitest";
import type { LocalizationNames } from "../../../localization/Localization";
import type { Settings } from "../../../utilities/app/Settings";
import { DATA_TYPES } from "../../../utilities/app/TauriWrappers";
import {
    DEFAULT_HIDDEN_DATA_TYPES,
    dataInspectorRows,
    dataTypeGroups,
    encodingUnit,
    type InspectorSettings,
    inspectorSettingsFrom,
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
