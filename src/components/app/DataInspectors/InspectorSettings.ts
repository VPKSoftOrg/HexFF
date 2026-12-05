import type { LocalizationNames } from "../../../localization/Localization";
import type { Settings } from "../../../utilities/app/Settings";
import {
    DATA_TYPES,
    type DataType,
    EDITABLE_DATA_TYPES,
    type EditableDataType,
    type EncodeError,
    type TextInspectorEncoding,
} from "../../../utilities/app/TauriWrappers";

/** The inspector preferences shared by all views and saved with the settings. */
export type InspectorSettings = {
    /** A value indicating whether multi-byte values are read in big-endian order. */
    bigEndian: boolean;
    /** The text inspector's encoding. */
    textEncoding: TextInspectorEncoding;
    /** A value indicating whether the text inspector aligns UTF-16 and UTF-32 decoding to the cursor. */
    alignToCursor: boolean;
    /** The data inspector types that are not shown. */
    hiddenDataTypes: DataType[];
};

/** A group of data inspector types in the type picker. */
export type DataTypeGroup = "bits" | "integers" | "floats" | "characters" | "dateTime" | "other";

/** How a data inspector type is shown. */
type DataTypeInfo = {
    /** The label, unless the type has a localized one. */
    label?: string;
    /** The key of the localized label. */
    labelKey?: LocalizationNames;
    group: DataTypeGroup;
    /** Whether the bytes of the type have an order. */
    ordered: boolean;
};

/** How each data inspector type is shown. */
const dataTypeInfo: Record<DataType, DataTypeInfo> = {
    binary: { labelKey: "typeBinary", group: "bits", ordered: false },
    octal: { labelKey: "typeOctal", group: "bits", ordered: false },
    u8: { label: "u8", group: "integers", ordered: false },
    i8: { label: "i8", group: "integers", ordered: false },
    u16: { label: "u16", group: "integers", ordered: true },
    i16: { label: "i16", group: "integers", ordered: true },
    u24: { label: "u24", group: "integers", ordered: true },
    i24: { label: "i24", group: "integers", ordered: true },
    u32: { label: "u32", group: "integers", ordered: true },
    i32: { label: "i32", group: "integers", ordered: true },
    u64: { label: "u64", group: "integers", ordered: true },
    i64: { label: "i64", group: "integers", ordered: true },
    u128: { label: "u128", group: "integers", ordered: true },
    i128: { label: "i128", group: "integers", ordered: true },
    uleb128: { label: "ULEB128", group: "integers", ordered: false },
    sleb128: { label: "SLEB128", group: "integers", ordered: false },
    f16: { label: "f16", group: "floats", ordered: true },
    bf16: { label: "bfloat16", group: "floats", ordered: true },
    f32: { label: "f32", group: "floats", ordered: true },
    f64: { label: "f64", group: "floats", ordered: true },
    ascii: { label: "ASCII", group: "characters", ordered: false },
    utf8: { label: "UTF-8", group: "characters", ordered: false },
    utf16: { label: "UTF-16", group: "characters", ordered: true },
    utf32: { label: "UTF-32", group: "characters", ordered: true },
    unixTime32: { labelKey: "typeUnixTime32", group: "dateTime", ordered: true },
    unixTime64: { labelKey: "typeUnixTime64", group: "dateTime", ordered: true },
    fileTime: { label: "FILETIME", group: "dateTime", ordered: true },
    dosDateTime: { labelKey: "typeDosDateTime", group: "dateTime", ordered: true },
    guid: { label: "GUID", group: "other", ordered: true },
};

/** The type picker's groups in display order, with their localized names. */
const DATA_TYPE_GROUPS: { group: DataTypeGroup; labelKey: LocalizationNames }[] = [
    { group: "bits", labelKey: "typeGroupBits" },
    { group: "integers", labelKey: "typeGroupIntegers" },
    { group: "floats", labelKey: "typeGroupFloats" },
    { group: "characters", labelKey: "typeGroupCharacters" },
    { group: "dateTime", labelKey: "typeGroupDateTime" },
    { group: "other", labelKey: "typeGroupOther" },
];

/** A localization function; only the label keys of this module are passed to it. */
type Translate = (name: LocalizationNames) => string;

/**
 * Gets the label of a data inspector type without the byte order.
 * @param type The type.
 * @param translate The localization function for types with a localized label.
 * @returns The label.
 */
