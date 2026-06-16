//! Categories, rules and spending.
//!
//! Owner: package D.

use crate::api::types::{
    Avail, BusinessIdReq, Category, CategoryAssignReq, CategoryAssignResult, CategoryCreateReq,
    CategoryDetail, CategoryDetailReq, CategoryRule, CategoryRuleSaveReq, CategoryUpdateReq, IdReq,
    Ok, Spending, SpendingReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `categories_list`. Categories with colours.
pub fn list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<Category>> {
    Err(ApiError::NotImplemented("categories_list"))
}

/// Op `category_create`. Add a custom category.
pub fn create(_ctx: &Ctx, _req: CategoryCreateReq) -> ApiResult<Category> {
    Err(ApiError::NotImplemented("category_create"))
}

/// Op `category_update`. Rename or recolour.
pub fn update(_ctx: &Ctx, _req: CategoryUpdateReq) -> ApiResult<Category> {
    Err(ApiError::NotImplemented("category_update"))
}

/// Op `spending_get`. Spending by category over a period.
pub fn spending(_ctx: &Ctx, _req: SpendingReq) -> ApiResult<Avail<Spending>> {
    Err(ApiError::NotImplemented("spending_get"))
}

/// Op `category_detail`. One category: trend, merchants and rows.
pub fn detail(_ctx: &Ctx, _req: CategoryDetailReq) -> ApiResult<CategoryDetail> {
    Err(ApiError::NotImplemented("category_detail"))
}

/// Op `category_assign`. Set the category of rows, optionally learning a rule.
pub fn assign(_ctx: &Ctx, _req: CategoryAssignReq) -> ApiResult<CategoryAssignResult> {
    Err(ApiError::NotImplemented("category_assign"))
}

/// Op `category_rules_list`. Categorisation rules.
pub fn rules_list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<CategoryRule>> {
    Err(ApiError::NotImplemented("category_rules_list"))
}

/// Op `category_rule_save`. Create or update a rule.
pub fn rule_save(_ctx: &Ctx, _req: CategoryRuleSaveReq) -> ApiResult<CategoryRule> {
    Err(ApiError::NotImplemented("category_rule_save"))
}

/// Op `category_rule_delete`. Delete a rule.
pub fn rule_delete(_ctx: &Ctx, _req: IdReq) -> ApiResult<Ok> {
    Err(ApiError::NotImplemented("category_rule_delete"))
}

/// Categorise uncategorised bank transactions from the enabled rules (never overrides an
/// owner's choice). Returns the number changed. Called by `pipeline::after_import`.
pub fn apply_rules(_conn: &rusqlite::Connection, _business_id: i64) -> ApiResult<usize> {
    Err(ApiError::NotImplemented("categories.apply_rules"))
}

/// Rows for the Category and Spending row sets, called by `transactions::rows_query`. Keeping this next to
/// the figure it explains keeps the two equal.
pub fn rows(
    _conn: &rusqlite::Connection,
    _req: &crate::api::types::RowsQueryReq,
) -> ApiResult<crate::api::types::RowPage> {
    Err(ApiError::NotImplemented("categories.rows"))
}
