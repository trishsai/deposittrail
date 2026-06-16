//! Vendor bills, duplicates, credits, three-way match, price drift.
//!
//! Owner: package D.

use crate::api::types::{
    Avail, BillDecideReq, BillDecision, BillDetail, BillList, BillsListReq, BusinessIdReq,
    CreditRow, DuplicateGroup, IdReq, PriceChange, ProductImpact, ProductImpactReq, ReorderRow,
    Surcharge, ThreeWay, ThreeWayReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `bills_list`. Vendor bills with flags.
pub fn bills_list(_ctx: &Ctx, _req: BillsListReq) -> ApiResult<BillList> {
    Err(ApiError::NotImplemented("bills_list"))
}

/// Op `bill_get`. Lines, payments, sources and fields.
pub fn bill_get(_ctx: &Ctx, _req: IdReq) -> ApiResult<BillDetail> {
    Err(ApiError::NotImplemented("bill_get"))
}

/// Op `bill_approve`. Owner approves a bill for payment (does not pay).
pub fn bill_approve(_ctx: &Ctx, _req: BillDecideReq) -> ApiResult<BillDecision> {
    Err(ApiError::NotImplemented("bill_approve"))
}

/// Op `bill_unapprove`. Withdraw approval.
pub fn bill_unapprove(_ctx: &Ctx, _req: BillDecideReq) -> ApiResult<BillDecision> {
    Err(ApiError::NotImplemented("bill_unapprove"))
}

/// Op `bill_duplicates`. Probable duplicate bills, card charges and double payments.
pub fn duplicates(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<DuplicateGroup>> {
    Err(ApiError::NotImplemented("bill_duplicates"))
}

/// Op `credits_outstanding`. Vendor credits not yet applied.
pub fn credits_outstanding(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<CreditRow>> {
    Err(ApiError::NotImplemented("credits_outstanding"))
}

/// Op `bill_three_way`. Purchase order, receiving and bill compared.
pub fn three_way(_ctx: &Ctx, _req: ThreeWayReq) -> ApiResult<Avail<ThreeWay>> {
    Err(ApiError::NotImplemented("bill_three_way"))
}

/// Op `price_changes`. Unit price changes per base unit, including pack-size changes.
pub fn price_changes(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<PriceChange>> {
    Err(ApiError::NotImplemented("price_changes"))
}

/// Op `surcharges`. New or changed delivery, fuel and other surcharges.
pub fn surcharges(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<Surcharge>> {
    Err(ApiError::NotImplemented("surcharges"))
}

/// Op `product_impact`. Supplier price changes by product.
pub fn product_impact(_ctx: &Ctx, _req: ProductImpactReq) -> ApiResult<Avail<Vec<ProductImpact>>> {
    Err(ApiError::NotImplemented("product_impact"))
}

/// Op `reorder_view`. Stock cover and reorder cash, only from imported inventory and sales.
pub fn reorder_view(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Avail<Vec<ReorderRow>>> {
    Err(ApiError::NotImplemented("reorder_view"))
}

/// Rows for the VendorBills row sets, called by `transactions::rows_query`. Keeping this next to
/// the figure it explains keeps the two equal.
pub fn rows(
    _conn: &rusqlite::Connection,
    _req: &crate::api::types::RowsQueryReq,
) -> ApiResult<crate::api::types::RowPage> {
    Err(ApiError::NotImplemented("payables.rows"))
}
