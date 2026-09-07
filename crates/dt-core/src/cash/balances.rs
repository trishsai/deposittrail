//! Stated balances and what they imply for other dates.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};

use super::{Biz, CASH_ACCOUNTS};
use crate::api::types::AccountKind;
use crate::dates::{add_days, iso, parse_iso};
use crate::error::ApiResult;

#[derive(Debug, Clone)]
pub struct AccountPosition {
    pub id: i64,
    pub name: String,
    pub kind: AccountKind,
    pub amount: i64,
    pub date: Date,
    pub source_row_id: Option<i64>,
}

/// Cash available as defined in docs/API.md.
#[derive(Debug, Clone)]
pub enum CashPosition {
    /// Latest stated balance of each account that has one.
    Stated {
        accounts: Vec<AccountPosition>,
        missing: Vec<String>,
    },
    /// No statement gives a balance: the owner's opening balance plus later transactions.
    Entered {
        assumption_id: i64,
        opening: i64,
        opening_date: Date,
        later: i64,
    },
    Unknown,
}

impl CashPosition {
    pub fn amount(&self) -> Option<i64> {
        match self {
            Self::Stated { accounts, .. } => Some(accounts.iter().map(|a| a.amount).sum()),
            Self::Entered { opening, later, .. } => Some(opening + later),
            Self::Unknown => None,
        }
    }

    /// The oldest of the balances used.
    pub fn date(&self, as_of: Date) -> Option<Date> {
        match self {
            Self::Stated { accounts, .. } => accounts.iter().map(|a| a.date).min(),
            Self::Entered { .. } => Some(as_of),
            Self::Unknown => None,
        }
    }
}

