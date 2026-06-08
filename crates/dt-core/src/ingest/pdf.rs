//! PDF text, page rasters and fields awaiting confirmation. OCR (ingest::ocr) runs only on demand.
//!
//! Owner: package A.

use crate::api::types::{PdfConfirmReq, PdfField, PdfFieldsReq, PdfPage, PdfPageReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `pdf_page`. Rasterise one page to pages/<file>/<n>.png and return its size.
pub fn page(_ctx: &Ctx, _req: PdfPageReq) -> ApiResult<PdfPage> {
    Err(ApiError::NotImplemented("pdf_page"))
}

/// Op `pdf_fields`. Extracted fields with their regions and confirmation state.
pub fn fields(_ctx: &Ctx, _req: PdfFieldsReq) -> ApiResult<Vec<PdfField>> {
    Err(ApiError::NotImplemented("pdf_fields"))
}

/// Op `pdf_confirm_field`. Confirm, correct or reject a field; updates what depends on it.
pub fn confirm_field(_ctx: &Ctx, _req: PdfConfirmReq) -> ApiResult<PdfField> {
    Err(ApiError::NotImplemented("pdf_confirm_field"))
}
