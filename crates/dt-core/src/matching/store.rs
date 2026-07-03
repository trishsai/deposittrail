//! Writing match groups and their effects, and the checks that must hold afterwards.
//!
//! A confirmed group writes invoice allocations or bill payments and moves the invoice or bill
//! status. A proposed group writes nothing but itself.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use super::engine::{Member, Proposal};
use crate::dates::now_utc;
use crate::error::{ApiError, ApiResult};

pub const CONFIRMED: &str = "('auto_confirmed','approved')";

/// Identifies a proposal by what it links, not by amounts, so a rejected pairing stays
/// rejected and a rerun finds the group it wrote before.
pub fn proposal_key(kind: &str, members: &[Member]) -> String {
    let mut parts: Vec<String> = members.iter().map(|m| format!("{}:{}", m.kind, m.id)).collect();
    parts.sort_unstable();
    let text = format!("{kind}|{}", parts.join("|"));
    Sha256::digest(text.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn member_kind(text: &str) -> &'static str {
    match text {
        "bank_transaction" => "bank_transaction",
        "payout" => "payout",
        "invoice" => "invoice",
        "vendor_bill" => "vendor_bill",
        "balance_entry" => "balance_entry",
        "refund" => "refund",
        "chargeback" => "chargeback",
        _ => "other",
    }
}

fn member_role(text: &str) -> &'static str {
    match text {
        "target" => "target",
        "source" => "source",
        _ => "component",
    }
}

