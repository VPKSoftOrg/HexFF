import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * An open document in the backend.
 */
type DocumentInfo = {
    /** The document identifier. Identifiers are never reused while the application runs. */
    id: number;
    /** The full path of the file as it was opened. */
    path: string;
    /** The file name without the directory. */
    name: string;
    /** The size of the edited content in bytes. */
    size: number;
    /** Whether the content differs from the file on disk. */
    modified: boolean;
    can_undo: boolean;
    can_redo: boolean;
    /** Increases whenever the content is replaced from disk (after saving or reloading). */
    generation: number;
};

/**
 * The result of saving a document. Nothing is written unless the status is `saved`:
 * - `changedOnDisk`: another program changed the file; save again with `force` to overwrite it.
 * - `changedInPlace`: another program rewrote the open file, so the document's version can no longer
 *   be read completely and can't be saved; the file has to be reloaded.
 */
type SaveOutcome =
    | { status: "saved"; document: DocumentInfo }
    | { status: "changedOnDisk" }
    | { status: "changedInPlace" };

/**
 * The result of undo or redo.
 */
type UndoResult = {
    /** The updated document. */
    document: DocumentInfo;
    /** The offset of the undone or redone change, or `null` if there was nothing to undo or redo. */
    offset: number | null;
};

/** One data inspector value: its text and the number of bytes it was read from. */
type InspectedValue = {
    text: string;
    length: number;
};

/** The data inspector's types, in the order of `DataInPosition` in `inspect.rs`. */
const DATA_TYPES = [
    "binary",
    "octal",
    "u8",
    "i8",
    "u16",
    "i16",
    "u24",
    "i24",
    "u32",
    "i32",
    "u64",
    "i64",
    "u128",
    "i128",
    "uleb128",
    "sleb128",
    "f16",
    "bf16",
    "f32",
    "f64",
    "ascii",
    "utf8",
    "utf16",
    "utf32",
    "unixTime32",
    "unixTime64",
    "fileTime",
    "dosDateTime",
    "guid",
] as const;

/** A data inspector type. */
type DataType = (typeof DATA_TYPES)[number];

/**
 * The bytes at a file position interpreted as different types in one byte order. A value is `null` when
 * there are not enough bytes left in the file for its type, or the bytes aren't a valid value of it.
 */
type DataInPosition = Record<DataType, InspectedValue | null>;

/** The data inspector types that can be edited; matches `EditableType` in `encode.rs`. */
const EDITABLE_DATA_TYPES = [
    "binary",
    "octal",
    "u8",
    "i8",
    "u16",
    "i16",
    "u24",
    "i24",
    "u32",
    "i32",
    "u64",
    "i64",
    "u128",
    "i128",
    "uleb128",
    "sleb128",
    "f16",
    "bf16",
    "f32",
    "f64",
    "ascii",
    "utf8",
    "utf16",
    "utf32",
    "guid",
] as const satisfies readonly DataType[];

/** A data inspector type that can be edited. */
type EditableDataType = (typeof EDITABLE_DATA_TYPES)[number];

/** Why a typed value couldn't be encoded; matches `EncodeError` in `encode.rs`. */
type EncodeError =
    | { kind: "outOfRange"; min: string; max: string }
    | {
          kind:
              | "empty"
              | "invalidNumber"
              | "invalidFloat"
              | "floatOutOfRange"
              | "invalidBinary"
              | "invalidOctal"
              | "oneCharacter"
              | "notAscii"
              | "invalidGuid";
      };

/** The result of encoding a typed value: its bytes, or why it isn't valid. */
type EncodedValue = { status: "encoded"; bytes: number[] } | { status: "invalid"; reason: EncodeError };

/** A text encoding of the text inspector; the names match `TextInspectorEncoding` in `text.rs`. */
type TextInspectorEncoding =
    | "ascii"
    | "latin1"
    | "windows-1250"
    | "windows-1251"
    | "windows-1252"
    | "windows-1253"
    | "windows-1254"
    | "windows-1257"
    | "iso-8859-2"
    | "iso-8859-5"
    | "iso-8859-7"
    | "iso-8859-15"
    | "koi8-r"
    | "ibm866"
    | "macintosh"
    | "ibm037"
    | "utf-8"
    | "utf-16"
    | "utf-32";

/**
 * A text inspector cell, one per byte: the character starting at the byte, `""` for the remaining bytes of
 * a character, or `null` for a byte that doesn't decode or is a control character.
 */
type TextCell = string | null;

/**
 * Calls a backend command and converts a rejection into an `Error`.
 * @param command The command name.
 * @param args The command arguments.
 * @returns The command result.
 */
const invokeCommand = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    try {
        return await invoke<T>(command, args);
    } catch (error) {
        throw new Error(`${error}`);
    }
};

