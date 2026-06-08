//! Column mapping suggestion and templates. Owner: package A.

use crate::api::types::{FieldMapping, SourceKind};
use crate::error::{ApiError, ApiResult};

/// Suggest a column for each target field, with confidence and alternatives.
pub fn suggest(
    _kind: SourceKind,
    _columns: &[String],
    _sample_rows: &[Vec<String>],
) -> ApiResult<Vec<FieldMapping>> {
    Err(ApiError::NotImplemented("ingest.suggest"))
}
