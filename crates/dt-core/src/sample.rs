//! The fictional sample business: generate files, then import them through the normal path.
//!
//! Owner: package B.

use crate::api::types::{BusinessIdReq, JobRef, LoadSampleReq, TourScenario};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `load_sample`. Job: generate the sample files and import them. Result: LoadSampleResult.
pub fn load(_ctx: &Ctx, _req: LoadSampleReq) -> ApiResult<JobRef> {
    Err(ApiError::NotImplemented("load_sample"))
}

/// Op `sample_tour`. Scenarios to verify, each with where to look.
pub fn tour(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<TourScenario>> {
    Err(ApiError::NotImplemented("sample_tour"))
}

/// Seed used when `load_sample` gets none.
pub use dt_sample::DEFAULT_SEED;