/**
 * Opens a file for reading. If the file is already open, the existing document is returned.
 * @param path The path of the file to open.
 * @returns The opened document.
 */
const openFile = (path: string) => invokeCommand<DocumentInfo>("open_file", { path });

/**
 * Closes an open document.
 * @param id The document identifier.
 */
const closeFile = (id: number) => invokeCommand<void>("close_file", { id });

/**
 * Lists the open documents in the order they were opened.
 * @returns The open documents.
 */
const getOpenFiles = () => invokeCommand<DocumentInfo[]>("get_open_files");

/**
 * Reads a range of bytes from an open document. The result is shorter than `length` when the range
 * extends past the end of the file.
 * @param id The document identifier.
 * @param offset The file offset to start reading from.
 * @param length The number of bytes to read.
 * @returns The bytes that were read.
 */
const readRange = async (id: number, offset: number, length: number) => {
    const buffer = await invokeCommand<ArrayBuffer>("read_range", { id, offset, length });
    return new Uint8Array(buffer);
};

/**
 * Interprets the bytes at a file offset as different types for the data inspector.
 * @param id The document identifier.
 * @param offset The file offset.
 * @param bigEndian A value indicating whether to read multi-byte values in big-endian order.
 * @returns The interpreted values.
 */
const inspectData = (id: number, offset: number, bigEndian: boolean) =>
    invokeCommand<DataInPosition>("inspect_data", { id, offset, bigEndian });

/**
 * Encodes a value typed in the data inspector into bytes.
 * @param dataType The type of the value.
 * @param text The typed text: an integer (decimal, or with a `0x`, `0o` or `0b` prefix), a floating point
 * number, one character (or an escape such as `\n`), or a GUID.
 * @param bigEndian A value indicating whether to write multi-byte values in big-endian order.
 * @returns The bytes, or why the text isn't a valid value.
 */
const encodeValue = (dataType: EditableDataType, text: string, bigEndian: boolean) =>
    invokeCommand<EncodedValue>("encode_value", { dataType, text, bigEndian });

/**
 * Decodes a range of bytes as text in one encoding for the text inspector.
 * @param id The document identifier.
 * @param offset The file offset to start from.
 * @param length The number of bytes to decode.
 * @param encoding The text encoding.
 * @param bigEndian A value indicating whether UTF-16 and UTF-32 are big-endian.
 * @param phase For UTF-16 and UTF-32, the number of bytes (less than the unit size) to move the decoding
 * start by, so text at an unaligned offset can be read.
 * @returns The decoded text, one cell per byte.
 */
const inspectText = (
    id: number,
    offset: number,
    length: number,
    encoding: TextInspectorEncoding,
    bigEndian: boolean,
    phase: number
) => invokeCommand<TextCell[]>("inspect_text", { id, offset, length, encoding, bigEndian, phase });

/**
 * Replaces bytes in an open document. Overwriting, inserting and deleting are all replacements.
 * @param id The document identifier.
 * @param offset The offset of the first replaced byte.
 * @param removeLength The number of bytes to remove; shortened at the end of the content.
 * @param data The bytes to put in their place.
 * @param continueStep `true` to undo this edit together with the previous one (e.g. consecutive keystrokes).
 * @returns The updated document.
 */
const editDocument = (id: number, offset: number, removeLength: number, data: number[], continueStep: boolean) =>
    invokeCommand<DocumentInfo>("edit_document", { id, offset, removeLength, data, continueStep });

/**
 * Undoes the latest edit step of an open document.
 * @param id The document identifier.
 */
const undoEdit = (id: number) => invokeCommand<UndoResult>("undo_edit", { id });

/**
 * Redoes the latest undone edit step of an open document.
 * @param id The document identifier.
 */
const redoEdit = (id: number) => invokeCommand<UndoResult>("redo_edit", { id });

/**
 * Saves an open document to its file.
 * @param id The document identifier.
 * @param force `true` to overwrite the file even if another program changed it.
 */
const saveFile = (id: number, force: boolean) => invokeCommand<SaveOutcome>("save_file", { id, force });

/**
 * Saves an open document to a new file, which the document then refers to.
 * @param id The document identifier.
 * @param path The path of the new file.
 */
const saveFileAs = (id: number, path: string) => invokeCommand<SaveOutcome>("save_file_as", { id, path });

/**
 * Checks whether another program changed an open document's file since it was opened, saved or reloaded.
 * @param id The document identifier.
 */
const checkFileChanged = (id: number) => invokeCommand<boolean>("check_file_changed", { id });

/**
 * Discards the edits of an open document and reads its file from disk again.
 * @param id The document identifier.
 * @returns The updated document.
 */
const reloadFile = (id: number) => invokeCommand<DocumentInfo>("reload_file", { id });