pub fn members_of(conn: &Connection, group_id: i64) -> ApiResult<Vec<Member>> {
    let mut stmt = conn.prepare_cached(
        "SELECT record_kind, record_id, role, amount_minor FROM match_members
         WHERE match_group_id = ?1 ORDER BY id",
    )?;
    let rows = stmt
        .query_map([group_id], |r| {
            Ok(Member {
                kind: member_kind(&r.get::<_, String>(0)?),
                id: r.get(1)?,
                role: member_role(&r.get::<_, String>(2)?),
                amount: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn insert_members(
    conn: &Connection,
    business_id: i64,
    group_id: i64,
    members: &[Member],
) -> ApiResult<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO match_members (business_id, match_group_id, record_kind, record_id, role,
             amount_minor) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for m in members {
        stmt.execute(params![business_id, group_id, m.kind, m.id, m.role, m.amount])?;
    }
    Ok(())
}

pub fn insert_group(
    conn: &Connection,
    business_id: i64,
    p: &Proposal,
    status: &str,
    key: &str,
) -> ApiResult<i64> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO match_groups (business_id, kind, status, confidence_ppm, rank, method,
             reasons_json, difference_minor, currency, anchor_kind, anchor_id, match_rule_id,
             proposal_key, created_at, decided_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
    )?;
    let now = now_utc();
    let decided = (status == "approved" || status == "rejected").then(|| now.clone());
    stmt.execute(params![
        business_id,
        p.kind,
        status,
        p.confidence_ppm(),
        p.rank,
        p.method,
        serde_json::to_string(&p.reasons)?,
        p.difference,
        p.currency,
        p.anchor.0,
        p.anchor.1,
        p.rule_id,
        key,
        now,
        decided,
    ])?;
    let id = conn.last_insert_rowid();
    insert_members(conn, business_id, id, &p.members)?;
    Ok(id)
}

/// Save the original status the first time a match changes it, and restore it when the last
/// match is gone. An imported "paid" is never downgraded.
pub fn refresh_status(conn: &Connection, business_id: i64, kind: &str, id: i64) -> ApiResult<()> {
    let (table, links, column) = match kind {
        "invoice" => ("customer_invoices", "invoice_allocations", "invoice_id"),
        "vendor_bill" => ("vendor_bills", "vendor_bill_payments", "bill_id"),
        _ => return Ok(()),
    };
    // Names are the literals above.
    let found: Option<(String, i64, i64, i64)> = conn
        .prepare_cached(&format!(
            "SELECT t.status, t.amount_minor,
                    COALESCE((SELECT SUM(l.amount_minor) FROM {links} l WHERE l.{column} = t.id), 0),
                    EXISTS (SELECT 1 FROM {links} l WHERE l.{column} = t.id
                            AND l.match_group_id IS NOT NULL)
             FROM {table} t WHERE t.id = ?1 AND t.business_id = ?2"
        ))?
        .query_row([id, business_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let Some((status, amount, paid, matched)) = found else { return Ok(()) };
    let original: Option<String> = conn
        .prepare_cached(
            "SELECT original_status FROM match_status_marks WHERE record_kind = ?1 AND record_id = ?2",
        )?
        .query_row(params![kind, id], |r| r.get(0))
        .optional()?;
    let wanted = if matched == 1 {
        if original.is_none() {
            conn.execute(
                "INSERT INTO match_status_marks (business_id, record_kind, record_id,
                     original_status) VALUES (?1, ?2, ?3, ?4)",
                params![business_id, kind, id, status],
            )?;
        }
        let paid_already = original.as_deref().unwrap_or(&status) == "paid";
        if paid_already || paid >= amount { "paid".to_string() } else { "partial".to_string() }
    } else {
        let Some(original) = original else { return Ok(()) };
        conn.execute(
            "DELETE FROM match_status_marks WHERE record_kind = ?1 AND record_id = ?2",
            params![kind, id],
        )?;
        original
    };
    if wanted != status {
        conn.prepare_cached(&format!("UPDATE {table} SET status = ?2 WHERE id = ?1"))?
            .execute(params![id, wanted])?;
    }
    Ok(())
}

/// Remove what a group wrote into invoices and bills.
pub fn remove_effects(conn: &Connection, business_id: i64, group_id: i64) -> ApiResult<()> {
    for (table, column, kind) in [
        ("invoice_allocations", "invoice_id", "invoice"),
        ("vendor_bill_payments", "bill_id", "vendor_bill"),
    ] {
        let ids: Vec<i64> = conn
            .prepare_cached(&format!("SELECT {column} FROM {table} WHERE match_group_id = ?1"))?
            .query_map([group_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if ids.is_empty() {
            continue;
        }
        conn.prepare_cached(&format!("DELETE FROM {table} WHERE match_group_id = ?1"))?
            .execute([group_id])?;
        for id in ids {
            refresh_status(conn, business_id, kind, id)?;
        }
    }
    Ok(())
}

/// Make invoices and bills agree with a group's current status and members.
pub fn write_effects(conn: &Connection, business_id: i64, group_id: i64) -> ApiResult<()> {
    remove_effects(conn, business_id, group_id)?;
    let status: String = conn
        .prepare_cached("SELECT status FROM match_groups WHERE id = ?1")?
        .query_row([group_id], |r| r.get(0))?;
    if status != "auto_confirmed" && status != "approved" {
        return Ok(());
    }
    let members = members_of(conn, group_id)?;
    let Some(txn) = members.iter().find(|m| m.kind == "bank_transaction") else { return Ok(()) };
    for m in members.iter().filter(|m| m.role == "source") {
        match m.kind {
            "invoice" => {
                conn.prepare_cached(
                    "INSERT INTO invoice_allocations (business_id, invoice_id, payment_id,
                         bank_transaction_id, match_group_id, amount_minor, created_at)
                     SELECT ?1, ?2,
                         (SELECT p.id FROM customer_payments p, bank_transactions t
                          WHERE t.id = ?3 AND p.business_id = ?1 AND p.bank_transaction_id = t.id
                          ORDER BY p.id LIMIT 1),
                         ?3, ?4, ?5, ?6",
                )?
                .execute(params![
                    business_id,
                    m.id,
                    txn.id,
                    group_id,
                    m.amount,
                    now_utc()
                ])?;
            }
            "vendor_bill" => {
                conn.prepare_cached(
                    "INSERT INTO vendor_bill_payments (business_id, bill_id, bank_transaction_id,
                         paid_on, amount_minor, match_group_id)
                     SELECT ?1, ?2, t.id, t.posted_on, ?4, ?5 FROM bank_transactions t
                     WHERE t.id = ?3",
                )?
                .execute(params![
                    business_id,
                    m.id,
                    txn.id,
                    m.amount,
                    group_id
                ])?;
            }
            _ => continue,
        }
        refresh_status(conn, business_id, m.kind, m.id)?;
    }
    Ok(())
}

struct Existing {
    id: i64,
    status: String,
    confidence: i64,
    rank: u32,
    method: String,
    reasons: String,
    difference: i64,
    rule_id: Option<i64>,
}

/// Bring the stored rule results in line with `proposals`: insert what is new, update what
/// changed, delete what no longer holds. Owner decisions are never touched, and a run over
/// unchanged data writes nothing. Returns the number of groups written or removed.
pub fn apply(conn: &Connection, business_id: i64, proposals: &[Proposal]) -> ApiResult<usize> {
    let mut existing: HashMap<String, Existing> = conn
        .prepare(
            "SELECT proposal_key, id, status, confidence_ppm, rank, method, reasons_json,
                    difference_minor, match_rule_id
             FROM match_groups WHERE business_id = ?1",
        )?
        .query_map([business_id], |r| {
            Ok((
                r.get(0)?,
                Existing {
                    id: r.get(1)?,
                    status: r.get(2)?,
                    confidence: r.get(3)?,
                    rank: r.get(4)?,
                    method: r.get(5)?,
                    reasons: r.get(6)?,
                    difference: r.get(7)?,
                    rule_id: r.get(8)?,
                },
            ))
        })?
        .collect::<Result<_, _>>()?;
    let keys: Vec<String> = proposals.iter().map(|p| proposal_key(p.kind, &p.members)).collect();
    let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();

    let mut changes = 0;
    // Remove first so that invoices freed here can be allocated again below.
    let mut stale: Vec<i64> = existing
        .iter()
        .filter(|(key, g)| {
            !wanted.contains(key.as_str())
                && (g.status == "proposed" || g.status == "auto_confirmed")
        })
        .map(|(_, g)| g.id)
        .collect();
    stale.sort_unstable();
    for id in stale {
        remove_effects(conn, business_id, id)?;
        conn.prepare_cached("DELETE FROM match_groups WHERE id = ?1")?.execute([id])?;
        changes += 1;
    }

    let mut written = Vec::new();
    for (p, key) in proposals.iter().zip(&keys) {
        let status = if p.auto { "auto_confirmed" } else { "proposed" };
        let Some(old) = existing.remove(key) else {
            // Two identical proposals in one run would break the unique key.
            let duplicate: bool = conn
                .prepare_cached(
                    "SELECT EXISTS (SELECT 1 FROM match_groups WHERE business_id = ?1
                         AND proposal_key = ?2)",
                )?
                .query_row(params![business_id, key], |r| r.get(0))?;
            if duplicate {
                continue;
            }
            let id = insert_group(conn, business_id, p, status, key)?;
            written.push((id, p.auto));
            if p.auto
                && let Some(rule) = p.rule_id
            {
                conn.execute(
                    "UPDATE match_rules SET times_applied = times_applied + 1 WHERE id = ?1",
                    [rule],
                )?;
            }
            continue;
        };
        if old.status == "approved" || old.status == "rejected" {
            continue;
        }
        let reasons = serde_json::to_string(&p.reasons)?;
        let same_members = members_of(conn, old.id)? == p.members;
        if same_members
            && old.status == status
            && old.confidence == p.confidence_ppm()
            && old.rank == p.rank
            && old.method == p.method
            && old.reasons == reasons
            && old.difference == p.difference
            && old.rule_id == p.rule_id
        {
            continue;
        }
        conn.prepare_cached(
            "UPDATE match_groups SET status = ?2, confidence_ppm = ?3, rank = ?4, method = ?5,
                 reasons_json = ?6, difference_minor = ?7, match_rule_id = ?8 WHERE id = ?1",
        )?
        .execute(params![
            old.id,
            status,
            p.confidence_ppm(),
            p.rank,
            p.method,
            reasons,
            p.difference,
            p.rule_id
        ])?;
        if !same_members {
            conn.execute("DELETE FROM match_members WHERE match_group_id = ?1", [old.id])?;
            insert_members(conn, business_id, old.id, &p.members)?;
        }
        written.push((old.id, p.auto || old.status == "auto_confirmed"));
    }
    for (id, has_effects) in &written {
        if *has_effects {
            write_effects(conn, business_id, *id)?;
        }
    }
    Ok(changes + written.len())
}

/// The invariants every stored match must satisfy. A failure rolls the change back.
pub fn check_conservation(conn: &Connection, business_id: i64) -> ApiResult<()> {
    let broken = |sql: String, what: &str| -> ApiResult<()> {
        let found: Option<i64> =
            conn.prepare(&sql)?.query_row([business_id], |r| r.get(0)).optional()?;
        match found {
            None => Ok(()),
            Some(id) => Err(ApiError::internal(format!(
                "a match would not add up ({what}, record {id}); nothing was changed"
            ))),
        }
    };
    broken(
        "SELECT g.id FROM match_groups g JOIN match_members m ON m.match_group_id = g.id
         WHERE g.business_id = ?1 GROUP BY g.id
         HAVING SUM(CASE WHEN m.role = 'target' THEN m.amount_minor ELSE 0 END)
             != SUM(CASE WHEN m.role = 'target' THEN 0 ELSE m.amount_minor END)
                + g.difference_minor"
            .into(),
        "the two sides differ",
    )?;
    let over = |kind: &str, table: &str| {
        format!(
            "SELECT m.record_id FROM match_groups g
             JOIN match_members m ON m.match_group_id = g.id
             JOIN {table} r ON r.id = m.record_id
             WHERE g.business_id = ?1 AND g.status IN {CONFIRMED} AND m.record_kind = '{kind}'
             GROUP BY m.record_id HAVING SUM(abs(m.amount_minor)) > abs(MAX(r.amount_minor))"
        )
    };
    broken(over("bank_transaction", "bank_transactions"), "a bank line is used twice")?;
    broken(over("payout", "payouts"), "a payout is used twice")?;
    broken(over("invoice", "customer_invoices"), "an invoice is paid more than once")?;
    broken(over("vendor_bill", "vendor_bills"), "a bill is paid more than once")
}