const dataTypeLabel = (type: DataType, translate: Translate) => {
    const { label, labelKey } = dataTypeInfo[type];
    return labelKey ? translate(labelKey) : (label ?? type);
};

/** A row of the data inspector. */
export type DataInspectorRow = {
    type: DataType;
    label: string;
};

/**
 * Gets the shown data inspector rows. Types with a byte order are labelled with it (e.g. `u16 BE`);
 * single-byte types, LEB128, ASCII and UTF-8 have none.
 * @param bigEndian A value indicating whether multi-byte values are read in big-endian order.
 * @param hidden The types that are not shown.
 * @param translate The localization function for types with a localized label.
 * @returns The rows in display order.
 */
const dataInspectorRows = (bigEndian: boolean, hidden: readonly DataType[], translate: Translate) => {
    const hiddenSet = new Set(hidden);
    const suffix = bigEndian ? " BE" : " LE";
    return DATA_TYPES.filter(type => !hiddenSet.has(type)).map(
        (type): DataInspectorRow => ({
            type,
            label: dataTypeLabel(type, translate) + (dataTypeInfo[type].ordered ? suffix : ""),
        })
    );
};

/**
 * Gets the data inspector types grouped for the type picker.
 * @returns The groups in display order with their types.
 */
const dataTypeGroups = () =>
    DATA_TYPE_GROUPS.map(({ group, labelKey }) => ({
        group,
        labelKey,
        types: DATA_TYPES.filter(type => dataTypeInfo[type].group === group),
    }));

/** A text inspector encoding option. */
type EncodingInfo = {
    value: TextInspectorEncoding;
    label: string;
    /** The size of the encoding's code unit in bytes. */
    unit: 1 | 2 | 4;
};

/** The text inspector's encodings in display order. */
const TEXT_ENCODINGS: EncodingInfo[] = [
    { value: "ascii", label: "ASCII", unit: 1 },
    { value: "utf-8", label: "UTF-8", unit: 1 },
    { value: "utf-16", label: "UTF-16", unit: 2 },
    { value: "utf-32", label: "UTF-32", unit: 4 },
    { value: "latin1", label: "ISO-8859-1 (Latin-1)", unit: 1 },
    { value: "iso-8859-2", label: "ISO-8859-2 (Central European)", unit: 1 },
    { value: "iso-8859-5", label: "ISO-8859-5 (Cyrillic)", unit: 1 },
    { value: "iso-8859-7", label: "ISO-8859-7 (Greek)", unit: 1 },
    { value: "iso-8859-15", label: "ISO-8859-15 (Latin-9)", unit: 1 },
    { value: "windows-1250", label: "Windows-1250 (Central European)", unit: 1 },
    { value: "windows-1251", label: "Windows-1251 (Cyrillic)", unit: 1 },
    { value: "windows-1252", label: "Windows-1252 (Western)", unit: 1 },
    { value: "windows-1253", label: "Windows-1253 (Greek)", unit: 1 },
    { value: "windows-1254", label: "Windows-1254 (Turkish)", unit: 1 },
    { value: "windows-1257", label: "Windows-1257 (Baltic)", unit: 1 },
    { value: "koi8-r", label: "KOI8-R", unit: 1 },
    { value: "ibm866", label: "IBM866 (DOS Cyrillic)", unit: 1 },
    { value: "macintosh", label: "Mac OS Roman", unit: 1 },
    { value: "ibm037", label: "EBCDIC 037", unit: 1 },
];

const encodingUnits = new Map(TEXT_ENCODINGS.map(e => [e.value, e.unit]));

/**
 * Gets the size of an encoding's code unit. Only UTF-16 and UTF-32 have a byte order and an alignment.
 * @param encoding The encoding.
 * @returns 2 for UTF-16, 4 for UTF-32 and 1 for the others.
 */
const encodingUnit = (encoding: TextInspectorEncoding) => encodingUnits.get(encoding) ?? 1;

/**
 * Gets the number of bytes to move the text decoding start by, so decoding is aligned to the cursor.
 * The text inspector's rows start at multiples of 16, which every unit size divides.
 * @param settings The inspector settings.
 * @param cursor The cursor offset.
 * @returns A value less than the encoding's unit size; 0 when not aligning to the cursor.
 */
const textPhase = (settings: InspectorSettings, cursor: number) =>
    settings.alignToCursor ? cursor % encodingUnit(settings.textEncoding) : 0;