/** A recently opened file. */
type RecentFile = {
    /** The path as the file was opened. */
    path: string;
    /** The file name without the directory. */
    name: string;
    /** Whether the file exists now. */
    exists: boolean;
};

/** Gets the recently opened files, most recent first. */
const getRecentFiles = () => invokeCommand<RecentFile[]>("get_recent_files");

/**
 * Removes a file from the recently opened files.
 * @param path The path of the file.
 * @returns The updated list.
 */
const removeRecentFile = (path: string) => invokeCommand<RecentFile[]>("remove_recent_file", { path });

/** Clears the recently opened files. Returns the (empty) list. */
const clearRecentFiles = () => invokeCommand<RecentFile[]>("clear_recent_files");

/**
 * Takes the files the operating system asked to open (command line, a second launch,
 * or macOS "open file" events).
 */
const takePendingOpenFiles = () => invokeCommand<string[]>("take_pending_open_files");

/**
 * Listens for new files the operating system asks to open; take them with {@link takePendingOpenFiles}.
 * @param callback Called when there are files to take.
 * @returns A function that stops listening.
 */
const onOpenFilesRequested = (callback: () => void): Promise<UnlistenFn> =>
    listen("open-files-requested", () => callback());

/**
 * What to search for.
 * - `hex`: bytes such as `48 65 6c`; `??` matches any byte and `4?` any low nibble.
 * - `text`: text in a text inspector encoding; `bigEndian` applies to UTF-16 and UTF-32. With `ignoreCase`,
 *   a letter also matches its other case when that encodes to as many bytes.
 * - `number`: a value of a data inspector type, written as the data inspector's editor accepts it (see
 *   {@link encodeValue}).
 */
type SearchQuery =
    | { type: "hex"; text: string }
    | { type: "text"; text: string; encoding: TextInspectorEncoding; bigEndian: boolean; ignoreCase: boolean }
    | { type: "number"; text: string; kind: EditableDataType; bigEndian: boolean };

/**
 * Which matches to look for: `next` is the first match at or after the offset, `previous` the last
 * match before it, and `all` every match up to the limit.
 */
type SearchDirection = "next" | "previous" | "all";

/** The result of a search. */
type SearchResult = {
    /** The start offsets of the matches. */
    matches: number[];
    /** The length of each match in bytes. */
    matchLength: number;
    /** Whether more matches exist than were returned. */
    truncated: boolean;
    /** Whether the search was cancelled before it finished. */
    cancelled: boolean;
};

/** Search progress. */
type SearchProgress = { searchId: number; scanned: number; total: number };

/**
 * Searches an open document. Progress is reported through {@link onSearchProgress}.
 * @param id The document identifier.
 * @param searchId An identifier for this search, used to cancel it and to match progress events.
 * @param query What to search for.
 * @param from The offset to search from (not used for `all`).
 * @param direction Which matches to look for.
 */
const searchDocument = (id: number, searchId: number, query: SearchQuery, from: number, direction: SearchDirection) =>
    invokeCommand<SearchResult>("search_document", { id, searchId, query, from, direction });

/**
 * Starts a watcher that relaunches the app once an update has been installed. Call it right before
 * installing; on Windows installing exits the app, and the watcher starts the new version.
 */
const scheduleRelaunchAfterUpdate = () => invokeCommand<void>("schedule_relaunch_after_update");

/**
 * Cancels a running search; it then returns the matches found so far.
 * @param searchId The search identifier.
 */
const cancelSearch = (searchId: number) => invokeCommand<void>("cancel_search", { searchId });

/**
 * Listens to search progress.
 * @param callback Called with each progress update.
 * @returns A function that stops listening.
 */
const onSearchProgress = (callback: (progress: SearchProgress) => void): Promise<UnlistenFn> =>
    listen<SearchProgress>("search-progress", event => callback(event.payload));

export type {
    DataInPosition,
    DataType,
    DocumentInfo,
    EditableDataType,
    EncodedValue,
    EncodeError,
    InspectedValue,
    RecentFile,
    SaveOutcome,
    SearchDirection,
    SearchProgress,
    SearchQuery,
    SearchResult,
    TextCell,
    TextInspectorEncoding,
    UndoResult,
};
export {
    cancelSearch,
    checkFileChanged,
    clearRecentFiles,
    closeFile,
    DATA_TYPES,
    EDITABLE_DATA_TYPES,
    editDocument,
    encodeValue,
    getOpenFiles,
    getRecentFiles,
    inspectData,
    inspectText,
    onOpenFilesRequested,
    onSearchProgress,
    openFile,
    readRange,
    redoEdit,
    reloadFile,
    removeRecentFile,
    saveFile,
    saveFileAs,
    scheduleRelaunchAfterUpdate,
    searchDocument,
    takePendingOpenFiles,
    undoEdit,
};
