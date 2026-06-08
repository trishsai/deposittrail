//! Encoding, delimiter and header detection; bounded-memory row reading. Owner: package A.
//!
//! Add `csv` and `encoding_rs` from the workspace dependencies.

use crate::api::types::ParseOptions;
use crate::error::{ApiError, ApiResult};

pub struct Dialect {
    pub encoding: String,
    pub delimiter: u8,
    /// 1-based; 0 means no header row.
    pub header_row: u32,
}

pub struct RawRow {
    /// 1-based line in the original file.
    pub row_number: i64,
    pub cells: Vec<String>,
}

pub fn sniff(_bytes: &[u8], _options: &ParseOptions) -> ApiResult<Dialect> {
    Err(ApiError::NotImplemented("ingest.sniff"))
}

/// Stream rows to `each` without holding the file's rows in memory.
pub fn for_each_row(
    _path: &std::path::Path,
    _dialect: &Dialect,
    _each: &mut dyn FnMut(RawRow) -> ApiResult<()>,
) -> ApiResult<()> {
    Err(ApiError::NotImplemented("ingest.for_each_row"))
}
