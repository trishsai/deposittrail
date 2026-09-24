//! DepositTrail core: all financial logic. No Tauri dependency.
//!
//! See docs/ARCHITECTURE.md for which package owns which file.

pub mod agent;
pub mod api;
pub mod audit;
pub mod brief;
pub mod business;
pub mod cash;
pub mod categories;
pub mod chargebacks;
pub mod context;
pub mod dashboard;
pub mod dates;
pub mod db;
pub mod error;
pub mod exceptions;
pub mod fees;
pub mod ingest;
pub mod jobs;
pub mod matching;
pub mod migrations;
pub mod money;
pub mod payables;
pub mod pipeline;
pub mod portability;
pub mod receivables;
pub mod recipes;
pub mod recurring;
pub mod rules;
pub mod sample;
pub mod settings;
pub mod shared;
pub mod support;
pub mod transactions;

pub use context::Ctx;
pub use error::{ApiError, ApiResult};
