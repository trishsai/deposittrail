//! Turn mapped rows into records. Original text is kept in `source_rows`; nothing is guessed:
//! an unreadable or ambiguous value makes the row rejected or needs-review. Owner: package A.

use crate::api::types::{ColumnAssignment, ParseOptions, PreviewRow, SourceKind};
use crate::error::{ApiError, ApiResult};
use crate::ingest::csv::RawRow;

pub fn preview_row(
    _kind: SourceKind,
    _columns: &[String],
    _mapping: &[ColumnAssignment],
    _options: &ParseOptions,
    _row: &RawRow,
) -> ApiResult<PreviewRow> {
    Err(ApiError::NotImplemented("ingest.preview_row"))
}
