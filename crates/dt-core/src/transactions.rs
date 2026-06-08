//! Transaction tables, drill row sets and search.
//!
//! Owner: package E.

use crate::api::types::{RowPage, RowsQueryReq, SearchReq, SearchResults, TransactionsListReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `transactions_list`. Bank transactions, keyset paginated, sorted and filtered.
pub fn list(_ctx: &Ctx, _req: TransactionsListReq) -> ApiResult<RowPage> {
    Err(ApiError::NotImplemented("transactions_list"))
}

/// Op `rows_query`. The exact rows behind any figure (see RowSet).
pub fn rows_query(_ctx: &Ctx, _req: RowsQueryReq) -> ApiResult<RowPage> {
    Err(ApiError::NotImplemented("rows_query"))
}

/// Op `search`. Search across all record kinds.
pub fn search(_ctx: &Ctx, _req: SearchReq) -> ApiResult<SearchResults> {
    Err(ApiError::NotImplemented("search"))
}
