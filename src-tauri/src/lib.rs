// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use config::{get_app_config, set_app_config, AppConfig};
use documents::{
    lock_document, Document, DocumentId, DocumentInfo, DocumentStore, SaveResult, MAX_READ_LENGTH,
};
use encode::{encode_value as encode_value_text, EditableType, EncodedValue};
use inspect::{inspect_data as inspect_data_bytes, DataInPosition, DATA_INSPECTOR_LENGTH};
use launch::{request_open, PendingOpens};
use recent::{recent_files_path, RecentFile, RecentFiles};
use search::{SearchDirection, SearchOptions, SearchQuery, SearchResult};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{ipc::Response, AppHandle, Emitter, State};
use text::{decode_text, TextInspectorEncoding, TEXT_LOOKBACK};

mod config;
mod documents;
mod encode;
mod history;
mod inspect;
mod launch;
mod piece_table;
mod recent;
pub mod relaunch;
mod search;
mod text;

pub fn run() {
    let cwd = std::env::current_dir().unwrap_or_default();
    let pending = PendingOpens::from_args(std::env::args_os().skip(1), &cwd);

    tauri::Builder::default()
        // Registered first, as the plugin requires: a second launch passes its files to this
        // instance instead of opening another window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let paths = launch::file_args(
                argv.into_iter().skip(1).map(Into::into),
                std::path::Path::new(&cwd),
            );
            request_open(app, paths);
        }))
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(DocumentStore::default())
        .manage(SearchRegistry::default())
        .manage(pending)
        .manage(RecentFilesState::load())
        .invoke_handler(tauri::generate_handler![
            load_settings,
            save_settings,
            open_file,
            close_file,
            get_open_files,
            read_range,
            inspect_data,
            inspect_text,
            encode_value,
            edit_document,
            undo_edit,
            redo_edit,
            save_file,
            save_file_as,
            check_file_changed,
            reload_file,
            search_document,
            cancel_search,
            take_pending_open_files,
            get_recent_files,
            remove_recent_file,
            clear_recent_files,
            schedule_relaunch_after_update
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, _event| {
            // macOS sends files opened from Finder (or dropped on the Dock icon) as an event.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                let paths = urls
                    .iter()
                    .filter_map(|url| url.to_file_path().ok())
                    .filter(|path| path.is_file())
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                request_open(_app, paths);
            }
        });
}

/// Starts a watcher that relaunches the application once the update is installed. The frontend
/// calls this right before installing the update, which exits the application on Windows.
#[tauri::command]
fn schedule_relaunch_after_update() -> Result<(), String> {
    relaunch::schedule_after_update()
}

/// Runs blocking file I/O on the blocking thread pool so it doesn't stall the async runtime.
async fn run_blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| e.to_string())?
}

/// Reads up to `length` bytes of an open document starting from `offset`.
async fn read_document(
    store: &DocumentStore,
    id: DocumentId,
    offset: u64,
    length: usize,
) -> Result<Vec<u8>, String> {
    let document = store.get(id)?;
    run_blocking(move || {
        lock_document(&document)?
            .read_range(offset, length)
            .map_err(|e| e.to_string())
    })
    .await
}

/// Loads the application settings requested by the frontend.
#[tauri::command]
async fn load_settings() -> AppConfig {
    get_app_config()
}

/// Saves the settings passed from the frontend.
///
/// # Returns
/// `true` if the settings were saved successfully; `false` otherwise.
#[tauri::command]
async fn save_settings(config: AppConfig) -> bool {
    set_app_config(config)
}

/// Opens a file for reading.
///
/// If the file is already open, the existing document is returned.
#[tauri::command]
async fn open_file(
    path: String,
    store: State<'_, DocumentStore>,
    recent: State<'_, RecentFilesState>,
) -> Result<DocumentInfo, String> {
    let id = store.next_id();
    let opened_path = path.clone();
    let document = run_blocking(move || {
        let path = PathBuf::from(&path);
        Document::open(id, &path).map_err(|e| format!("{}: {e}", path.display()))
    })
    .await?;

    let info = store.insert(document)?;
    recent.add(&opened_path);
    Ok(info)
}

