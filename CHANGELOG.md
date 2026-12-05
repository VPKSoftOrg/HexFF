# Changelog

All notable changes to HexFF are documented here. The project follows [Semantic Versioning](https://semver.org/):
while the major version is 0 the app is a work in progress, new features raise the minor version and fixes,
refactoring and maintenance raise the patch version.

The versions before 0.8.1 were assigned afterwards from the git history; they were never released or tagged.

## [0.11.2] - 2026-12-05

### Fixed
- The data and text inspectors scroll inside their tab; before, the whole side panel scrolled and the tab bar
  moved out of view.

## [0.11.1] - 2026-12-05

### Fixed
- Updater: the *Update* button in Help → About did nothing. It now downloads the update with a progress bar
  (MB done / total); an *Install and restart* button then installs it, and the app starts again with the new
  version. On Windows the installer exits the app, so a copy of the executable in the temporary folder waits
  for the installer to replace the app and then starts it. Errors are shown as notifications.

## [0.11.0] - 2026-12-05

### Added
- Search: the value search (formerly "Number") offers the data inspector's editable types: binary and octal
  bytes, u24/i24, u128/i128, ULEB128/SLEB128, f16, bfloat16 and GUID besides the earlier integers and floats,
  written as the data inspector's editor accepts them (`0x`, `0o` and `0b` prefixes, `_` separators). An
  invalid value shows the editor's localized message.
- Search: text can be searched in all of the text inspector's encodings (the ISO-8859 and Windows code pages,
  KOI8-R, IBM866, Mac OS Roman and EBCDIC 037) with a big endian switch for UTF-16 and UTF-32. The encoding
  list is searchable.

### Changed
- Search: "Ignore case" folds letters by character in every encoding (e.g. `ä`/`Ä`, Cyrillic and Greek
  letters, EBCDIC), not only ASCII letters.

### Fixed
- Data inspector: the "Shown types" list fits in the space below its button and scrolls in a small window; the
  "Show all" and "Defaults" buttons stay visible.

## [0.10.0] - 2026-12-05

### Added
- Data inspector: edit a value with the pen button at the end of its row (shown on hover). Integers (decimal,
  or hexadecimal, octal and binary with a `0x`, `0o` or `0b` prefix), floating point numbers, binary and octal
  bytes, LEB128, characters (with escapes such as `\n`) and GUIDs can be edited. Enter writes the value at
  the cursor in the chosen byte order (over the bytes at the cursor, or before them in insert mode) as one undo
  step; Esc cancels. A value that isn't valid for the type, or doesn't fit in it, is refused with a message.

## [0.9.1] - 2026-12-05

### Changed
- Dependencies: Tauri 2.13 (crates and JavaScript API, CLI, dialog and window-state plugins), i18next 27.2.11,
  Vite 8.4.1, Vitest 5.1.2 and @types/react 19.3.3.
- Removed Dependabot; dependency updates are now done by hand. Removed the unused `src-tauri/Cargo.lock`
  (the workspace uses the root `Cargo.lock`).

## [0.9.0] - 2026-12-05

### Added
- Data inspector: choose the shown types with the button beside the byte order switch; the choice is saved.
  The less common types are hidden by default.
- Data inspector types: binary and octal byte, 24-bit and LEB128 integers, half precision (f16) and bfloat16
  floats, Unix time (32 and 64-bit), Windows FILETIME, DOS date and time, and GUID.
- Data inspector: hovering a row highlights its bytes in the grid, and clicking a row copies the value.
- Text inspector encodings: ISO-8859-1, -2, -5, -7 and -15, Windows-1250 to -1254 and -1257, KOI8-R, IBM866,
  Mac OS Roman and EBCDIC 037. The encoding list is searchable and the chosen encoding is saved.
- Text inspector: "Align to cursor" decodes UTF-16 and UTF-32 from the cursor's offset, for text at odd offsets.
- Text inspector: the cursor and the selection are shown, and clicking a cell moves the cursor
  (Shift extends the selection).

### Changed
- Floating point values show without an exponent unless they are very large or small (`1.5` instead of `1.5e0`).
- The text inspector decodes only the chosen encoding, and only while its tab is open.
- Text inspector: bytes that don't decode show as a dimmed dot, so they can be told from a real `.`; wide
  characters no longer push the columns out of line.

### Fixed
- The text inspector decodes a character that starts above the view (UTF-8, or a UTF-16 surrogate pair) instead
  of showing its remaining bytes as invalid.

## [0.8.4] - 2026-12-05

### Fixed
- The Big endian switch seemed not to work: the data and text inspectors each had their own switch, and the text
  inspector's switch had no effect in its default ASCII mode. Both inspectors now share one byte order setting,
  which is saved with the settings, and the switch is disabled (with a tooltip) for ASCII and UTF-8.
- The data inspector labels the types that have a byte order with it (e.g. `u16 LE`, `UTF-16 BE`).

## [0.8.3] - 2026-12-01

### Changed
- Scrollbars match antd: an 8 px rounded thumb in the theme's primary color (lighter in light mode, stronger in
  dark mode), no track, for vertical and horizontal scrollbars.

## [0.8.2] - 2026-11-25

### Fixed
- The view grew without end, with high CPU usage, when the text inspector was open on a large file
  (the file tab's height CSS still used antd 5 class names).
- The text inspector no longer shows a horizontal scrollbar when the inspector panel scrolls vertically.

## [0.8.1] - 2026-11-25

### Added
- Unit tests for the Rust backend and the TypeScript frontend.
- Local CI scripts (`local-ci.ps1`, `local-ci.sh`); the GitHub workflow runs manually only.
- Semantic versioning: `package.json` is the single source of the version, `npm version` keeps the Rust crate in sync.
- Release workflow: a version change pushed to `develop` tags it and publishes installers for macOS, Linux and Windows.

### Changed
- New HexFF hexagon app icon.
- About popup: the Tauri logo opens tauri.app, the app icon sits beside the version and license texts.
- Styled components are declared with `let` and reassigned; a Biome plugin enforces the pattern.
- Removed leftover ESLint suppressions, fixed the `updateBackground` name and a render-scoped key counter.

## [0.8.0] - 2026-11-25

### Added
- Recent files list, opening files from the command line and the OS, drag and drop.

## [0.7.0] - 2026-11-25

### Added
- Search for hex (with wildcards), text and numbers, with progress and cancel.

## [0.6.0] - 2026-11-25

### Added
- Saving, unsaved-changes prompts and detection of changes made by other programs.

## [0.5.0] - 2026-11-25

### Added
- Editing with a piece table, undo/redo and insert/overwrite modes.

## [0.4.0] - 2026-11-25

### Added
- Virtualized read-only hex view with cursor, selection and Go to offset.

## [0.3.0] - 2026-11-25

### Changed
- Dependencies upgraded to their latest versions, Node.js 26 required.
- File access moved to a Rust document store with raw byte reads; inspector fixes; Rust CI checks.

## [0.2.2] - 2025-03-08

### Changed
- Removed unused dependencies and updated the rest.

## [0.2.1] - 2024-12-09

### Changed
- Replaced ESLint and Prettier with Biome; dependency updates.

## [0.2.0] - 2024-10-12

### Changed
- Moved to Tauri 2.

## [0.1.0] - 2024-08-05

### Added
- Proof of concept hex editor: hex data view with scrolling, value viewer, character view in different encodings,
  dark mode, keyboard and mouse wheel interaction.
