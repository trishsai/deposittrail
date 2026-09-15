//! Owner decisions on matches. Each one is applied in one transaction, recorded with exact
//! before and after images, audited, and reversible with `decision_undo`.

use std::collections::{BTreeSet, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Value, json};

use super::engine::{BANK, Member, Proposal};
use super::store::{self, proposal_key};
use super::{journal, text};
use crate::api::types::{
    Decision, DecisionResult, DecisionState, DecisionUndoReq, MatchCorrectReq, MatchDecideReq,
    MatchPreview, MatchPreviewReq, MatchReason, MatchSplitReq, MemberInput, MemberRole, RecordRef,
    RefKind,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::now_utc;
use crate::error::{ApiError, ApiResult};
use crate::money::Money;

struct Group {
    id: i64,
    status: String,
    proposal: Proposal,
}

fn load_group(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Group> {
    let found = conn
        .query_row(
            "SELECT kind, status, method, difference_minor, currency, anchor_kind, anchor_id,
                    match_rule_id
             FROM match_groups WHERE id = ?1 AND business_id = ?2",
            [id, business_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that match"))?;
    let (kind, status, difference, currency, anchor_kind, anchor_id, rule_id) = found;
    let members = store::members_of(conn, id)?;
    Ok(Group {
        id,
        status,
        proposal: Proposal {
            kind: group_kind(&kind),
            auto: false,
            method: "owner_choice",
            reasons: Vec::new(),
            anchor: (if anchor_kind == "payout" { "payout" } else { BANK }, anchor_id),
            members,
            difference,
            currency,
            rule_id,
            rank: 1,
        },
    })
}

fn group_kind(text: &str) -> &'static str {
    match text {
        "payout_deposit" => "payout_deposit",
        "sale_payout" => "sale_payout",
        "invoice_payment" => "invoice_payment",
        "bill_payment" => "bill_payment",
        "refund" => "refund",
        "chargeback" => "chargeback",
        _ => "transfer",
    }
}

fn open_status(status: &str) -> ApiResult<()> {
    match status {
        "proposed" | "auto_confirmed" => Ok(()),
        "approved" => Err(ApiError::Conflict("that match is already approved".into())),
        "rejected" => Err(ApiError::Conflict("that match is already rejected".into())),
        _ => Err(ApiError::Conflict("that suggestion has been replaced".into())),
    }
}

/// Groups other than `keep` that hold any of the same records.
fn sharing(
    conn: &Connection,
    business_id: i64,
    members: &[Member],
    keep: &[i64],
) -> ApiResult<Vec<(i64, String, Member)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT g.id, g.status, m.role, m.amount_minor FROM match_members m
         JOIN match_groups g ON g.id = m.match_group_id
         WHERE m.record_kind = ?1 AND m.record_id = ?2 AND g.business_id = ?3
           AND g.status IN ('proposed','auto_confirmed','approved') ORDER BY g.id",
    )?;
    let mut out = Vec::new();
    for member in members {
        let rows = stmt.query_map(params![member.kind, member.id, business_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (group, status) = row?;
            if !keep.contains(&group) {
                out.push((group, status, member.clone()));
            }
        }
    }
    Ok(out)
}

/// What is left on an invoice or bill after the matches the owner approved and imported
/// payments, not counting `keep`.
fn remaining(conn: &Connection, business_id: i64, member: &Member, keep: &[i64]) -> ApiResult<i64> {
    let (table, links, column) = match member.kind {
        "invoice" => ("customer_invoices", "invoice_allocations", "invoice_id"),
        _ => ("vendor_bills", "vendor_bill_payments", "bill_id"),
    };
    let amount: i64 = conn
        .query_row(
            &format!("SELECT amount_minor FROM {table} WHERE id = ?1 AND business_id = ?2"),
            [member.id, business_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that invoice or bill"))?;
    let mut stmt = conn.prepare(&format!(
        "SELECT l.match_group_id, l.amount_minor FROM {links} l
         LEFT JOIN match_groups g ON g.id = l.match_group_id
         WHERE l.{column} = ?1 AND COALESCE(g.status, 'approved') = 'approved' ORDER BY l.match_group_id"
    ))?;
    let rows = stmt.query_map([member.id], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get(1)?)))?;
    let mut left = amount;
    for row in rows {
        let (group, paid): (Option<i64>, i64) = row?;
        if !group.is_some_and(|g| keep.contains(&g)) {
            left = left.saturating_sub(paid);
        }
    }
    Ok(left)
}

fn supersede(conn: &Connection, business_id: i64, group_id: i64) -> ApiResult<()> {
    store::remove_effects(conn, business_id, group_id)?;
    conn.execute("UPDATE match_groups SET status = 'superseded' WHERE id = ?1", [group_id])?;
    Ok(())
}

/// Make room for an approved group: replace other suggestions for the same records and refuse
/// when another approved match already holds them. `replacing` are groups being replaced.
fn claim(
    conn: &Connection,
    business_id: i64,
    members: &[Member],
    replacing: &[i64],
) -> ApiResult<()> {
    let exclusive: Vec<Member> = members
        .iter()
        .filter(|m| matches!(m.kind, "bank_transaction" | "payout" | "balance_entry"))
        .cloned()
        .collect();
    for (group, status, _) in sharing(conn, business_id, &exclusive, replacing)? {
        if status == "approved" {
            return Err(ApiError::Conflict(
                "one of those records is already in an approved match; undo that first".into(),
            ));
        }
        supersede(conn, business_id, group)?;
    }
    for member in members.iter().filter(|m| matches!(m.kind, "invoice" | "vendor_bill")) {
        let left = remaining(conn, business_id, member, replacing)?;
        if member.amount > left {
            let what = if member.kind == "invoice" { "invoice" } else { "bill" };
            return Err(ApiError::Conflict(format!(
                "that {what} has less left to pay than this match applies to it"
            )));
        }
        let after = left - member.amount;
        for (group, status, _) in
            sharing(conn, business_id, std::slice::from_ref(member), replacing)?
        {
            if status == "approved" {
                continue;
            }
            let wants: i64 = store::members_of(conn, group)?
                .iter()
                .filter(|m| m.kind == member.kind && m.id == member.id)
                .map(|m| m.amount)
                .sum();
            if wants > after {
                supersede(conn, business_id, group)?;
            }
        }
    }
    Ok(())
}

/// Store an owner-chosen group as approved, reusing a row with the same records.
fn approve_group(conn: &Connection, business_id: i64, p: &Proposal) -> ApiResult<i64> {
    let key = proposal_key(p.kind, &p.members);
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM match_groups WHERE business_id = ?1 AND proposal_key = ?2",
            params![business_id, key],
            |r| r.get(0),
        )
        .optional()?;
    let id = match existing {
        Some(id) => {
            store::remove_effects(conn, business_id, id)?;
            conn.execute(
                "UPDATE match_groups SET status = 'approved', confidence_ppm = ?2, rank = 1,
                     method = ?3, reasons_json = ?4, difference_minor = ?5, decided_at = ?6,
                     anchor_kind = ?7, anchor_id = ?8 WHERE id = ?1",
                params![
                    id,
                    p.confidence_ppm(),
                    p.method,
                    serde_json::to_string(&p.reasons)?,
                    p.difference,
                    now_utc(),
                    p.anchor.0,
                    p.anchor.1
                ],
            )?;
            conn.execute("DELETE FROM match_members WHERE match_group_id = ?1", [id])?;
            store::insert_members(conn, business_id, id, &p.members)?;
            id
        }
        None => store::insert_group(conn, business_id, p, "approved", &key)?,
    };
    store::write_effects(conn, business_id, id)?;
    Ok(id)
}

struct Recorded<'a> {
    action: &'a str,
    state: &'a str,
    subject: i64,
    note: Option<&'a str>,
    args: Value,
}

