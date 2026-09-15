//! Candidate generation, ranking, decisions and money-in routes. Only exact, unique,
//! explicit-rule matches auto-confirm; everything else waits for the owner.
//!
//! - `engine` proposes (its module header lists every rule that may confirm on its own),
//!   `store` writes and checks conservation, `decide` applies owner decisions, `journal`
//!   makes undo exact, `route` builds the money trail and `figures` the row sets.
//! - A *confirmed* match is a group with status `auto_confirmed` or `approved`.
//! - `run` is idempotent: the same data writes nothing the second time, and it never touches
//!   a group the owner approved or rejected.
//!
//! For other packages (dashboard, brief): [`unexplained`], [`explained`] and [`routes`] give the
//! figures and routes this module owns, so they are computed in one place.

pub(crate) mod decide;
mod engine;
mod figures;
mod journal;
mod model;
mod route;
pub(crate) use route::invoice_rows;
pub mod status;
mod store;
mod text;

pub use figures::evidence as figures_evidence;
pub use figures::{Explained, Unexplained, explained, rows, unexplained};
pub use route::{home as home_routes, route_get, routes, routes_list};
pub use status::status as deposit_status;
pub use text::{add_business_days, business_days_after, is_business_day, normalize, payer_text};

use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, params};

use crate::api::types::{
    DecisionResult, DecisionUndoReq, ExceptionKind, MatchCorrectReq, MatchDecideReq, MatchPreview,
    MatchPreviewReq, MatchSplitReq, RecordRef, RefKind, RowPage, UnmatchedReq,
};
use crate::context::Ctx;
use crate::error::ApiResult;
use crate::exceptions::{self, Raise};

/// Op `match_approve`. Owner approves a proposal; optionally learn a rule.
pub fn approve(ctx: &Ctx, req: MatchDecideReq) -> ApiResult<DecisionResult> {
    decide::approve(ctx, req)
}

/// Op `match_reject`. Owner rejects a proposal; it is not proposed again.
pub fn reject(ctx: &Ctx, req: MatchDecideReq) -> ApiResult<DecisionResult> {
    decide::reject(ctx, req)
}

/// Op `match_preview`. What a decision would do, without doing it.
pub fn preview(ctx: &Ctx, req: MatchPreviewReq) -> ApiResult<MatchPreview> {
    decide::preview(ctx, req)
}

/// Op `match_correct`. Replace the members of a match with the owner's choice.
pub fn correct(ctx: &Ctx, req: MatchCorrectReq) -> ApiResult<DecisionResult> {
    decide::correct(ctx, req)
}

/// Op `match_split`. Split one match into several.
pub fn split(ctx: &Ctx, req: MatchSplitReq) -> ApiResult<DecisionResult> {
    decide::split(ctx, req)
}

/// Op `decision_undo`. Reverse a decision using its stored before-state.
pub fn undo(ctx: &Ctx, req: DecisionUndoReq) -> ApiResult<DecisionResult> {
    decide::undo(ctx, req)
}

/// Op `unmatched_list`. Records on one side with no confirmed match.
pub fn unmatched(ctx: &Ctx, req: UnmatchedReq) -> ApiResult<RowPage> {
    ctx.db.read(|c| figures::unmatched(c, &req))
}

/// Generate and rank proposals; auto-confirm only unique, exact, explicit-rule matches.
/// Idempotent through `match_groups.proposal_key`; never changes an owner's decision.
/// Called by `pipeline::after_import`. Returns the number of groups written or removed.
pub fn run(conn: &Connection, business_id: i64) -> ApiResult<usize> {
    model::link_processor_ids(conn, business_id)?;
    let model = model::Model::load(conn, business_id)?;
    let out = engine::run(&model);
    let changes = store::apply(conn, business_id, &out.proposals)?;
    store::check_conservation(conn, business_id)?;

    // Searches that hit their caps are said out loud.
    let mut seen = HashSet::new();
    let wanted: HashSet<i64> = out.too_many.iter().map(|t| t.txn).collect();
    for t in model.txns.iter().filter(|t| wanted.contains(&t.id)) {
        let confirmed: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM match_members m JOIN match_groups g
                 ON g.id = m.match_group_id WHERE m.record_kind = 'bank_transaction'
                 AND m.record_id = ?1 AND g.status IN ('auto_confirmed','approved'))",
            params![t.id],
            |r| r.get(0),
        )?;
        if confirmed {
            continue;
        }
        let fingerprint =
            format!("money_in_search/{}/{}/{}/{}", t.account_id, t.date, t.amount, t.description);
        exceptions::raise(
            conn,
            business_id,
            Raise {
                kind: ExceptionKind::NeedsReview,
                title: format!(
                    "Too many ways to make up {}",
                    crate::money::Money::new(t.amount.saturating_abs(), t.currency.clone())
                ),
                summary: format!(
                    "There are too many possible combinations to rank for \"{}\" on {}. \
                     Choose the records yourself.",
                    t.description,
                    crate::ingest::normalize::dated(&t.date.to_string())
                ),
                subject: RecordRef { kind: RefKind::BankTransaction, id: t.id },
                cash_impact_minor: Some(t.amount.saturating_abs()),
                due_on: None,
                category_id: None,
                breaks_buffer: false,
                fingerprint: fingerprint.clone(),
            },
        )?;
        seen.insert(fingerprint);
    }
    exceptions::clear_stale(conn, business_id, "money_in_search/", &seen)?;
    Ok(changes)
}

