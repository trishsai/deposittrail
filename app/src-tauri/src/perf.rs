//! Measuring hook, compiled only with the `perf` feature; no released build has it.
//! `scripts/perf/run.py` gives the page a script to drive itself with, and the script reports
//! back as requests for `dtfile://localhost/perf/...`, which are written to a file.

use std::io::Write;

use tauri::Runtime;
use tauri::plugin::TauriPlugin;

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let script = std::env::var_os("DEPOSITTRAIL_PERF_SCRIPT")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    tauri::plugin::Builder::new("perf").js_init_script(script).build()
}

pub fn record(line: &str) {
    let Some(path) = std::env::var_os("DEPOSITTRAIL_PERF_OUT") else { return };
    if let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(out, "{line}");
    }
}
