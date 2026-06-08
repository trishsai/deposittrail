//! Deterministic fictional sample business ("Juniper Street Bakehouse").
//!
//! Owner: package B. This crate deliberately does not depend on `dt-core`, so the facts it
//! states are computed independently of the engine that is tested against them.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const DEFAULT_SEED: u32 = 20261217;
pub const BUSINESS_NAME: &str = "Juniper Street Bakehouse";
pub const AS_OF: &str = "2026-12-17";

#[derive(Debug, thiserror::Error)]
pub enum SampleError {
    #[error("the sample generator is not available in this build yet")]
    NotImplemented,
    #[error("could not write sample files: {0}")]
    Io(#[from] std::io::Error),
}

/// One generated source file, in the order it must be imported.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleFile {
    /// Relative to the output directory.
    pub path: String,
    /// A `SourceKind` wire name, such as `bank_csv`.
    pub source_kind: String,
    pub account_name: Option<String>,
    pub processor_key: Option<String>,
}

/// A planted situation the owner can verify.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub title: String,
    pub look_for: String,
    /// A `Section` wire name.
    pub section: String,
    /// Text that identifies the record after import: an external id, invoice or bill number.
    pub locator: Option<String>,
}

/// A number or statement tests can assert, computed by the generator itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fact {
    pub key: String,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub business_name: String,
    pub currency: String,
    pub timezone: String,
    pub as_of: String,
    pub files: Vec<SampleFile>,
    pub scenarios: Vec<Scenario>,
    pub facts: Vec<Fact>,
}

/// Write every source file under `out_dir` and describe them. Same seed, same bytes.
pub fn generate(_seed: u32, _out_dir: &Path) -> Result<Manifest, SampleError> {
    Err(SampleError::NotImplemented)
}