/// Closes an open document.
#[tauri::command]
fn close_file(id: DocumentId, store: State<'_, DocumentStore>) -> Result<(), String> {
    store.close(id)
}

/// Lists the open documents in the order they were opened.
#[tauri::command]
fn get_open_files(store: State<'_, DocumentStore>) -> Result<Vec<DocumentInfo>, String> {
    store.list()
}

/// Reads a range of bytes from an open document.
///
/// The bytes are returned as raw binary (an `ArrayBuffer` in the frontend). The result is shorter
/// than `length` when the range extends past the end of the file.
#[tauri::command]
async fn read_range(
    id: DocumentId,
    offset: u64,
    length: usize,
    store: State<'_, DocumentStore>,
) -> Result<Response, String> {
    if length > MAX_READ_LENGTH {
        return Err(format!(
            "Read length {length} exceeds the maximum of {MAX_READ_LENGTH} bytes"
        ));
    }

    let bytes = read_document(&store, id, offset, length).await?;
    Ok(Response::new(bytes))
}

/// Interprets the bytes at `offset` as numbers, characters and other types in one byte order for
/// the data inspector.
#[tauri::command]
async fn inspect_data(
    id: DocumentId,
    offset: u64,
    big_endian: bool,
    store: State<'_, DocumentStore>,
) -> Result<DataInPosition, String> {
    let bytes = read_document(&store, id, offset, DATA_INSPECTOR_LENGTH).await?;
    Ok(inspect_data_bytes(&bytes, big_endian))
}

/// Encodes a value typed in the data inspector into bytes of `data_type` in one byte order, or tells
/// why the text isn't a valid value.
#[tauri::command]
fn encode_value(data_type: EditableType, text: String, big_endian: bool) -> EncodedValue {
    encode_value_text(data_type, &text, big_endian).into()
}

/// Decodes `length` bytes starting at `offset` as text in one encoding for the text inspector,
/// one cell per byte (see [`decode_text`]). A few bytes before `offset` are read too, so a
/// character that starts above the range is decoded.
#[tauri::command]
async fn inspect_text(
    id: DocumentId,
    offset: u64,
    length: usize,
    encoding: TextInspectorEncoding,
    big_endian: bool,
    phase: usize,
    store: State<'_, DocumentStore>,
) -> Result<Vec<Option<String>>, String> {
    if length > MAX_READ_LENGTH {
        return Err(format!(
            "Read length {length} exceeds the maximum of {MAX_READ_LENGTH} bytes"
        ));
    }

    let skip = offset.min(TEXT_LOOKBACK as u64) as usize;
    let bytes = read_document(&store, id, offset - skip as u64, length + skip).await?;
    Ok(decode_text(&bytes, skip, encoding, big_endian, phase))
}

/// The result of undo or redo: the updated document and the offset of the change, if there was one.
#[derive(serde::Serialize)]
struct UndoResult {
    document: DocumentInfo,
    offset: Option<u64>,
}

/// Runs `action` on an open document and stores its updated information.
async fn change_document<T: Send + 'static>(
    store: &DocumentStore,
    id: DocumentId,
    action: impl FnOnce(&mut Document) -> Result<T, String> + Send + 'static,
) -> Result<(T, DocumentInfo), String> {
    let document = store.get(id)?;
    let (result, info, canonical_path) = run_blocking(move || {
        let mut document = lock_document(&document)?;
        let result = action(&mut document)?;
        Ok((
            result,
            document.info(),
            document.canonical_path().to_path_buf(),
        ))
    })
    .await?;
    store.update_info(&info, &canonical_path)?;
    Ok((result, info))
}

/// Replaces `remove_length` bytes at `offset` with `data` in an open document.
///
/// Overwriting, inserting and deleting are all replacements. With `continue_step`, the edit is
/// undone together with the previous one (e.g. consecutive keystrokes).
#[tauri::command]
async fn edit_document(
    id: DocumentId,
    offset: u64,
    remove_length: u64,
    data: Vec<u8>,
    continue_step: bool,
    store: State<'_, DocumentStore>,
) -> Result<DocumentInfo, String> {
    let (_, info) = change_document(&store, id, move |document| {
        document.edit(offset, remove_length, &data, continue_step)
    })
    .await?;
    Ok(info)
}