/// Run a decision, record it and audit it.
fn decide(
    tx: &Transaction<'_>,
    business_id: i64,
    mut spec: Recorded<'_>,
    learn: bool,
    apply: impl FnOnce() -> ApiResult<Vec<i64>>,
) -> ApiResult<DecisionResult> {
    let ((groups, rule), changes) = journal::record(tx, || {
        let groups = apply()?;
        let mut rule = None;
        if learn && let Some(&first) = groups.first() {
            rule = crate::rules::learn(tx, business_id, first, spec.note)?;
        }
        store::check_conservation(tx, business_id)?;
        crate::exceptions::regenerate(tx, business_id)?;
        Ok((groups, rule))
    })?;
    if spec.subject == 0 {
        spec.subject = groups.first().copied().unwrap_or_default();
    }
    let now = now_utc();
    tx.execute(
        "INSERT INTO approval_decisions (business_id, action, subject_kind, subject_id, state,
             proposed_by, args_json, before_json, after_json, note, created_at, decided_at)
         VALUES (?1, ?2, 'match_group', ?3, ?4, 'owner', ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            business_id,
            spec.action,
            spec.subject,
            spec.state,
            spec.args.to_string(),
            changes.before.to_string(),
            changes.after.to_string(),
            spec.note,
            now,
        ],
    )?;
    let decision_id = tx.last_insert_rowid();
    if let Some(rule) = rule {
        tx.execute(
            "UPDATE match_rules SET learned_from_decision_id = ?2 WHERE id = ?1",
            [rule, decision_id],
        )?;
    }
    audit::append(
        tx,
        NewAudit {
            business_id: Some(business_id),
            actor: "owner",
            action: spec.action,
            entity: Some(("match_group", spec.subject)),
            detail: json!({ "decision_id": decision_id, "match_group_ids": groups }),
        },
    )?;
    Ok(DecisionResult {
        decision: decision(tx, business_id, decision_id)?,
        match_group_ids: groups,
        learned_rule_id: rule,
    })
}

