//! The one definition of where a deposit stands, read from the view `v_deposit_status`.
//! Home, Money in, the brief, the queue and the money trail all go through here.

use rusqlite::{Connection, params};

use crate::api::types::{
    DepositState, DepositStatus, DepositTally, Drill, KindTally, Money, Period, PeriodKind,
    PeriodSelector, RowSet,
};
use crate::business;
use crate::dates::iso;
use crate::error::{ApiError, ApiResult};

pub const DEFINITION: &str = "Money in, not counting moves between your own accounts. Confirmed: \
     a confirmed match, or cash, interest or a loan advance. Suggested: a match waits for you. \
     Unexplained: nothing found.";

#[derive(Debug, Clone)]
pub struct Deposit {
    pub id: i64,
    pub account_id: i64,
    pub posted_on: String,
    pub amount: i64,
    pub description: String,
    pub source_row_id: i64,
    pub state: DepositState,
    /// `match`, `cash_deposit`, `interest` or `loan_advance` when confirmed.
    pub explained_by: Option<String>,
    /// Left over on its confirmed matches.
    pub difference: i64,
}

impl Deposit {
    /// The part that is accounted for.
    pub fn explained(&self) -> i64 {
        match self.state {
            DepositState::Confirmed => self.amount.saturating_sub(self.difference).max(0),
            _ => 0,
        }
    }

    /// What this deposit adds to the unexplained figure.
    pub fn unexplained(&self) -> i64 {
        match self.state {
            DepositState::Confirmed => self.difference.min(self.amount),
            DepositState::Unexplained => self.amount,
            DepositState::Suggested => 0,
        }
    }
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "cash_deposit" => "Cash deposit",
        "interest" => "Interest",
        "loan_advance" => "Loan advance",
        _ => "Matched",
    }
}

/// Deposits posted from `from` (all of them when `None`) to `to`, oldest first.
pub fn deposits(
    conn: &Connection,
    business_id: i64,
    from: Option<&str>,
    to: &str,
) -> ApiResult<Vec<Deposit>> {
    let currency = business::get(conn, business_id)?.currency;
    let mut stmt = conn.prepare_cached(
        "SELECT id, account_id, posted_on, amount_minor, description_raw, source_row_id, state,
                explained_by, difference_minor
         FROM v_deposit_status
         WHERE business_id = ?1 AND currency = ?2 AND posted_on <= ?4
           AND (?3 IS NULL OR posted_on >= ?3)
         ORDER BY posted_on, id",
    )?;
    let rows = stmt
        .query_map(params![business_id, currency, from, to], |r| {
            let state: String = r.get(6)?;
            Ok(Deposit {
                id: r.get(0)?,
                account_id: r.get(1)?,
                posted_on: r.get(2)?,
                amount: r.get(3)?,
                description: r.get(4)?,
                source_row_id: r.get(5)?,
                state: match state.as_str() {
                    "confirmed" => DepositState::Confirmed,
                    "suggested" => DepositState::Suggested,
                    _ => DepositState::Unexplained,
                },
                explained_by: r.get(7)?,
                difference: r.get(8)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// The deposits of a period up to the as-of date; all of them without one.
pub fn in_period(
    conn: &Connection,
    business_id: i64,
    period: Option<&Period>,
) -> ApiResult<Vec<Deposit>> {
    let as_of = iso(business::as_of(conn, business_id)?);
    match period {
        Some(p) => deposits(conn, business_id, Some(&p.start), p.end.as_str().min(as_of.as_str())),
        None => deposits(conn, business_id, None, &as_of),
    }
}

fn selector(period: &Period) -> PeriodSelector {
    PeriodSelector {
        kind: PeriodKind::Custom,
        anchor: None,
        start: Some(period.start.clone()),
        end: Some(period.end.clone()),
    }
}

fn add(a: i64, b: i64) -> ApiResult<i64> {
    a.checked_add(b).ok_or_else(|| ApiError::internal("amounts are too large to add"))
}

/// The three counts and totals. The same numbers for every op that states them.
pub fn status(
    conn: &Connection,
    business_id: i64,
    period: Option<&Period>,
) -> ApiResult<DepositStatus> {
    let currency = business::get(conn, business_id)?.currency;
    let money = |minor: i64| Money::new(minor, currency.clone());
    let list = in_period(conn, business_id, period)?;
    let (mut confirmed, mut suggested, mut unexplained) = ((0, 0), (0, 0), (0, 0));
    let mut kinds: Vec<(String, i64, i64)> = Vec::new();
    let mut total = 0;
    for d in &list {
        total = add(total, d.amount)?;
        match d.state {
            DepositState::Confirmed => {
                confirmed = (confirmed.0 + 1, add(confirmed.1, d.explained())?);
                if d.difference != 0 {
                    unexplained = (unexplained.0 + 1, add(unexplained.1, d.unexplained())?);
                }
            }
            DepositState::Suggested => suggested = (suggested.0 + 1, add(suggested.1, d.amount)?),
            DepositState::Unexplained => {
                unexplained = (unexplained.0 + 1, add(unexplained.1, d.amount)?);
            }
        }
        if let Some(kind) = d.explained_by.as_ref().filter(|k| *k != "match") {
            match kinds.iter_mut().find(|k| k.0 == *kind) {
                Some(k) => {
                    k.1 += 1;
                    k.2 = add(k.2, d.amount)?;
                }
                None => kinds.push((kind.clone(), 1, d.amount)),
            }
        }
    }
    let selector = period.map(selector);
    let tally = |(count, amount): (i64, i64), query: RowSet| DepositTally {
        count,
        amount: money(amount),
        drill: Drill::rows(business_id, query),
    };
    let set = |state| RowSet::Deposits { state, period: selector.clone() };
    Ok(DepositStatus {
        period: period.cloned(),
        total_count: list.len() as i64,
        total: money(total),
        confirmed: tally(confirmed, set(DepositState::Confirmed)),
        suggested: tally(suggested, set(DepositState::Suggested)),
        unexplained: tally(unexplained, RowSet::Unexplained { period: selector.clone() }),
        explained_by_kind: kinds
            .into_iter()
            .map(|(kind, count, amount)| KindTally {
                label: kind_label(&kind).into(),
                kind,
                count,
                amount: money(amount),
            })
            .collect(),
        definition: DEFINITION.into(),
    })
}
