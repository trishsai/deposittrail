//! Transaction tables, drill row sets and search.
//!
//! Owner: package E.

use crate::api::types::{
    RowPage, RowSet, RowsQueryReq, SearchReq, SearchResults, TransactionsListReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `transactions_list`. Bank transactions, keyset paginated, sorted and filtered.
pub fn list(_ctx: &Ctx, _req: TransactionsListReq) -> ApiResult<RowPage> {
    Err(ApiError::NotImplemented("transactions_list"))
}

/// Op `rows_query`. The exact rows behind any figure (see RowSet). Each set is answered by
/// the module that computes the figure; the remaining arms are package E's.
pub fn rows_query(ctx: &Ctx, req: RowsQueryReq) -> ApiResult<RowPage> {
    use RowSet as S;
    ctx.db.read(|c| match &req.query {
        S::Unexplained { .. } | S::Explained { .. } | S::Payout { .. } => {
            crate::matching::rows(c, &req)
        }
        S::Fees { .. } | S::CardVolume { .. } => crate::fees::rows(c, &req),
        S::Category { .. } | S::Spending { .. } => crate::categories::rows(c, &req),
        S::ReceivablesBucket { .. } | S::CustomerInvoices { .. } => {
            crate::receivables::rows(c, &req)
        }
        S::VendorBills { .. } => crate::payables::rows(c, &req),
        S::Recurring { .. } => crate::recurring::rows(c, &req),
        S::CashAvailable
        | S::ComingIn
        | S::DueSoon { .. }
        | S::CashMovement { .. }
        | S::BankTransactions { .. }
        | S::Sales { .. }
        | S::Refunds { .. }
        | S::Week { .. }
        | S::BridgeStep { .. }
        | S::Records { .. } => Err(ApiError::NotImplemented("rows_query")),
    })
}

/// Op `search`. Search across all record kinds.
pub fn search(_ctx: &Ctx, _req: SearchReq) -> ApiResult<SearchResults> {
    Err(ApiError::NotImplemented("search"))
}
