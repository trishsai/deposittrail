//! Chargeback casebook.
//!
//! Owner: package D.

use crate::api::types::{
    ChargebackDetail, ChargebackSummary, ChargebacksListReq, EvidenceAttachReq, EvidenceDetachReq,
    ExportResult, IdReq, PacketExportReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `chargebacks_list`. Disputes with deadline and evidence completion.
pub fn list(_ctx: &Ctx, _req: ChargebacksListReq) -> ApiResult<Vec<ChargebackSummary>> {
    Err(ApiError::NotImplemented("chargebacks_list"))
}

/// Op `chargeback_get`. Evidence checklist and related records.
pub fn get(_ctx: &Ctx, _req: IdReq) -> ApiResult<ChargebackDetail> {
    Err(ApiError::NotImplemented("chargeback_get"))
}

/// Op `chargeback_evidence_attach`. Attach a record or file as evidence.
pub fn evidence_attach(_ctx: &Ctx, _req: EvidenceAttachReq) -> ApiResult<ChargebackDetail> {
    Err(ApiError::NotImplemented("chargeback_evidence_attach"))
}

/// Op `chargeback_evidence_detach`. Remove attached evidence.
pub fn evidence_detach(_ctx: &Ctx, _req: EvidenceDetachReq) -> ApiResult<ChargebackDetail> {
    Err(ApiError::NotImplemented("chargeback_evidence_detach"))
}

/// Op `chargeback_packet_export`. Organised evidence packet for manual submission.
pub fn packet_export(_ctx: &Ctx, _req: PacketExportReq) -> ApiResult<ExportResult> {
    Err(ApiError::NotImplemented("chargeback_packet_export"))
}
