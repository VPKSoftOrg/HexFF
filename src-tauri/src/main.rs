#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // A copy of the executable started to relaunch the app after an update does only that.
    if app_lib::relaunch::run_watcher_if_requested() {
        return;
    }
    app_lib::run();
}
