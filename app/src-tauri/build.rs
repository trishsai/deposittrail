use std::path::Path;

/// On drives that cannot store Mac file attributes (exFAT, network shares) macOS adds a `._name`
/// file beside each file, and Tauri would try to read those as configuration.
fn remove_sidecars(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with("._") {
            let _ = std::fs::remove_file(path);
        } else if path.is_dir() {
            remove_sidecars(&path);
        }
    }
}

fn main() {
    for dir in ["permissions", "capabilities", "icons"] {
        remove_sidecars(Path::new(dir));
    }
    let commands = &["call", "pick_files", "pick_save_path", "reveal_file"];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri build script failed");
}
