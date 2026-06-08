//! Thin Tauri shell: one generic `call` command plus native dialogs and file reveal.
//! All logic is in `dt-core`.

use std::path::PathBuf;

use dt_core::Ctx;
use dt_core::api::{dispatch, resolve_file};
use dt_core::error::ErrorBody;
use serde_json::Value;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
async fn call(ctx: State<'_, Ctx>, op: String, args: Value) -> Result<Value, ErrorBody> {
    let ctx = ctx.inner().clone();
    tauri::async_runtime::spawn_blocking(move || dispatch(&ctx, &op, args))
        .await
        .map_err(|_| dt_core::ApiError::internal("the task stopped unexpectedly").body())?
        .map_err(|e| e.body())
}

#[tauri::command]
async fn pick_files(app: AppHandle, multiple: bool) -> Vec<PathBuf> {
    let dialog = app
        .dialog()
        .file()
        .add_filter("Statements and lists", &["csv", "tsv", "txt", "pdf", "png", "jpg", "jpeg"])
        .add_filter("All files", &["*"]);
    let picked = if multiple {
        dialog.blocking_pick_files().unwrap_or_default()
    } else {
        dialog.blocking_pick_file().into_iter().collect()
    };
    picked.into_iter().filter_map(|p| p.into_path().ok()).collect()
}

#[tauri::command]
async fn pick_save_path(app: AppHandle, default_name: String) -> Option<PathBuf> {
    app.dialog().file().set_file_name(default_name).blocking_save_file()?.into_path().ok()
}

#[tauri::command]
fn reveal_file(app: AppHandle, path: PathBuf) -> Result<(), String> {
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
}

/// `dtfile://localhost/<relative path>`: page images and exports from the data directory.
fn serve_file(app: &AppHandle, uri_path: &str) -> tauri::http::Response<Vec<u8>> {
    let relative = percent_decode(uri_path.trim_start_matches('/'));
    let file = app.try_state::<Ctx>().and_then(|ctx| resolve_file(&ctx.data_dir, &relative));
    let found = file.and_then(|p| std::fs::read(&p).ok().map(|bytes| (p, bytes)));
    let (status, kind, body) = match found {
        Some((p, bytes)) => {
            let kind = match p.extension().and_then(|e| e.to_str()) {
                Some("png") => "image/png",
                Some("pdf") => "application/pdf",
                _ => "application/octet-stream",
            };
            (200, kind, bytes)
        }
        None => (404, "text/plain", Vec::new()),
    };
    let mut response = tauri::http::Response::new(body);
    *response.status_mut() =
        tauri::http::StatusCode::from_u16(status).unwrap_or(tauri::http::StatusCode::NOT_FOUND);
    response.headers_mut().insert("content-type", tauri::http::HeaderValue::from_static(kind));
    response
}

/// `convertFileSrc` percent-encodes the whole path, separators included.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("dtfile", |ctx, request| {
            serve_file(ctx.app_handle(), request.uri().path())
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(Ctx::open(&dir)?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, pick_files, pick_save_path, reveal_file])
        .run(tauri::generate_context!())
        .expect("DepositTrail failed to start");
}