/** The data inspector types hidden by default; matches `DEFAULT_HIDDEN_DATA_TYPES` in `config.rs`. */
const DEFAULT_HIDDEN_DATA_TYPES: DataType[] = [
    "octal",
    "u24",
    "i24",
    "u128",
    "i128",
    "sleb128",
    "f16",
    "bf16",
    "dosDateTime",
];

const dataTypeSet = new Set<string>(DATA_TYPES);

/**
 * Reads the inspector settings from the application settings. Values missing in settings cached by an
 * older version, and unknown names, fall back to the defaults.
 * @param settings The application settings.
 * @returns The inspector settings.
 */
const inspectorSettingsFrom = (settings: Settings): InspectorSettings => {
    const encoding = TEXT_ENCODINGS.find(e => e.value === settings.text_encoding)?.value ?? "ascii";
    return {
        bigEndian: settings.big_endian ?? false,
        textEncoding: encoding,
        alignToCursor: settings.text_align_to_cursor ?? false,
        hiddenDataTypes:
            settings.hidden_data_types === undefined
                ? DEFAULT_HIDDEN_DATA_TYPES
                : settings.hidden_data_types.filter((t): t is DataType => dataTypeSet.has(t)),
    };
};

/**
 * Stores the inspector settings into the application settings.
 * @param settings The application settings.
 * @param inspector The inspector settings.
 * @returns The updated application settings.
 */
const withInspectorSettings = (settings: Settings, inspector: InspectorSettings): Settings => ({
    ...settings,
    big_endian: inspector.bigEndian,
    text_encoding: inspector.textEncoding,
    text_align_to_cursor: inspector.alignToCursor,
    hidden_data_types: [...inspector.hiddenDataTypes],
});

const editableDataTypes = new Set<DataType>(EDITABLE_DATA_TYPES);

/**
 * Gets a value indicating whether a data inspector type can be edited.
 * @param type The type.
 * @returns `true` for numbers, characters and GUIDs; `false` for dates and times.
 */
const isEditableDataType = (type: DataType): type is EditableDataType => editableDataTypes.has(type);

/**
 * Gets a value indicating whether the bytes of a data inspector type have an order.
 * @param type The type.
 * @returns `false` for single-byte types, LEB128, ASCII and UTF-8.
 */
const isOrderedDataType = (type: DataType) => dataTypeInfo[type].ordered;

/**
 * The types a value search offers: the editable types except characters, which the text search covers.
 */
const SEARCH_DATA_TYPES: EditableDataType[] = EDITABLE_DATA_TYPES.filter(
    type => dataTypeInfo[type].group !== "characters"
);

/** The localized messages of the reasons a typed value is refused. */
const encodeErrorKeys: Record<EncodeError["kind"], LocalizationNames> = {
    empty: "valueEmpty",
    invalidNumber: "valueInvalidNumber",
    outOfRange: "valueOutOfRange",
    invalidFloat: "valueInvalidFloat",
    floatOutOfRange: "valueFloatOutOfRange",
    invalidBinary: "valueInvalidBinary",
    invalidOctal: "valueInvalidOctal",
    oneCharacter: "valueOneCharacter",
    notAscii: "valueNotAscii",
    invalidGuid: "valueInvalidGuid",
};

/** A localization function with interpolation parameters. */
type TranslateWithParams = (name: LocalizationNames, fallbackValue?: string, params?: unknown) => string;

/**
 * Gets the message telling why a typed value was refused.
 * @param reason The reason from the backend.
 * @param translate The localization function.
 * @returns The localized message; an out of range message names the type's range.
 */
const encodeErrorMessage = (reason: EncodeError, translate: TranslateWithParams) =>
    reason.kind === "outOfRange"
        ? translate(encodeErrorKeys[reason.kind], undefined, { min: reason.min, max: reason.max })
        : translate(encodeErrorKeys[reason.kind]);

export {
    DEFAULT_HIDDEN_DATA_TYPES,
    dataInspectorRows,
    dataTypeGroups,
    dataTypeLabel,
    encodeErrorMessage,
    encodingUnit,
    inspectorSettingsFrom,
    isEditableDataType,
    isOrderedDataType,
    SEARCH_DATA_TYPES,
    TEXT_ENCODINGS,
    textPhase,
    withInspectorSettings,
};
