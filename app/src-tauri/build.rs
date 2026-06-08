fn main() {
    let commands = &["call", "pick_files", "pick_save_path", "reveal_file"];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri build script failed");
}
