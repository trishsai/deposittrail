//! The single API surface: `dispatch(ctx, op, args)`.
//!
//! `types` holds every wire type; `ops` is the registry. Both Tauri and the dev bridge call
//! only this.

use std::path::{Component, Path, PathBuf};

pub mod ops;
pub mod types;

pub use ops::{OP_NAMES, dispatch};

/// Resolve a path such as `pages/12/1.png` (as returned by `pdf_page`) inside the data
/// directory. Only files under `pages/` and `exports/` are ever served.
pub fn resolve_file(data_dir: &Path, relative: &str) -> Option<PathBuf> {
    let rel = Path::new(relative);
    let mut parts = rel.components();
    let allowed =
        matches!(parts.next(), Some(Component::Normal(p)) if p == "pages" || p == "exports");
    if !allowed || relative.contains('\\') || !parts.all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let full = data_dir.join(rel).canonicalize().ok()?;
    let root = data_dir.canonicalize().ok()?;
    (full.starts_with(root) && full.is_file()).then_some(full)
}
