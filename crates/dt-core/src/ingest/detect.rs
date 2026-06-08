//! What kind of file is this? Owner: package A.

use crate::api::types::SourceKind;
use crate::error::{ApiError, ApiResult};

pub struct Detection {
    pub kind: SourceKind,
    pub confidence_ppm: i64,
    /// Plain-language evidence, shown to the owner.
    pub reasons: Vec<String>,
}

pub fn detect(_file_name: &str, _bytes: &[u8]) -> ApiResult<Detection> {
    Err(ApiError::NotImplemented("ingest.detect"))
}