fn cash_accounts(conn: &Connection, biz: &Biz) -> ApiResult<Vec<(i64, String, AccountKind)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, name, kind FROM accounts WHERE business_id = ?1 AND currency = ?2
         AND is_active = 1 AND kind IN {CASH_ACCOUNTS} ORDER BY id"
    ))?;
    let rows = stmt
        .query_map(params![biz.id, biz.currency], |r| {
            Ok((r.get(0)?, r.get(1)?, AccountKind::from_db(&r.get::<_, String>(2)?)))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Sum of an account's rows with `after < posted_on <= through`.
fn movement(conn: &Connection, account: i64, after: Date, through: Date) -> ApiResult<i64> {
    Ok(conn.query_row(
        "SELECT ifnull(sum(amount_minor), 0) FROM bank_transactions
         WHERE account_id = ?1 AND posted_on > ?2 AND posted_on <= ?3",
        params![account, iso(after), iso(through)],
        |r| r.get(0),
    )?)
}

fn entered(conn: &Connection, biz: &Biz) -> ApiResult<Option<(i64, i64, Date)>> {
    let row: Option<(i64, i64, String)> = conn
        .query_row(
            "SELECT id, amount_minor, anchor_date FROM forecast_assumptions
             WHERE business_id = ?1 AND scenario_id IS NULL AND enabled = 1
               AND kind = 'opening_balance' AND amount_minor IS NOT NULL
               AND anchor_date IS NOT NULL AND anchor_date <= ?2
             ORDER BY anchor_date DESC, id DESC LIMIT 1",
            params![biz.id, iso(biz.as_of)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    row.map(|(id, amount, date)| Ok((id, amount, parse_iso(&date)?))).transpose()
}

/// Movement on all cash accounts with `after < posted_on <= through`.
fn all_movement(conn: &Connection, biz: &Biz, after: Date, through: Date) -> ApiResult<i64> {
    let mut total = 0;
    for (id, ..) in cash_accounts(conn, biz)? {
        total += movement(conn, id, after, through)?;
    }
    Ok(total)
}

pub fn position(conn: &Connection, biz: &Biz) -> ApiResult<CashPosition> {
    let mut accounts = Vec::new();
    let mut missing = Vec::new();
    for (id, name, kind) in cash_accounts(conn, biz)? {
        let row: Option<(i64, String, i64)> = conn
            .query_row(
                "SELECT balance_minor, as_of_date, source_row_id FROM account_balances
                 WHERE account_id = ?1 AND as_of_date <= ?2 ORDER BY as_of_date DESC LIMIT 1",
                params![id, iso(biz.as_of)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((amount, date, source)) => accounts.push(AccountPosition {
                id,
                name,
                kind,
                amount,
                date: parse_iso(&date)?,
                source_row_id: Some(source),
            }),
            None => missing.push(name),
        }
    }
    if !accounts.is_empty() {
        return Ok(CashPosition::Stated { accounts, missing });
    }
    Ok(match entered(conn, biz)? {
        Some((assumption_id, opening, opening_date)) => CashPosition::Entered {
            assumption_id,
            opening,
            opening_date,
            later: all_movement(conn, biz, opening_date, biz.as_of)?,
        },
        None => CashPosition::Unknown,
    })
}

/// The accounts a projection spends from, then the ones held back. Savings is a reserve:
/// it counts only when no other account has a stated balance.
fn spending(accounts: Vec<AccountPosition>) -> (Vec<AccountPosition>, Vec<AccountPosition>) {
    let (reserve, spending): (Vec<_>, Vec<_>) =
        accounts.into_iter().partition(|a| a.kind == AccountKind::Savings);
    if spending.is_empty() { (reserve, spending) } else { (spending, reserve) }
}

/// "Checking", "Checking and savings": which accounts a cash figure adds up.
pub fn label(kinds: impl IntoIterator<Item = AccountKind>) -> String {
    let mut words = Vec::new();
    let kinds: Vec<AccountKind> = kinds.into_iter().collect();
    for (kind, word) in [
        (AccountKind::Checking, "checking"),
        (AccountKind::Savings, "savings"),
        (AccountKind::Cash, "cash"),
    ] {
        if kinds.contains(&kind) {
            words.push(word);
        }
    }
    let text = match words.split_last() {
        None => return "Balance you entered".into(),
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    };
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The accounts a projection starts from, named.
pub fn opening_label(conn: &Connection, biz: &Biz) -> ApiResult<String> {
    Ok(match position(conn, biz)? {
        CashPosition::Stated { accounts, .. } => label(spending(accounts).0.iter().map(|a| a.kind)),
        _ => label([]),
    })
}

/// What a projection starts from, in words, when a reserve is left out.
pub fn opening_note(conn: &Connection, biz: &Biz) -> ApiResult<Option<String>> {
    let CashPosition::Stated { accounts, .. } = position(conn, biz)? else { return Ok(None) };
    let (used, reserve) = spending(accounts);
    let names: Vec<&str> = used.iter().map(|a| a.name.as_str()).collect();
    Ok((!reserve.is_empty()).then(|| {
        format!(
            "Starts from {}. Savings is kept as a reserve and not counted.",
            names.join(" and ")
        )
    }))
}

/// Where a projection starts: the stated balances of the spending accounts, rolled forward
/// over any rows imported after each statement date.
pub fn opening_for_forecast(conn: &Connection, biz: &Biz) -> ApiResult<Option<i64>> {
    Ok(match position(conn, biz)? {
        CashPosition::Stated { accounts, .. } => {
            let mut total = 0;
            for a in spending(accounts).0 {
                total += a.amount + movement(conn, a.id, a.date, biz.as_of)?;
            }
            Some(total)
        }
        other => other.amount(),
    })
}

/// End-of-day balance on `day`, rebuilt from the nearest stated balance. `None` when the
/// records do not reach that day. Covers the same accounts as [`position`].
pub fn balance_on(conn: &Connection, biz: &Biz, day: Date) -> ApiResult<Option<i64>> {
    balance_of(conn, biz, position(conn, biz)?, day)
}

/// [`balance_on`] for the accounts a projection starts from, so the past days of a calendar
/// meet its future ones.
pub fn forecast_balance_on(conn: &Connection, biz: &Biz, day: Date) -> ApiResult<Option<i64>> {
    let position = match position(conn, biz)? {
        CashPosition::Stated { accounts, missing } => {
            CashPosition::Stated { accounts: spending(accounts).0, missing }
        }
        other => other,
    };
    balance_of(conn, biz, position, day)
}

fn balance_of(
    conn: &Connection,
    biz: &Biz,
    position: CashPosition,
    day: Date,
) -> ApiResult<Option<i64>> {
    match position {
        CashPosition::Stated { accounts, .. } => {
            let mut total = 0;
            for a in accounts {
                let before: Option<(i64, String)> = conn
                    .query_row(
                        "SELECT balance_minor, as_of_date FROM account_balances
                         WHERE account_id = ?1 AND as_of_date <= ?2
                         ORDER BY as_of_date DESC LIMIT 1",
                        params![a.id, iso(day)],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                total += match before {
                    Some((amount, date)) => amount + movement(conn, a.id, parse_iso(&date)?, day)?,
                    None => {
                        // Work backwards, but never past the first imported row.
                        let first: Option<String> = conn.query_row(
                            "SELECT min(posted_on) FROM bank_transactions WHERE account_id = ?1",
                            [a.id],
                            |r| r.get(0),
                        )?;
                        let Some(first) = first else { return Ok(None) };
                        if day < add_days(parse_iso(&first)?, -1)? {
                            return Ok(None);
                        }
                        let (amount, date): (i64, String) = conn.query_row(
                            "SELECT balance_minor, as_of_date FROM account_balances
                             WHERE account_id = ?1 ORDER BY as_of_date LIMIT 1",
                            [a.id],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )?;
                        amount - movement(conn, a.id, day, parse_iso(&date)?)?
                    }
                };
            }
            Ok(Some(total))
        }
        CashPosition::Entered { opening, opening_date, .. } => Ok(if day >= opening_date {
            Some(opening + all_movement(conn, biz, opening_date, day)?)
        } else {
            None
        }),
        CashPosition::Unknown => Ok(None),
    }
}

/// Date of the latest imported bank row, on or before `as_of`.
pub fn bank_through(conn: &Connection, biz: &Biz) -> ApiResult<Option<Date>> {
    let d: Option<String> = conn.query_row(
        "SELECT max(posted_on) FROM bank_transactions WHERE business_id = ?1 AND posted_on <= ?2",
        params![biz.id, iso(biz.as_of)],
        |r| r.get(0),
    )?;
    d.map(|d| parse_iso(&d)).transpose()
}
