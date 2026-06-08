//! Morning brief: SQL facts first, model wording optional.
//!
//! Owner: package E.

use crate::api::types::{Brief, BriefReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `brief_get`. Morning brief facts and rule text; optional validated AI wording.
pub fn get(_ctx: &Ctx, _req: BriefReq) -> ApiResult<Brief> {
    Err(ApiError::NotImplemented("brief_get"))
}
