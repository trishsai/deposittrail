//! Processor-fee X-ray.
//!
//! Owner: package D.

use crate::api::types::{
    Avail, BusinessIdReq, Contract, ContractComparison, ContractGetReq, ContractPdfReq,
    ContractSetReq, ExportResult, FeeComponent, FeeExportReq, FeeIncrease, FeeLineItemsReq,
    FeesOverview, FeesReq, IdReq, NewFeeName, Offer, OfferComparison, OfferSaveReq,
    OffersCompareReq, Ok, PdfField, RowPage,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `fees_overview`. Effective rate, totals, history and per-processor summary.
pub fn overview(_ctx: &Ctx, _req: FeesReq) -> ApiResult<Avail<FeesOverview>> {
    Err(ApiError::NotImplemented("fees_overview"))
}

/// Op `fees_components`. Fees broken down by kind.
pub fn components(_ctx: &Ctx, _req: FeesReq) -> ApiResult<Vec<FeeComponent>> {
    Err(ApiError::NotImplemented("fees_components"))
}

/// Op `fees_line_items`. Individual fee rows.
pub fn line_items(_ctx: &Ctx, _req: FeeLineItemsReq) -> ApiResult<RowPage> {
    Err(ApiError::NotImplemented("fees_line_items"))
}

/// Op `fees_new_names`. Fee names first seen in the period.
pub fn new_names(_ctx: &Ctx, _req: FeesReq) -> ApiResult<Vec<NewFeeName>> {
    Err(ApiError::NotImplemented("fees_new_names"))
}

/// Op `fees_unusual_increases`. Fees that rose beyond the stated rule.
pub fn unusual_increases(_ctx: &Ctx, _req: FeesReq) -> ApiResult<Vec<FeeIncrease>> {
    Err(ApiError::NotImplemented("fees_unusual_increases"))
}

/// Op `fees_contract_get`. Expected rates for a processor.
pub fn contract_get(_ctx: &Ctx, _req: ContractGetReq) -> ApiResult<Option<Contract>> {
    Err(ApiError::NotImplemented("fees_contract_get"))
}

/// Op `fees_contract_set`. Save expected rates.
pub fn contract_set(_ctx: &Ctx, _req: ContractSetReq) -> ApiResult<Contract> {
    Err(ApiError::NotImplemented("fees_contract_set"))
}

/// Op `fees_contract_compare`. Expected against observed charges, with calculations.
pub fn contract_compare(_ctx: &Ctx, _req: FeesReq) -> ApiResult<Avail<ContractComparison>> {
    Err(ApiError::NotImplemented("fees_contract_compare"))
}

/// Op `fees_contract_pdf_fields`. Rates read from an imported contract PDF, to confirm.
pub fn contract_pdf_fields(_ctx: &Ctx, _req: ContractPdfReq) -> ApiResult<Vec<PdfField>> {
    Err(ApiError::NotImplemented("fees_contract_pdf_fields"))
}

/// Op `fees_offers_list`. Competing quotes entered by the owner.
pub fn offers_list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<Offer>> {
    Err(ApiError::NotImplemented("fees_offers_list"))
}

/// Op `fees_offer_save`. Create or update a quote.
pub fn offer_save(_ctx: &Ctx, _req: OfferSaveReq) -> ApiResult<Offer> {
    Err(ApiError::NotImplemented("fees_offer_save"))
}

/// Op `fees_offer_delete`. Delete a quote.
pub fn offer_delete(_ctx: &Ctx, _req: IdReq) -> ApiResult<Ok> {
    Err(ApiError::NotImplemented("fees_offer_delete"))
}

/// Op `fees_offers_compare`. Estimate quotes against the actual transaction mix.
pub fn offers_compare(_ctx: &Ctx, _req: OffersCompareReq) -> ApiResult<Avail<OfferComparison>> {
    Err(ApiError::NotImplemented("fees_offers_compare"))
}

/// Op `fees_review_export`. Source-backed fee review to send to the processor.
pub fn review_export(_ctx: &Ctx, _req: FeeExportReq) -> ApiResult<ExportResult> {
    Err(ApiError::NotImplemented("fees_review_export"))
}

/// Rows for the Fees and CardVolume row sets, called by `transactions::rows_query`. Keeping this next to
/// the figure it explains keeps the two equal.
pub fn rows(
    _conn: &rusqlite::Connection,
    _req: &crate::api::types::RowsQueryReq,
) -> ApiResult<crate::api::types::RowPage> {
    Err(ApiError::NotImplemented("fees.rows"))
}