pub fn decision(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Decision> {
    conn.query_row(
        "SELECT action, subject_kind, subject_id, state, proposed_by, note, created_at,
                decided_at, undone_at, before_json, after_json
         FROM approval_decisions WHERE id = ?1 AND business_id = ?2",
        [id, business_id],
        |r| {
            let subject: String = r.get(1)?;
            let json = |i| -> rusqlite::Result<Value> {
                let text: Option<String> = r.get(i)?;
                Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null))
            };
            Ok(Decision {
                id,
                action: r.get(0)?,
                subject: RecordRef {
                    kind: serde_json::from_value(Value::String(subject))
                        .unwrap_or(RefKind::MatchGroup),
                    id: r.get(2)?,
                },
                state: match r.get::<_, String>(3)?.as_str() {
                    "approved" => DecisionState::Approved,
                    "rejected" => DecisionState::Rejected,
                    "undone" => DecisionState::Undone,
                    _ => DecisionState::Pending,
                },
                proposed_by: r.get(4)?,
                note: r.get(5)?,
                created_at: r.get(6)?,
                decided_at: r.get(7)?,
                undone_at: r.get(8)?,
                before: json(9)?,
                after: json(10)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("that decision"))
}

pub fn approve(ctx: &Ctx, req: MatchDecideReq) -> ApiResult<DecisionResult> {
    let business = req.business_id;
    ctx.db.write(|tx| {
        let group = load_group(tx, business, req.match_group_id)?;
        open_status(&group.status)?;
        let spec = Recorded {
            action: "match.approve",
            state: "approved",
            subject: group.id,
            note: req.note.as_deref(),
            args: json!({ "match_group_id": group.id, "learn": req.learn.unwrap_or(false) }),
        };
        decide(tx, business, spec, req.learn.unwrap_or(false), || {
            claim(tx, business, &group.proposal.members, &[group.id])?;
            tx.execute(
                "UPDATE match_groups SET status = 'approved', decided_at = ?2 WHERE id = ?1",
                params![group.id, now_utc()],
            )?;
            store::write_effects(tx, business, group.id)?;
            Ok(vec![group.id])
        })
    })
}

pub fn reject(ctx: &Ctx, req: MatchDecideReq) -> ApiResult<DecisionResult> {
    let business = req.business_id;
    ctx.db.write(|tx| {
        let group = load_group(tx, business, req.match_group_id)?;
        open_status(&group.status)?;
        let spec = Recorded {
            action: "match.reject",
            state: "rejected",
            subject: group.id,
            note: req.note.as_deref(),
            args: json!({ "match_group_id": group.id }),
        };
        decide(tx, business, spec, false, || {
            store::remove_effects(tx, business, group.id)?;
            tx.execute(
                "UPDATE match_groups SET status = 'rejected', decided_at = ?2 WHERE id = ?1",
                params![group.id, now_utc()],
            )?;
            Ok(vec![group.id])
        })
    })
}

struct Record {
    kind: &'static str,
    /// Signed for bank lines and balance entries, the face amount otherwise.
    amount: i64,
    currency: String,
}

fn record_of(conn: &Connection, business_id: i64, r: RecordRef) -> ApiResult<Record> {
    let (kind, table, amount) = match r.kind {
        RefKind::BankTransaction => (BANK, "bank_transactions", "amount_minor"),
        RefKind::Payout => ("payout", "payouts", "amount_minor"),
        RefKind::Invoice => ("invoice", "customer_invoices", "amount_minor"),
        RefKind::VendorBill => ("vendor_bill", "vendor_bills", "amount_minor"),
        RefKind::BalanceEntry => ("balance_entry", "processor_balance_entries", "net_minor"),
        RefKind::Refund => ("refund", "refunds", "amount_minor"),
        RefKind::Chargeback => ("chargeback", "chargebacks", "amount_minor"),
        _ => return Err(ApiError::invalid("that kind of record cannot be part of a match")),
    };
    conn.query_row(
        &format!("SELECT {amount}, currency FROM {table} WHERE id = ?1 AND business_id = ?2"),
        [r.id, business_id],
        |row| Ok(Record { kind, amount: row.get(0)?, currency: row.get(1)? }),
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("one of those records"))
}

fn family(kind: &str) -> &'static str {
    match kind {
        "payout" => "payout_deposit",
        "balance_entry" => "sale_payout",
        "invoice" => "invoice_payment",
        "vendor_bill" => "bill_payment",
        "refund" => "refund",
        "chargeback" => "chargeback",
        _ => "transfer",
    }
}

fn add(a: i64, b: i64) -> ApiResult<i64> {
    a.checked_add(b).ok_or_else(|| ApiError::invalid("amount is too large"))
}

/// Source members from the owner's choice. Invoices and bills with no amount given take what
/// is left on them, up to what is left of `budget`.
fn sources(
    conn: &Connection,
    business_id: i64,
    inputs: &[&MemberInput],
    budget: i64,
    currency: &str,
    replacing: &[i64],
) -> ApiResult<(Vec<Member>, &'static str)> {
    let mut members: Vec<Member> = Vec::new();
    let mut kind = None;
    let mut spare = budget;
    let mut seen = HashSet::new();
    for input in inputs {
        let record = record_of(conn, business_id, input.r#ref)?;
        if record.currency != currency {
            return Err(ApiError::invalid("those records are in different currencies"));
        }
        if !seen.insert((record.kind, input.r#ref.id)) {
            return Err(ApiError::invalid("a record is listed twice"));
        }
        if *kind.get_or_insert(family(record.kind)) != family(record.kind) {
            return Err(ApiError::invalid(
                "choose one sort of record; split the deposit to cover two sorts",
            ));
        }
        let face = match record.kind {
            "balance_entry" => record.amount,
            _ => record.amount.saturating_abs(),
        };
        let given = input.amount.as_ref().map(|m| m.minor);
        let amount = match record.kind {
            "invoice" | "vendor_bill" => {
                let probe =
                    Member { kind: record.kind, id: input.r#ref.id, role: "source", amount: 0 };
                let left = remaining(conn, business_id, &probe, replacing)?;
                let amount = given.unwrap_or_else(|| left.min(spare.max(0)));
                if amount <= 0 || amount > left {
                    return Err(ApiError::invalid(format!(
                        "apply between 0.01 and {} to that record",
                        Money::new(left.max(0), currency)
                    )));
                }
                amount
            }
            _ => given.unwrap_or(face),
        };
        spare = spare.saturating_sub(amount);
        let role = if record.kind == "balance_entry" { "component" } else { "source" };
        members.push(Member { kind: record.kind, id: input.r#ref.id, role, amount });
    }
    let kind = kind.ok_or_else(|| ApiError::invalid("choose what the money is for"))?;
    Ok((members, kind))
}

fn total(members: &[Member]) -> ApiResult<i64> {
    members.iter().try_fold(0, |sum, m| add(sum, m.amount))
}

fn owner_proposal(
    kind: &'static str,
    anchor: (&'static str, i64),
    members: Vec<Member>,
    difference: i64,
    currency: String,
) -> Proposal {
    Proposal {
        kind,
        auto: false,
        method: "owner_choice",
        reasons: vec![MatchReason {
            code: "owner_choice".into(),
            text: "You chose these records".into(),
            weight_ppm: 1_000_000,
        }],
        anchor,
        members,
        difference,
        currency,
        rule_id: None,
        rank: 1,
    }
}

/// The group the owner's choice of records would make, and the proposal it replaces.
fn chosen(
    tx: &Connection,
    business: i64,
    req: &MatchCorrectReq,
) -> ApiResult<(Proposal, Vec<i64>)> {
    let anchor = record_of(tx, business, req.anchor)?;
    let mut replacing = BTreeSet::new();
    if let Some(id) = req.match_group_id {
        let old = load_group(tx, business, id)?;
        if old.status == "superseded" {
            return Err(ApiError::Conflict("that suggestion has been replaced".into()));
        }
        replacing.insert(id);
    }
    let replacing: Vec<i64> = replacing.into_iter().collect();
    let others: Vec<&MemberInput> = req.members.iter().filter(|m| m.r#ref != req.anchor).collect();
    let proposal = match anchor.kind {
        BANK => {
            if anchor.amount == 0 {
                return Err(ApiError::invalid("that bank line has no amount"));
            }
            let received = anchor.amount.saturating_abs();
            let (mut members, kind) =
                sources(tx, business, &others, received, &anchor.currency, &replacing)?;
            let paying = matches!(kind, "invoice_payment" | "bill_payment");
            if (kind == "invoice_payment" && anchor.amount < 0)
                || (kind == "bill_payment" && anchor.amount > 0)
            {
                return Err(ApiError::invalid(
                    "invoices are paid by money in and bills by money out",
                ));
            }
            let difference = received - total(&members)?;
            if paying && difference < 0 {
                return Err(ApiError::invalid("that applies more than the bank line holds"));
            }
            members.insert(
                0,
                Member { kind: BANK, id: req.anchor.id, role: "target", amount: received },
            );
            owner_proposal(kind, (BANK, req.anchor.id), members, difference, anchor.currency)
        }
        "payout" => {
            let mut members = Vec::new();
            for input in &others {
                let record = record_of(tx, business, input.r#ref)?;
                if record.kind != BANK || record.amount <= 0 {
                    return Err(ApiError::invalid("match a payout to money received"));
                }
                let amount = input.amount.as_ref().map_or(record.amount, |m| m.minor);
                members.push(Member { kind: BANK, id: input.r#ref.id, role: "target", amount });
            }
            if members.is_empty() {
                return Err(ApiError::invalid("choose the deposit that paid this payout"));
            }
            let difference = total(&members)? - anchor.amount;
            let target = members[0].id;
            let anchor_ref =
                if members.len() == 1 { (BANK, target) } else { ("payout", req.anchor.id) };
            members.push(Member {
                kind: "payout",
                id: req.anchor.id,
                role: "source",
                amount: anchor.amount,
            });
            owner_proposal("payout_deposit", anchor_ref, members, difference, anchor.currency)
        }
        _ => return Err(ApiError::invalid("start from a bank line or a payout")),
    };
    Ok((proposal, replacing))
}

pub fn correct(ctx: &Ctx, req: MatchCorrectReq) -> ApiResult<DecisionResult> {
    let business = req.business_id;
    ctx.db.write(|tx| {
        let (proposal, replacing) = chosen(tx, business, &req)?;
        let spec = Recorded {
            action: "match.correct",
            state: "approved",
            subject: 0,
            note: req.note.as_deref(),
            args: serde_json::to_value(&req)?,
        };
        decide(tx, business, spec, req.learn.unwrap_or(false), || {
            for &old in &replacing {
                supersede(tx, business, old)?;
            }
            claim(tx, business, &proposal.members, &replacing)?;
            Ok(vec![approve_group(tx, business, &proposal)?])
        })
    })
}

/// Split a match into parts whose bank amounts add up to the original. A part's amount is the
/// bank member it lists, otherwise the sum of its records; the last part takes what is left,
/// shown as its difference.
pub fn split(ctx: &Ctx, req: MatchSplitReq) -> ApiResult<DecisionResult> {
    let business = req.business_id;
    ctx.db.write(|tx| {
        let old = load_group(tx, business, req.match_group_id)?;
        if old.status == "rejected" || old.status == "superseded" {
            return Err(ApiError::Conflict("that match is no longer open".into()));
        }
        if req.parts.len() < 2 {
            return Err(ApiError::invalid("a split needs at least two parts"));
        }
        let targets: Vec<&Member> =
            old.proposal.members.iter().filter(|m| m.role == "target").collect();
        let [target] = targets.as_slice() else {
            return Err(ApiError::invalid("only a match with one bank line can be split"));
        };
        let currency = old.proposal.currency.clone();
        let mut parts = Vec::with_capacity(req.parts.len());
        let mut left = target.amount;
        for (index, part) in req.parts.iter().enumerate() {
            let is_anchor = |m: &&MemberInput| {
                m.r#ref.kind == RefKind::BankTransaction && m.r#ref.id == target.id
            };
            let own = part.members.iter().find(is_anchor);
            let inputs: Vec<&MemberInput> = part
                .members
                .iter()
                .filter(|m| !is_anchor(m) && m.role != MemberRole::Target)
                .collect();
            let (mut members, kind) = sources(tx, business, &inputs, left, &currency, &[old.id])?;
            let used = total(&members)?;
            let amount = if index + 1 == req.parts.len() {
                left
            } else {
                own.and_then(|m| m.amount.as_ref()).map_or(used, |m| m.minor)
            };
            if amount <= 0 || amount > left {
                return Err(ApiError::invalid(format!(
                    "the parts add up to more than the bank amount of {}",
                    Money::new(target.amount, currency.clone())
                )));
            }
            left -= amount;
            members.insert(0, Member { kind: BANK, id: target.id, role: "target", amount });
            parts.push(owner_proposal(
                kind,
                (BANK, target.id),
                members,
                amount - used,
                currency.clone(),
            ));
        }
        let spec = Recorded {
            action: "match.split",
            state: "approved",
            subject: old.id,
            note: req.note.as_deref(),
            args: serde_json::to_value(&req)?,
        };
        decide(tx, business, spec, false, || {
            supersede(tx, business, old.id)?;
            // Parts share the bank line, so claim it once with everything they hold.
            let mut all: Vec<Member> = Vec::new();
            for part in &parts {
                for member in &part.members {
                    match all.iter_mut().find(|m| m.kind == member.kind && m.id == member.id) {
                        Some(m) if m.kind == BANK => m.amount = add(m.amount, member.amount)?,
                        Some(_) => {
                            return Err(ApiError::invalid("a record is in more than one part"));
                        }
                        None => all.push(member.clone()),
                    }
                }
            }
            claim(tx, business, &all, &[old.id])?;
            parts.iter().map(|p| approve_group(tx, business, p)).collect()
        })
    })
}

pub fn undo(ctx: &Ctx, req: DecisionUndoReq) -> ApiResult<DecisionResult> {
    let business = req.business_id;
    ctx.db.write(|tx| {
        let old = decision(tx, business, req.decision_id)?;
        if !old.action.starts_with("match.") {
            return Err(ApiError::invalid("that decision is undone where it was made"));
        }
        if old.state == DecisionState::Undone {
            return Err(ApiError::Conflict("that decision is already undone".into()));
        }
        let groups: Vec<i64> = old.after.as_array().map_or_else(Vec::new, |rows| {
            rows.iter()
                .filter(|r| r["t"] == "match_groups")
                .filter_map(|r| r["id"].as_i64())
                .collect()
        });
        // A rule learned from this decision goes with it, and so does what it confirmed.
        let learned: Vec<i64> = tx
            .prepare("SELECT id FROM match_rules WHERE learned_from_decision_id = ?1")?
            .query_map([old.id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for rule in learned {
            let confirmed: Vec<i64> = tx
                .prepare(
                    "SELECT id FROM match_groups WHERE match_rule_id = ?1
                         AND status = 'auto_confirmed' ORDER BY id",
                )?
                .query_map([rule], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            for group in confirmed {
                tx.execute("UPDATE match_groups SET status = 'proposed' WHERE id = ?1", [group])?;
                store::remove_effects(tx, business, group)?;
            }
        }
        journal::revert(tx, &old.before, &old.after)?;
        store::check_conservation(tx, business)?;
        // Anything decided since then may have changed what needs attention. The refresh must
        // not move "last seen", or undo would no longer put back exactly what was there.
        let seen: Vec<(i64, String)> = tx
            .prepare("SELECT id, last_seen_at FROM exception_cases WHERE business_id = ?1")?
            .query_map([business], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        crate::exceptions::regenerate(tx, business)?;
        let mut restore =
            tx.prepare("UPDATE exception_cases SET last_seen_at = ?2 WHERE id = ?1")?;
        for (id, at) in seen {
            restore.execute(params![id, at])?;
        }
        drop(restore);
        tx.execute(
            "UPDATE approval_decisions SET state = 'undone', undone_at = ?2 WHERE id = ?1",
            params![old.id, now_utc()],
        )?;
        audit::append(
            tx,
            NewAudit {
                business_id: Some(business),
                actor: "owner",
                action: "match.undo",
                entity: Some(("decision", old.id)),
                detail: json!({ "undone_action": old.action }),
            },
        )?;
        Ok(DecisionResult {
            decision: decision(tx, business, old.id)?,
            match_group_ids: groups,
            learned_rule_id: None,
        })
    })
}

/// What approving or linking by hand would do, worked out and then thrown away.
pub fn preview(ctx: &Ctx, req: MatchPreviewReq) -> ApiResult<MatchPreview> {
    let business = req.business_id;
    let mut out = None;
    let rolled_back = ctx.db.write(|tx| -> ApiResult<()> {
        let (group, difference, currency) = match (req.anchor, &req.members) {
            (Some(anchor), Some(members)) => {
                let choice = MatchCorrectReq {
                    business_id: business,
                    anchor,
                    match_group_id: req.match_group_id,
                    members: members.clone(),
                    note: req.note.clone(),
                    learn: None,
                };
                let (proposal, replacing) = chosen(tx, business, &choice)?;
                for &old in &replacing {
                    supersede(tx, business, old)?;
                }
                claim(tx, business, &proposal.members, &replacing)?;
                let group = approve_group(tx, business, &proposal)?;
                (group, proposal.difference, proposal.currency)
            }
            _ => {
                let id = req
                    .match_group_id
                    .ok_or_else(|| ApiError::invalid("choose a suggestion or the records"))?;
                let group = load_group(tx, business, id)?;
                open_status(&group.status)?;
                claim(tx, business, &group.proposal.members, &[id])?;
                tx.execute("UPDATE match_groups SET status = 'approved' WHERE id = ?1", [id])?;
                (id, group.proposal.difference, group.proposal.currency)
            }
        };
        let (rule, no_rule_reason) =
            match crate::rules::learn(tx, business, group, req.note.as_deref()) {
                Ok(Some(rule)) => (Some(crate::rules::would_affect(tx, business, rule)?), None),
                Ok(None) => (None, Some("There is nothing new to remember from this one.".into())),
                Err(ApiError::InvalidArgs(message)) => (None, Some(message)),
                Err(e) => return Err(e),
            };
        out = Some(MatchPreview {
            difference: Money::new(difference, currency),
            rule,
            no_rule_reason,
        });
        Err(ApiError::internal("preview"))
    });
    match (out, rolled_back) {
        (Some(preview), _) => Ok(preview),
        (None, Err(e)) => Err(e),
        (None, Ok(())) => Err(ApiError::internal("the preview did not run")),
    }
}

/// The bank text a rule should remember: distinctive words only, or `None`.
pub fn learnable_text(description: &str) -> Option<String> {
    let text = text::payer_text(description);
    (text.len() >= 4).then_some(text)
}
