//! Wire types. Each file is owned by the package that implements its ops; changes must be
//! additive. After editing, regenerate the TypeScript with
//! `UPDATE_TYPES=1 cargo test -p dt-core --test contract`.
//!
//! Conventions: field names are snake_case on the wire; enums are snake_case strings; dates are
//! `YYYY-MM-DD`; money is [`Money`]; ids are integers; `Option` is `null`.

/// Derives the wire traits for a group of types.
macro_rules! dto {
    ($($item:item)*) => {
        $(
            #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ts_rs::TS)]
            #[serde(rename_all = "snake_case")]
            #[ts(export_to = "types.ts")]
            $item
        )*
    };
}

mod agent;
mod business;
mod cash;
mod categories;
mod chargebacks;
mod common;
mod dashboard;
mod fees;
mod imports;
mod money_in;
mod payables;
mod receivables;
mod recurring;
mod transactions;

pub use agent::*;
pub use business::*;
pub use cash::*;
pub use categories::*;
pub use chargebacks::*;
pub use common::*;
pub use dashboard::*;
pub use fees::*;
pub use imports::*;
pub use money_in::*;
pub use payables::*;
pub use receivables::*;
pub use recurring::*;
pub use transactions::*;

pub use crate::dates::{DateOrder, IsoDate};
pub use crate::error::{ErrorBody, ErrorCode};
pub use crate::money::{Money, NumberStyle};
