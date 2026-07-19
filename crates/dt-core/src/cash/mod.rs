//! Cash timing. Owner: package E.
//!
//! Every function here takes the business and its `as_of` through [`Biz`]; nothing reads the
//! clock, so a forecast is a pure function of the stored records and that date.

pub mod balances;
pub mod bridge;
pub mod calendar;
pub mod forecast;
pub mod items;
pub mod scenario;

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use jiff::civil::{Date, Weekday};
use rusqlite::{Connection, OptionalExtension};

use crate::api::types::{CategoryTag, Money, RecordRef, RefKind};
use crate::dates::add_days;
use crate::error::ApiResult;

/// The facts every cash calculation starts from.
#[derive(Debug, Clone)]
pub struct Biz {
    pub id: i64,
    pub currency: String,
    pub as_of: Date,
    /// The cushion the owner wants to keep (setting `cash.buffer_minor`, default zero).
    pub buffer: i64,
}

impl Biz {
    pub fn load(conn: &Connection, business_id: i64) -> ApiResult<Self> {
        let business = crate::business::get(conn, business_id)?;
        let buffer = crate::settings::all(conn, Some(business_id))?
            .get("cash.buffer_minor")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        Ok(Self {
            id: business_id,
            currency: business.currency,
            as_of: crate::business::as_of(conn, business_id)?,
            buffer,
        })
    }

    pub fn money(&self, minor: i64) -> Money {
        Money::new(minor, self.currency.clone())
    }
}

/// Saturdays and Sundays are skipped; bank holidays are not known to the app.
pub fn is_business_day(d: Date) -> bool {
    !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
}

/// The `n`th business day after `d` (`n` of zero returns `d` moved off a weekend).
pub fn add_business_days(d: Date, n: i64) -> ApiResult<Date> {
    let mut day = d;
    let mut left = n;
    while left > 0 {
        day = add_days(day, 1)?;
        if is_business_day(day) {
            left -= 1;
        }
    }
    while !is_business_day(day) {
        day = add_days(day, 1)?;
    }
    Ok(day)
}

/// Business days strictly after `from`, up to and including `to`.
pub fn business_days_between(from: Date, to: Date) -> i64 {
    let mut n = 0;
    let mut day = from;
    while day < to && n < 1000 {
        let Ok(next) = add_days(day, 1) else { break };
        day = next;
        if is_business_day(day) {
            n += 1;
        }
    }
    n
}

pub fn category_tag(conn: &Connection, id: i64) -> ApiResult<Option<CategoryTag>> {
    Ok(conn
        .query_row(
            "SELECT name, colour_key, custom_colour FROM categories WHERE id = ?1",
            [id],
            |r| {
                Ok(CategoryTag {
                    r#ref: RecordRef { kind: RefKind::Category, id },
                    name: r.get(0)?,
                    colour_key: r.get(1)?,
                    custom_colour: r.get(2)?,
                })
            },
        )
        .optional()?)
}

/// Category tags looked up once per id.
#[derive(Default)]
pub struct Tags(HashMap<i64, Option<CategoryTag>>);

impl Tags {
    pub fn get(&mut self, conn: &Connection, id: Option<i64>) -> ApiResult<Option<CategoryTag>> {
        let Some(id) = id else { return Ok(None) };
        Ok(match self.0.entry(id) {
            Entry::Occupied(e) => e.get().clone(),
            Entry::Vacant(e) => e.insert(category_tag(conn, id)?).clone(),
        })
    }
}

/// A match group the app or the owner has confirmed.
pub const CONFIRMED: &str = "('auto_confirmed','approved')";

/// SQL condition: the bank row `t` is a move between the business's own accounts, either by
/// its category or by a confirmed transfer match.
///
/// The matched rows are listed once per statement, not once per bank row; naming every
/// business lets that list seek on the match groups' index instead of reading all matches.
pub const INTERNAL_TRANSFER: &str = "(EXISTS (SELECT 1 FROM categories tc
    WHERE tc.id = t.category_id AND tc.kind = 'transfer')
  OR t.id IN (SELECT tm.record_id
              FROM match_groups tg CROSS JOIN match_members tm ON tm.match_group_id = tg.id
              WHERE tg.business_id IN (SELECT id FROM businesses)
                AND tg.status IN ('auto_confirmed','approved') AND tg.kind = 'transfer'
                AND tm.record_kind = 'bank_transaction'))";

/// Accounts that hold spendable money.
pub const CASH_ACCOUNTS: &str = "('checking','savings','cash')";
