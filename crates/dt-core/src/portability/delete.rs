//! Deleting a business's local data.
//!
//! Owner: package F.

use crate::api::types::{DeleteBusinessReq, Ok};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `delete_business_data`. Delete the business, its rows and its stored files; needs the exact name.
pub fn delete_business(_ctx: &Ctx, _req: DeleteBusinessReq) -> ApiResult<Ok> {
    Err(ApiError::NotImplemented("delete_business_data"))
}
