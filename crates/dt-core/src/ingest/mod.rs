//! Import pipeline: detect, parse, map, normalise, save with full source traceability.
//!
//! Owner: package A.

use crate::api::types::{
    BusinessIdReq, IdReq, ImportBatch, ImportDetail, ImportGetReq, ImportInspectReq, ImportPlanReq,
    ImportPreview, ImportTemplate, ImportUndoReq, ImportUndoResult, Inspection, JobRef, Ok,
    TemplateSaveReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `import_inspect`. Stage a file; detect type, encoding, delimiter, header; suggest mapping; flag duplicates. Writes no records.
pub fn inspect(_ctx: &Ctx, _req: ImportInspectReq) -> ApiResult<Inspection> {
    Err(ApiError::NotImplemented("import_inspect"))
}

/// Op `import_preview`. Apply a mapping without saving: normalised rows and accepted/rejected/needs-review with reasons.
pub fn preview(_ctx: &Ctx, _req: ImportPlanReq) -> ApiResult<ImportPreview> {
    Err(ApiError::NotImplemented("import_preview"))
}

/// Op `import_commit`. Job: save file, rows and records; then run pipeline::after_import. Result: ImportSummary.
pub fn commit(_ctx: &Ctx, _req: ImportPlanReq) -> ApiResult<JobRef> {
    Err(ApiError::NotImplemented("import_commit"))
}

/// Op `import_list`. Import history.
pub fn list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<ImportBatch>> {
    Err(ApiError::NotImplemented("import_list"))
}

/// Op `import_get`. Row-level outcome of one batch, filterable and paginated.
pub fn get(_ctx: &Ctx, _req: ImportGetReq) -> ApiResult<ImportDetail> {
    Err(ApiError::NotImplemented("import_get"))
}

/// Op `import_undo`. Remove everything one batch created.
pub fn undo(_ctx: &Ctx, _req: ImportUndoReq) -> ApiResult<ImportUndoResult> {
    Err(ApiError::NotImplemented("import_undo"))
}

/// Op `template_list`. Saved and built-in mapping templates.
pub fn template_list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<ImportTemplate>> {
    Err(ApiError::NotImplemented("template_list"))
}

/// Op `template_save`. Create or update a mapping template.
pub fn template_save(_ctx: &Ctx, _req: TemplateSaveReq) -> ApiResult<ImportTemplate> {
    Err(ApiError::NotImplemented("template_save"))
}

/// Op `template_delete`. Delete a user template.
pub fn template_delete(_ctx: &Ctx, _req: IdReq) -> ApiResult<Ok> {
    Err(ApiError::NotImplemented("template_delete"))
}

pub mod csv;
pub mod detect;
pub mod mapping;
pub mod normalize;
pub mod ocr;
pub mod pdf;
pub mod profiles;

/// Inspect and commit one file synchronously with the suggested mapping plus `overrides`,
/// on the same code path as the UI. Used by the sample loader and `dt-cli`.
pub fn import_file(
    _ctx: &Ctx,
    _business_id: i64,
    _path: &std::path::Path,
    _source_kind: Option<crate::api::types::SourceKind>,
    _overrides: crate::api::types::ParseOptions,
) -> ApiResult<crate::api::types::ImportSummary> {
    Err(ApiError::NotImplemented("ingest.import_file"))
}
