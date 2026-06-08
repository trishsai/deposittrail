//! Exporting a business's data.
//!
//! Owner: package F.

use crate::api::types::{ExportBusinessReq, ExportResult};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `export_business`. Zip of every table for one business plus original files.
pub fn export_business(_ctx: &Ctx, _req: ExportBusinessReq) -> ApiResult<ExportResult> {
    Err(ApiError::NotImplemented("export_business"))
}
