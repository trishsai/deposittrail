//! Editable matching rules learned from approved behaviour only.
//!
//! Owner: package C.

use crate::api::types::{BusinessIdReq, MatchRule, MatchRuleDisableReq, MatchRuleUpdateReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `match_rules_list`. Learned and explicit matching rules.
pub fn list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<MatchRule>> {
    Err(ApiError::NotImplemented("match_rules_list"))
}

/// Op `match_rules_update`. Edit a rule.
pub fn update(_ctx: &Ctx, _req: MatchRuleUpdateReq) -> ApiResult<MatchRule> {
    Err(ApiError::NotImplemented("match_rules_update"))
}

/// Op `match_rules_disable`. Disable or re-enable a rule.
pub fn disable(_ctx: &Ctx, _req: MatchRuleDisableReq) -> ApiResult<MatchRule> {
    Err(ApiError::NotImplemented("match_rules_disable"))
}