/// Undoes the latest edit step of an open document.
#[tauri::command]
async fn undo_edit(id: DocumentId, store: State<'_, DocumentStore>) -> Result<UndoResult, String> {
    let (offset, document) = change_document(&store, id, |document| Ok(document.undo())).await?;
    Ok(UndoResult { document, offset })
}

/// Redoes the latest undone edit step of an open document.
#[tauri::command]
async fn redo_edit(id: DocumentId, store: State<'_, DocumentStore>) -> Result<UndoResult, String> {
    let (offset, document) = change_document(&store, id, |document| Ok(document.redo())).await?;
    Ok(UndoResult { document, offset })
}

/// The result of saving a document.
#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum SaveOutcome {
    /// The document was saved.
    Saved { document: DocumentInfo },
    /// Nothing was written because another program changed the file; save again with `force` to overwrite.
    ChangedOnDisk,
    /// Nothing was written because another program rewrote the open file in place, so the document's
    /// version can't be saved; the file has to be reloaded.
    ChangedInPlace,
}

impl SaveOutcome {
    fn new(result: SaveResult, document: DocumentInfo) -> Self {
        match result {
            SaveResult::Saved => Self::Saved { document },
            SaveResult::ChangedOnDisk => Self::ChangedOnDisk,
            SaveResult::ChangedInPlace => Self::ChangedInPlace,
        }
    }
}

/// Saves an open document to its file.
///
/// Without `force`, a file that another program changed since it was opened is not overwritten.
#[tauri::command]
async fn save_file(
    id: DocumentId,
    force: bool,
    store: State<'_, DocumentStore>,
) -> Result<SaveOutcome, String> {
    let (result, document) = change_document(&store, id, move |document| {
        document.save(force).map_err(|e| e.to_string())
    })
    .await?;
    Ok(SaveOutcome::new(result, document))
}