/// Money that has very likely arrived but waits for the owner's word.
#[derive(Debug, Clone)]
pub struct Awaiting {
    pub group_id: i64,
    pub bank_transaction_id: i64,
    pub received_on: String,
    /// The whole deposit.
    pub deposit: i64,
    /// The part of it the suggestion applies to this invoice.
    pub amount: i64,
}

/// Suggestions below this say too little to stop treating an invoice as unpaid.
const STRONG_PPM: i64 = 500_000;

/// Invoices covered by a strong suggested match: the only suggestion for its deposit, and
/// more than an amount that happens to fit. Keyed by invoice id.
pub fn awaiting_confirmation(
    conn: &Connection,
    business_id: i64,
) -> ApiResult<BTreeMap<i64, Awaiting>> {
    let mut stmt = conn.prepare_cached(
        "SELECT i.record_id, g.id, t.id, t.posted_on, t.amount_minor, i.amount_minor
         FROM match_groups g
         JOIN match_members b ON b.match_group_id = g.id AND b.record_kind = 'bank_transaction'
         JOIN bank_transactions t ON t.id = b.record_id
         JOIN match_members i ON i.match_group_id = g.id AND i.record_kind = 'invoice'
         JOIN customer_invoices ci ON ci.id = i.record_id AND ci.status IN ('open','partial')
         WHERE g.business_id = ?1 AND g.status = 'proposed' AND g.kind = 'invoice_payment'
           AND g.confidence_ppm >= ?2
           AND (SELECT count(*) FROM match_members o
                JOIN match_groups og ON og.id = o.match_group_id AND og.status = 'proposed'
                WHERE o.record_kind = 'bank_transaction' AND o.record_id = t.id) = 1
         ORDER BY t.posted_on, g.id, i.record_id",
    )?;
    let mut out = BTreeMap::new();
    let mut rows = stmt.query(params![business_id, STRONG_PPM])?;
    while let Some(r) = rows.next()? {
        out.entry(r.get(0)?).or_insert(Awaiting {
            group_id: r.get(1)?,
            bank_transaction_id: r.get(2)?,
            received_on: r.get(3)?,
            deposit: r.get(4)?,
            amount: r.get(5)?,
        });
    }
    Ok(out)
}

/// Drop matches that refer to records about to be deleted (import undo), including ones the
/// owner decided, and put invoice and bill statuses back. `match_members` has no foreign key
/// to the records, so this must be called first.
pub fn forget_records(
    conn: &Connection,
    business_id: i64,
    records: &[RecordRef],
) -> ApiResult<usize> {
    let mut groups = std::collections::BTreeSet::new();
    let mut find = conn.prepare(
        "SELECT m.match_group_id FROM match_members m
         WHERE m.business_id = ?1 AND m.record_kind = ?2 AND m.record_id = ?3 ORDER BY m.match_group_id",
    )?;
    for record in records {
        let kind = serde_json::to_value(record.kind)?;
        let Some(kind) = kind.as_str() else { continue };
        let rows = find.query_map(params![business_id, kind, record.id], |r| r.get(0))?;
        for row in rows {
            groups.insert(row?);
        }
        conn.execute(
            "DELETE FROM match_status_marks WHERE business_id = ?1 AND record_kind = ?2
                 AND record_id = ?3",
            params![business_id, kind, record.id],
        )?;
    }
    for &group in &groups {
        store::remove_effects(conn, business_id, group)?;
        conn.execute("DELETE FROM match_groups WHERE id = ?1", [group])?;
    }
    Ok(groups.len())
}
