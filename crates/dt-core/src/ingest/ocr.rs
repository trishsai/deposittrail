//! OCR through the operating system (macOS Vision, Windows.Media.Ocr), on demand only.
//! Owner: package A.

use crate::api::types::Region;
use crate::error::{ApiError, ApiResult};

pub struct TextBox {
    pub text: String,
    pub region: Region,
    pub confidence_ppm: i64,
}

pub fn recognize(_image: &std::path::Path) -> ApiResult<Vec<TextBox>> {
    Err(ApiError::NotImplemented("ingest.ocr"))
}