/// Saves an open document to a new file, which the document then refers to.
#[tauri::command]
async fn save_file_as(
    id: DocumentId,
    path: String,
    store: State<'_, DocumentStore>,
    recent: State<'_, RecentFilesState>,
) -> Result<SaveOutcome, String> {
    let saved_path = path.clone();
    let path = PathBuf::from(path);
    if store.is_open_elsewhere(id, &path)? {
        return Err(format!(
            "{} is open in another tab; close it first",
            path.display()
        ));
    }
    let (result, document) = change_document(&store, id, move |document| {
        document
            .save_as(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
    })
    .await?;
    if result == SaveResult::Saved {
        recent.add(&saved_path);
    }
    Ok(SaveOutcome::new(result, document))
}

/// Checks whether another program changed an open document's file since it was opened, saved or reloaded.
#[tauri::command]
async fn check_file_changed(
    id: DocumentId,
    store: State<'_, DocumentStore>,
) -> Result<bool, String> {
    let document = store.get(id)?;
    run_blocking(move || Ok(lock_document(&document)?.changed_on_disk())).await
}

/// Discards the edits of an open document and reads its file from disk again.
#[tauri::command]
async fn reload_file(
    id: DocumentId,
    store: State<'_, DocumentStore>,
) -> Result<DocumentInfo, String> {
    let (_, document) = change_document(&store, id, |document| {
        document.reload().map_err(|e| e.to_string())
    })
    .await?;
    Ok(document)
}

/// The cancel flags of running searches, by the search id the frontend chose.
#[derive(Default)]
struct SearchRegistry {
    cancel_flags: Mutex<HashMap<u64, Arc<AtomicBool>>>,
}

/// The largest number of matches a "find all" search returns.
const MAX_SEARCH_RESULTS: usize = 10_000;

/// How often search progress is reported at most.
const SEARCH_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Search progress, sent as the `search-progress` event.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchProgress {
    search_id: u64,
    /// The number of bytes scanned so far.
    scanned: u64,
    /// The size of the content being searched.
    total: u64,
}

/// Searches an open document.
///
/// The document is locked only while each chunk is read, so it stays readable during a long
/// search. Progress is sent as `search-progress` events; `cancel_search` with the same
/// `search_id` stops the search, which then returns the matches found so far.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri commands receive their arguments one by one.
async fn search_document(
    id: DocumentId,
    search_id: u64,
    query: SearchQuery,
    from: u64,
    direction: SearchDirection,
    app: AppHandle,
    store: State<'_, DocumentStore>,
    registry: State<'_, SearchRegistry>,
) -> Result<SearchResult, String> {
    let pattern = query.to_pattern()?;
    let document = store.get(id)?;
    let cancel = Arc::new(AtomicBool::new(false));
    registry
        .cancel_flags
        .lock()
        .map_err(|e| e.to_string())?
        .insert(search_id, Arc::clone(&cancel));

    let result = run_blocking(move || {
        let total = lock_document(&document)?.size();
        let mut last_progress = Instant::now();
        search::search(
            &pattern,
            total,
            SearchOptions {
                from,
                direction,
                limit: MAX_SEARCH_RESULTS,
            },
            &cancel,
            |offset, length| {
                lock_document(&document)
                    .map_err(std::io::Error::other)?
                    .read_range(offset, length)
            },
            |scanned| {
                if last_progress.elapsed() >= SEARCH_PROGRESS_INTERVAL {
                    last_progress = Instant::now();
                    let _ = app.emit(
                        "search-progress",
                        SearchProgress {
                            search_id,
                            scanned,
                            total,
                        },
                    );
                }
            },
        )
        .map_err(|e| e.to_string())
    })
    .await;

    if let Ok(mut flags) = registry.cancel_flags.lock() {
        flags.remove(&search_id);
    }
    result
}

/// Cancels a running search. Cancelling a search that already finished does nothing.
#[tauri::command]
fn cancel_search(search_id: u64, registry: State<'_, SearchRegistry>) -> Result<(), String> {
    if let Some(flag) = registry
        .cancel_flags
        .lock()
        .map_err(|e| e.to_string())?
        .get(&search_id)
    {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// The recently opened files and the file they are stored in.
struct RecentFilesState {
    list: Mutex<RecentFiles>,
    file: Option<PathBuf>,
}

impl RecentFilesState {
    fn load() -> Self {
        let file = recent_files_path();
        let list = file.as_deref().map(RecentFiles::load).unwrap_or_default();
        Self {
            list: Mutex::new(list),
            file,
        }
    }

    /// Changes the list and saves it. A list that can't be saved still works for this run.
    fn update(&self, change: impl FnOnce(&mut RecentFiles)) -> Vec<RecentFile> {
        let Ok(mut list) = self.list.lock() else {
            return Vec::new();
        };
        change(&mut list);
        if let Some(file) = &self.file {
            let _ = list.save(file);
        }
        list.entries()
    }

    fn add(&self, path: &str) {
        self.update(|list| list.add(path));
    }
}

/// Takes the files the operating system asked to open (command line, a second launch or macOS
/// "open file" events). The `open-files-requested` event announces new ones.
#[tauri::command]
fn take_pending_open_files(pending: State<'_, PendingOpens>) -> Vec<String> {
    pending.take()
}

/// Gets the recently opened files, most recent first.
#[tauri::command]
fn get_recent_files(recent: State<'_, RecentFilesState>) -> Vec<RecentFile> {
    recent.update(|_| {})
}

/// Removes a file from the recent files.
#[tauri::command]
fn remove_recent_file(path: String, recent: State<'_, RecentFilesState>) -> Vec<RecentFile> {
    recent.update(|list| list.remove(&path))
}

/// Clears the recent files.
#[tauri::command]
fn clear_recent_files(recent: State<'_, RecentFilesState>) -> Vec<RecentFile> {
    recent.update(RecentFiles::clear)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    /// package.json holds the app version (tauri.conf.json reads it from there); the crate version
    /// must match it. Fix a mismatch with `npm run sync-version`.
    #[test]
    fn crate_version_matches_package_json() {
        let package: serde_json::Value =
            serde_json::from_str(include_str!("../../package.json")).unwrap();
        let version = package["version"].as_str().unwrap();
        assert_eq!(version, env!("CARGO_PKG_VERSION"));

        let core = version.split(['-', '+']).next().unwrap();
        let parts: Vec<&str> = core.split('.').collect();
        assert_eq!(parts.len(), 3, "{version} is not MAJOR.MINOR.PATCH");
        for part in parts {
            assert!(
                part.parse::<u64>().is_ok(),
                "{version} has a non-numeric part"
            );
            assert!(
                part == "0" || !part.starts_with('0'),
                "{version} has a leading zero"
            );
        }
    }

    fn temp_file(content: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(content).unwrap();
        file.flush().unwrap();
        file
    }

    fn open(store: &DocumentStore, file: &tempfile::NamedTempFile) -> DocumentInfo {
        store
            .insert(Document::open(store.next_id(), file.path()).unwrap())
            .unwrap()
    }

    fn info() -> DocumentInfo {
        DocumentInfo {
            id: 1,
            path: "/a.bin".to_string(),
            name: "a.bin".to_string(),
            size: 3,
            modified: true,
            can_undo: true,
            can_redo: false,
            generation: 0,
        }
    }

    /// The JSON shapes are part of the contract with the types in `TauriWrappers.ts`.
    #[test]
    fn save_outcome_serializes_as_the_frontend_expects() {
        let document = serde_json::to_value(info()).unwrap();
        assert_eq!(
            document,
            json!({
                "id": 1,
                "path": "/a.bin",
                "name": "a.bin",
                "size": 3,
                "modified": true,
                "can_undo": true,
                "can_redo": false,
                "generation": 0,
            })
        );

        assert_eq!(
            serde_json::to_value(SaveOutcome::new(SaveResult::Saved, info())).unwrap(),
            json!({ "status": "saved", "document": document })
        );
        assert_eq!(
            serde_json::to_value(SaveOutcome::new(SaveResult::ChangedOnDisk, info())).unwrap(),
            json!({ "status": "changedOnDisk" })
        );
        assert_eq!(
            serde_json::to_value(SaveOutcome::new(SaveResult::ChangedInPlace, info())).unwrap(),
            json!({ "status": "changedInPlace" })
        );
    }

    #[test]
    fn undo_result_serializes_a_missing_offset_as_null() {
        let value = serde_json::to_value(UndoResult {
            document: info(),
            offset: None,
        })
        .unwrap();
        assert_eq!(value["offset"], serde_json::Value::Null);
        assert_eq!(value["document"]["id"], 1);
    }

    #[test]
    fn read_document_reads_an_open_document() {
        let store = DocumentStore::default();
        let file = temp_file(b"0123456789");
        let document = open(&store, &file);

        let bytes =
            tauri::async_runtime::block_on(read_document(&store, document.id, 8, 10)).unwrap();
        assert_eq!(bytes, b"89");
    }

    #[test]
    fn unknown_document_is_an_error() {
        let store = DocumentStore::default();
        let error = tauri::async_runtime::block_on(read_document(&store, 42, 0, 1)).unwrap_err();
        assert!(error.contains("42"));

        let result = tauri::async_runtime::block_on(change_document(&store, 42, |document| {
            Ok(document.undo())
        }));
        assert!(result.is_err());
    }

    #[test]
    fn change_document_updates_the_stored_info() {
        let store = DocumentStore::default();
        let file = temp_file(b"abc");
        let document = open(&store, &file);

        let (_, changed) =
            tauri::async_runtime::block_on(change_document(&store, document.id, |document| {
                document.edit(3, 0, b"de", false)
            }))
            .unwrap();

        assert_eq!(changed.size, 5);
        assert!(changed.modified);
        assert!(changed.can_undo);
        assert_eq!(store.list().unwrap(), vec![changed]);
    }

    #[test]
    fn action_errors_leave_the_stored_info_unchanged() {
        let store = DocumentStore::default();
        let file = temp_file(b"abc");
        let document = open(&store, &file);

        let result =
            tauri::async_runtime::block_on(change_document(&store, document.id, |document| {
                document.edit(10, 0, b"x", false)
            }));

        assert!(result.is_err());
        assert_eq!(store.list().unwrap(), vec![document]);
    }
}
