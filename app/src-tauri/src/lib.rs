//! Thin Tauri shell: one generic `call` command plus native dialogs, file drops and file
//! reveal. All logic is in `dt-core`; the shell only limits which files the page can name.

mod paths;
#[cfg(feature = "perf")]
mod perf;

use std::path::{Path, PathBuf};

use dt_core::Ctx;
use dt_core::api::{dispatch, resolve_file};
use dt_core::error::ErrorBody;
use paths::Picked;
use serde_json::Value;
use tauri::{AppHandle, DragDropEvent, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;

#[tauri::command]
async fn call(
    ctx: State<'_, Ctx>,
    picked: State<'_, Picked>,
    op: String,
    args: Value,
) -> Result<Value, ErrorBody> {
    picked.check(&args, &ctx.data_dir).map_err(|e| e.body())?;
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
        .add_filter(
            "Statements and lists",
            &["csv", "tsv", "txt", "pdf", "png", "jpg", "jpeg", "dtbackup"],
        )
        .add_filter("All files", &["*"]);
    let picked = if multiple {
        dialog.blocking_pick_files().unwrap_or_default()
    } else {
        dialog.blocking_pick_file().into_iter().collect()
    };
    let paths: Vec<PathBuf> = picked.into_iter().filter_map(|p| p.into_path().ok()).collect();
    paths.iter().for_each(|p| app.state::<Picked>().allow(p));
    paths
}

#[tauri::command]
async fn pick_save_path(app: AppHandle, default_name: String) -> Option<PathBuf> {
    let path =
        app.dialog().file().set_file_name(default_name).blocking_save_file()?.into_path().ok()?;
    app.state::<Picked>().allow(&path);
    Some(path)
}

#[tauri::command]
fn reveal_file(app: AppHandle, path: PathBuf) -> Result<(), String> {
    if !app.state::<Picked>().may_reveal(&path, &app.state::<Ctx>().data_dir) {
        return Err("DepositTrail can only show files it wrote or you chose".into());
    }
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
}

/// `dtfile://localhost/<relative path>`: page images and exports from the data directory.
fn serve_file(app: &AppHandle, uri_path: &str) -> tauri::http::Response<Vec<u8>> {
    let relative = percent_decode(uri_path.trim_start_matches('/'));
    #[cfg(feature = "perf")]
    if let Some(line) = relative.strip_prefix("perf/") {
        perf::record(line);
        return tauri::http::Response::new(Vec::new());
    }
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

/// `DEPOSITTRAIL_DATA_DIR` if set to a full path, otherwise the per-user app data folder.
fn data_dir(app: &tauri::App) -> tauri::Result<PathBuf> {
    match std::env::var_os("DEPOSITTRAIL_DATA_DIR").map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => Ok(dir),
        _ => app.path().app_data_dir(),
    }
}

/// Windows has no file modes: replace the folder's inherited access list with this user and
/// the system account. The per-user profile already restricts it if this cannot be done.
#[cfg(windows)]
fn owner_only(dir: &Path) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let (Ok(domain), Ok(user), Some(root)) =
        (std::env::var("USERDOMAIN"), std::env::var("USERNAME"), std::env::var_os("SystemRoot"))
    else {
        return;
    };
    let _ = std::process::Command::new(Path::new(&root).join("System32").join("icacls.exe"))
        .arg(dir)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{domain}\\{user}:(OI)(CI)F"))
        .arg("*S-1-5-18:(OI)(CI)F")
        .creation_flags(NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn owner_only(_dir: &Path) {
    // `Ctx::open` already sets owner-only modes.
}

pub fn run() {
    let builder = tauri::Builder::default()
        // Must be first: a second launch brings the running window forward and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    #[cfg(feature = "perf")]
    let builder = builder.plugin(perf::plugin());
    let app = builder
        .manage(Picked::default())
        .on_window_event(|window, event| {
            // The system reports the drop; the page cannot make one up.
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                paths.iter().for_each(|p| window.state::<Picked>().allow(p));
            }
        })
        .register_uri_scheme_protocol("dtfile", |ctx, request| {
            serve_file(ctx.app_handle(), request.uri().path())
        })
        .setup(|app| {
            // Measuring only: the runner's import file counts as one the owner dropped.
            #[cfg(feature = "perf")]
            if let Some(file) = std::env::var_os("DEPOSITTRAIL_PERF_FILE") {
                app.state::<Picked>().allow(Path::new(&file));
            }
            let dir = data_dir(app)?;
            let ctx = Ctx::open(&dir)?;
            owner_only(&dir);
            app.manage(ctx);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, pick_files, pick_save_path, reveal_file])
        .build(tauri::generate_context!())
        .expect("DepositTrail failed to start");
    app.run(|_app, event| {
        if let RunEvent::Exit = event {
            // Unload the model and stop the runtime if this app started it.
            dt_core::agent::ollama::release();
        }
    });
}
