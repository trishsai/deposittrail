//! Which files the window may ask the core to read or write: only ones the owner picked in a
//! native dialog or dropped on the window, plus the app's own data folder where noted.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use dt_core::ApiError;
use serde_json::Value;

/// Paths the owner has chosen since the app started. Never filled from the page.
#[derive(Default)]
pub struct Picked(Mutex<HashSet<PathBuf>>);

/// The path with its folder's symlinks resolved, which is how the core reports what it wrote.
fn resolved(path: &Path) -> Option<PathBuf> {
    Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?))
}

fn within(path: &Path, folder: &Path) -> bool {
    matches!((path.canonicalize(), folder.canonicalize()), (Ok(p), Ok(f)) if p.starts_with(&f))
}

impl Picked {
    pub fn allow(&self, path: &Path) {
        let mut set = self.0.lock().unwrap_or_else(|e| e.into_inner());
        set.extend(resolved(path));
        set.insert(path.to_path_buf());
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).contains(path)
    }

    /// Whether `path` may be shown in Finder or Explorer.
    pub fn may_reveal(&self, path: &Path, data_dir: &Path) -> bool {
        self.contains(path) || within(path, data_dir)
    }

    /// Refuse an op whose file arguments the owner did not choose. File arguments are `path`,
    /// `dest_path` and `source.path`.
    pub fn check(&self, args: &Value, data_dir: &Path) -> Result<(), ApiError> {
        // A list would fill a request's fields by position and slip past the checks by name.
        let object = match args {
            Value::Null => return Ok(()),
            Value::Object(object) => object,
            _ => return Err(ApiError::invalid("the request is not in the expected form")),
        };
        let source = match object.get("source") {
            None | Some(Value::Null) => None,
            Some(Value::Object(source)) => Some(source),
            Some(_) => return Err(ApiError::invalid("the request is not in the expected form")),
        };
        let refuse = || ApiError::invalid("choose the file with the file dialog, or drop it in");
        for (object, key) in [(Some(object), "path"), (Some(object), "dest_path"), (source, "path")]
        {
            let Some(text) = object.and_then(|o| o.get(key)).and_then(Value::as_str) else {
                continue;
            };
            let path = Path::new(text);
            // Restoring one of the app's own safety copies needs no dialog.
            let own_copy = key == "path" && within(path, &data_dir.join("safety"));
            if !text.is_empty() && !self.contains(path) && !own_copy {
                return Err(refuse());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_chosen_files_get_through() {
        let data = std::env::temp_dir().join(format!("dt-paths-{}", std::process::id()));
        let safety = data.join("safety");
        std::fs::create_dir_all(&safety).unwrap_or_default();
        std::fs::write(safety.join("copy.dtbackup"), "x").unwrap_or_default();
        let picked = Picked::default();
        picked.allow(Path::new("/chosen/statement.csv"));
        let ok = |v: Value| picked.check(&v, &data).is_ok();

        assert!(ok(json!({ "path": "/chosen/statement.csv" })));
        assert!(ok(json!({ "source": { "kind": "path", "path": "/chosen/statement.csv" } })));
        assert!(ok(json!({ "business_id": 1, "dest_path": null })));
        assert!(ok(Value::Null));
        assert!(ok(json!({ "path": safety.join("copy.dtbackup") })));

        assert!(!ok(json!({ "path": "/etc/hosts" })));
        assert!(!ok(json!({ "dest_path": "/chosen/other.zip" })));
        assert!(!ok(json!({ "source": { "kind": "path", "path": "/etc/hosts" } })));
        assert!(!ok(json!({ "dest_path": safety.join("copy.dtbackup") })));
        assert!(!ok(json!({ "path": safety.join("../../outside") })));
        assert!(!ok(json!(["/etc/hosts", "passphrase"])));
        assert!(!ok(json!({ "business_id": 1, "source": ["path", "/etc/hosts"] })));
        assert!(!picked.may_reveal(Path::new("/etc/hosts"), &data));
        std::fs::remove_dir_all(&data).unwrap_or_default();
    }
}
