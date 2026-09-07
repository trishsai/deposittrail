//! Answers about the one record the owner was looking at. Each finding cites that record or
//! what is linked to it, so an investigation never wanders to something else.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

use super::{Case, Cite, name_score};
use crate::agent::tools;
use crate::api::types::{Confidence, IdReq, RecordRef, RefKind};
use crate::dates::{add_days, days_between, iso, parse_iso};
use crate::error::ApiResult;

struct Txn {
    id: i64,
    on: String,
    amount: i64,
    text: String,
    source: i64,
}

impl Txn {
    fn cite(&self) -> Cite {
        Cite {
            kind: RefKind::BankTransaction,
            id: self.id,
            source_row_id: Some(self.source),
            label: format!("Bank deposit, {}", tools::clean(&self.text, 60)),
        }
    }
}

fn txn(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Option<Txn>> {
    Ok(conn
        .query_row(
            "SELECT posted_on, amount_minor, description_raw, source_row_id
             FROM bank_transactions WHERE id = ?1 AND business_id = ?2",
            [id, business_id],
            |r| {
                Ok(Txn { id, on: r.get(0)?, amount: r.get(1)?, text: r.get(2)?, source: r.get(3)? })
            },
        )
        .optional()?)
}

struct Invoice {
    id: i64,
    number: String,
    customer: String,
    issued: String,
    due: Option<String>,
    amount: i64,
    open: i64,
    status: String,
    source: i64,
}

impl Invoice {
    fn cite(&self) -> Cite {
        Cite {
            kind: RefKind::Invoice,
            id: self.id,
            source_row_id: Some(self.source),
            label: format!("Invoice {}", self.number),
        }
    }
}

/// Bank transfers tied to an invoice by a match group in one of the given states.
fn matched(conn: &Connection, invoice: i64, states: &str) -> ApiResult<Vec<(i64, i64)>> {
    let rows = conn
        .prepare(&format!(
            "SELECT g.id, b.record_id FROM match_members i
             JOIN match_groups g ON g.id = i.match_group_id AND g.status IN {states}
             JOIN match_members b ON b.match_group_id = g.id AND b.record_kind = 'bank_transaction'
             WHERE i.record_kind = 'invoice' AND i.record_id = ?1 ORDER BY g.rank, g.id"
        ))?
        .query_map([invoice], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn invoices(conn: &Connection, business_id: i64, subject: RecordRef) -> ApiResult<Vec<Invoice>> {
    let filter = match subject.kind {
        RefKind::Customer => {
            "customer_id = ?2 AND open_minor > 0 AND status NOT IN ('void','paid')"
        }
        _ => "id = ?2",
    };
    let rows = conn
        .prepare(&format!(
            "SELECT id, number, customer_name, issued_on, due_on, amount_minor, open_minor, status,
                    source_row_id
             FROM v_invoices WHERE business_id = ?1 AND {filter} ORDER BY due_on, id"
        ))?
        .query_map(params![business_id, subject.id], |r| {
            Ok(Invoice {
                id: r.get(0)?,
                number: r.get(1)?,
                customer: r.get(2)?,
                issued: r.get(3)?,
                due: r.get(4)?,
                amount: r.get(5)?,
                open: r.get(6)?,
                status: r.get(7)?,
                source: r.get(8)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

impl Case<'_> {
    fn day_text(&mut self, date: &str) -> String {
        parse_iso(date).map_or_else(|_| date.to_string(), |d| self.date(d))
    }
}

/// "Has a transfer arrived that might pay this invoice?", for one invoice or a customer's
/// open ones.
pub(super) fn invoice_transfers(case: &mut Case<'_>, subject: RecordRef) -> ApiResult<()> {
    let list = case.ctx.db.read(|c| invoices(c, case.business_id, subject))?;
    case.check(
        "Look for transfers for these invoices",
        "Read the invoices and bank records".into(),
    );
    if list.is_empty() {
        case.draft.headline = "Nothing is open here, so no transfer is expected.".into();
        case.draft.next_step = "No action is needed.".into();
        return Ok(());
    }
    let mut lines = Vec::new();
    let mut next = Vec::new();
    for i in list.iter().take(6) {
        let (number, customer) = (case.ident(&i.number), tools::clean(&i.customer, 60));
        let (amount, open) = (case.money(i.amount), case.money(i.open));
        let due = i.due.as_deref().map(|d| case.day_text(d));
        let due_text = due.map(|d| format!(", due {d}")).unwrap_or_default();
        case.find(
            format!("{number} to {customer} is for {amount}{due_text}; {open} is unpaid."),
            Some(i.open),
            Confidence::High,
            vec![i.cite()],
        );
        if i.status == "void" || i.status == "disputed" {
            lines.push(format!("{number} is {}.", i.status));
            continue;
        }
        let confirmed = case.ctx.db.read(|c| matched(c, i.id, "('auto_confirmed','approved')"))?;
        for (_, bank) in &confirmed {
            if let Some(t) = case.ctx.db.read(|c| txn(c, case.business_id, *bank))? {
                let (money, on) = (case.money(t.amount), case.day_text(&t.on));
                case.find(
                    format!("A transfer of {money} on {on} is confirmed against {number}."),
                    Some(t.amount),
                    Confidence::High,
                    vec![t.cite(), i.cite()],
                );
            }
        }
        if i.open <= 0 {
            lines.push(format!("{number} is paid."));
            continue;
        }
        let proposed = case.ctx.db.read(|c| matched(c, i.id, "('proposed')"))?;
        if !proposed.is_empty() {
            let mut shown = Vec::new();
            for (_, bank) in proposed.iter().take(3) {
                if let Some(t) = case.ctx.db.read(|c| txn(c, case.business_id, *bank))? {
                    let (money, on) = (case.money(t.amount), case.day_text(&t.on));
                    case.find(
                        format!("A transfer of {money} on {on} might pay {number}; it is waiting for your confirmation."),
                        Some(t.amount),
                        Confidence::Medium,
                        vec![t.cite(), i.cite()],
                    );
                    shown.push(format!("{money} on {on}"));
                }
            }
            lines.push(format!(
                "A transfer might pay {number}: {}. It is not confirmed yet.",
                shown.join(", or ")
            ));
            if let ([(group, _)], 1) = (proposed.as_slice(), list.len()) {
                case.propose(
                    "Approve this match",
                    format!("Records that transfer as payment of {number}. You can undo it."),
                    "match_approve",
                    json!({ "match_group_id": group }),
                );
            }
            next.push("Open the suggestion and confirm it if the customer's remittance agrees.");
            continue;
        }
        let loose: Vec<Txn> = case.ctx.db.read(|c| {
            let rows = c
                .prepare(
                    "SELECT id, posted_on, amount_minor, description_raw, source_row_id
                     FROM v_deposit_status
                     WHERE business_id = ?1 AND state = 'unexplained' AND posted_on >= ?2
                     ORDER BY posted_on DESC, id DESC",
                )?
                .query_map(params![case.business_id, i.issued], |r| {
                    Ok(Txn {
                        id: r.get(0)?,
                        on: r.get(1)?,
                        amount: r.get(2)?,
                        text: r.get(3)?,
                        source: r.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;
        let fits: Vec<&Txn> = loose
            .iter()
            .filter(|t| t.amount == i.open || name_score(&t.text, &i.customer) >= 2)
            .take(3)
            .collect();
        for t in &fits {
            let (money, on) = (case.money(t.amount), case.day_text(&t.on));
            let why = if t.amount == i.open {
                "the amount is the same"
            } else {
                "the payer name resembles the customer"
            };
            case.find(
                format!("A deposit of {money} on {on} could be for {number}: {why}."),
                Some(t.amount),
                Confidence::Low,
                vec![t.cite(), i.cite()],
            );
        }
        let late = i
            .due
            .as_deref()
            .and_then(|d| parse_iso(d).ok())
            .map(|d| days_between(d, case.as_of))
            .filter(|n| *n > 0)
            .map(|n| {
                let n = usize::try_from(n).unwrap_or(0);
                format!(", {} past due", case.count(n, "day", "days"))
            })
            .unwrap_or_default();
        if fits.is_empty() {
            lines.push(format!(
                "No transfer in your bank records pays {number}: {open} is still unpaid{late}."
            ));
            next.push("Send a reminder, or import newer bank records if it was paid recently.");
        } else {
            lines.push(format!(
                "A deposit might be for {number}, but nothing confirms it; {open} is unpaid{late}."
            ));
            next.push("Ask the sender which invoice the deposit covers.");
        }
    }
    case.draft.headline = lines.join(" ");
    case.draft.next_step = next.first().map_or("No action is needed.", |s| *s).into();
    Ok(())
}

/// The payout a bank line is matched or suggested to, if it is one.
pub(super) fn payout_of(case: &Case<'_>, bank: i64) -> ApiResult<Option<i64>> {
    case.ctx.db.read(|c| {
        Ok(c.query_row(
            "SELECT p.record_id FROM match_members b
             JOIN match_groups g ON g.id = b.match_group_id
                  AND g.status IN ('proposed','auto_confirmed','approved')
             JOIN match_members p ON p.match_group_id = g.id AND p.record_kind = 'payout'
             WHERE b.record_kind = 'bank_transaction' AND b.record_id = ?1
             ORDER BY g.status = 'proposed', g.rank LIMIT 1",
            [bank],
            |r| r.get(0),
        )
        .optional()?)
    })
}

/// What one bank deposit is, as far as the records say.
pub(super) fn deposit(case: &mut Case<'_>, bank: i64) -> ApiResult<()> {
    let Some(t) = case.ctx.db.read(|c| txn(c, case.business_id, bank))? else {
        case.draft.headline = "That bank line is no longer in your records.".into();
        case.draft.next_step = "Import the bank export again.".into();
        return Ok(());
    };
    let (money, on) = (case.money(t.amount), case.day_text(&t.on));
    let words = tools::clean(&t.text, 60);
    case.find(
        format!("{money} posted on {on} with the bank text \"{words}\"."),
        Some(t.amount),
        Confidence::High,
        vec![t.cite()],
    );
    if t.amount <= 0 {
        case.draft.headline =
            format!("This {money} line on {on} is money going out, not a deposit.");
        case.draft.next_step = "No action is needed.".into();
        return Ok(());
    }
    type Member = (String, String, i64);
    let members: Vec<Member> = case.ctx.db.read(|c| {
        let rows = c
            .prepare(
                "SELECT g.status, o.record_kind, o.record_id FROM match_members b
                 JOIN match_groups g ON g.id = b.match_group_id
                      AND g.status IN ('proposed','auto_confirmed','approved')
                 JOIN match_members o ON o.match_group_id = g.id AND o.id != b.id
                 WHERE b.record_kind = 'bank_transaction' AND b.record_id = ?1
                 ORDER BY g.status = 'proposed', g.rank, o.id LIMIT 6",
            )?
            .query_map([bank], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })?;
    for (status, kind, id) in &members {
        let kind: RefKind = serde_json::from_value(json!(kind))?;
        let record = RecordRef { kind, id: *id };
        let Ok(row) =
            case.ctx.db.read(|c| crate::matching::figures_evidence(c, case.business_id, record))
        else {
            continue;
        };
        let what = tools::clean(&row.description, 60);
        let amount = case.money(row.amount.minor);
        let lead = if status == "proposed" { "Suggested, not confirmed" } else { "Confirmed" };
        case.find(
            format!("{lead}: {what}, {amount}."),
            Some(row.amount.minor),
            if status == "proposed" { Confidence::Medium } else { Confidence::High },
            vec![Cite {
                kind,
                id: *id,
                source_row_id: row.sources.first().map(|s| s.source_row_id),
                label: what,
            }],
        );
    }
    let state: Option<(String, Option<String>)> = case.ctx.db.read(|c| {
        Ok(c.query_row(
            "SELECT state, explained_by FROM v_deposit_status WHERE id = ?1",
            [bank],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
    })?;
    let (headline, next) = match state {
        Some((s, Some(kind))) if s == "confirmed" && kind != "match" => (
            format!(
                "{money} on {on} is {}; it needs no invoice or payout to explain it.",
                match kind.as_str() {
                    "cash_deposit" => "cash paid in at the bank",
                    "interest" => "interest from your bank",
                    _ => "a loan advance",
                }
            ),
            "No action is needed.",
        ),
        Some((s, _)) if s == "confirmed" => {
            (format!("{money} on {on} is matched to the records above."), "No action is needed.")
        }
        Some((s, _)) if s == "suggested" => (
            format!("{money} on {on} has a suggested match that you have not confirmed."),
            "Open the suggestion and confirm or reject it.",
        ),
        Some(_) => {
            let day = parse_iso(&t.on)?;
            let twin: Option<String> = case.ctx.db.read(|c| {
                Ok(c.query_row(
                    "SELECT posted_on FROM bank_transactions
                     WHERE business_id = ?1 AND id != ?2 AND amount_minor = ?3
                       AND description_raw = ?4 AND posted_on BETWEEN ?5 AND ?6
                     ORDER BY posted_on LIMIT 1",
                    params![
                        case.business_id,
                        bank,
                        t.amount,
                        t.text,
                        iso(add_days(day, -5)?),
                        iso(add_days(day, 5)?)
                    ],
                    |r| r.get(0),
                )
                .optional()?)
            })?;
            match twin {
                Some(other) => {
                    let other = case.day_text(&other);
                    (
                        format!(
                            "The same {money} also posted on {other}, and nothing explains this one."
                        ),
                        "Ask your bank whether one of the two will be reversed.",
                    )
                }
                None => (
                    format!("Nothing imported explains the {money} received on {on}."),
                    "Import the records it belongs to, or choose them yourself.",
                ),
            }
        }
        None => (
            format!("{money} on {on} is a move between your own accounts."),
            "No action is needed.",
        ),
    };
    case.draft.headline = headline;
    case.draft.next_step = next.into();
    Ok(())
}

/// Whether one bill has been paid, and what stands in the way.
pub(super) fn bill(case: &mut Case<'_>, id: i64) -> ApiResult<()> {
    let bill = crate::payables::bill_get(case.ctx, IdReq { business_id: case.business_id, id })?;
    let s = &bill.summary;
    case.check("Read the bill and its payments", "Read this bill".into());
    let number = s.number.as_deref().map_or_else(String::new, |n| format!(" {}", case.ident(n)));
    let vendor = tools::clean(&s.vendor_name, 60);
    let amount = case.money(s.amount.minor);
    let cite = Cite {
        kind: RefKind::VendorBill,
        id,
        source_row_id: bill.sources.first().map(|r| r.source_row_id),
        label: format!("{vendor} bill{number}"),
    };
    let due = s.due_on.as_deref().map(|d| case.day_text(d));
    let due = due.map(|d| format!(", due {d}")).unwrap_or_default();
    case.find(
        format!("{vendor} bill{number} is for {amount}{due}."),
        Some(s.amount.minor),
        Confidence::High,
        vec![cite.clone()],
    );
    for payment in &bill.payments {
        let money = case.money(payment.amount.minor);
        let on = payment.date.as_deref().map(|d| case.day_text(d));
        let on = on.map(|d| format!(" on {d}")).unwrap_or_default();
        case.find(
            format!("{money} was paid{on}."),
            Some(payment.amount.minor),
            Confidence::High,
            vec![
                Cite {
                    kind: payment.r#ref.kind,
                    id: payment.r#ref.id,
                    source_row_id: payment.sources.first().map(|r| r.source_row_id),
                    label: tools::clean(&payment.description, 60),
                },
                cite.clone(),
            ],
        );
    }
    let paid = s.paid.minor;
    let paid_text = case.money(paid);
    let rest = case.money(s.amount.minor.saturating_sub(paid).max(0));
    let (headline, next) = if paid >= s.amount.minor {
        (format!("Yes: {paid_text} has been paid against this bill."), "No action is needed.")
    } else if paid > 0 {
        (format!("Partly: {paid_text} is paid and {rest} is left."), "Pay the rest when it is due.")
    } else {
        (
            format!("No payment of this bill is in your bank records; {rest} is unpaid."),
            "Check it against the delivery before paying.",
        )
    };
    case.draft.headline = headline;
    case.draft.next_step = next.into();
    Ok(())
}

/// Whether one repeating charge went up.
pub(super) fn series(case: &mut Case<'_>, id: i64) -> ApiResult<()> {
    let detail = crate::recurring::get(case.ctx, IdReq { business_id: case.business_id, id })?;
    let name = tools::clean(&detail.summary.name, 60);
    case.check("Read every charge of this series", "Read this repeating charge".into());
    let history = detail.occurrences;
    let mut sorted: Vec<_> = history.iter().collect();
    sorted.sort_by(|a, b| a.date.cmp(&b.date));
    let cite = |o: &crate::api::types::EvidenceRow| Cite {
        kind: o.r#ref.kind,
        id: o.r#ref.id,
        source_row_id: o.sources.first().map(|r| r.source_row_id),
        label: name.clone(),
    };
    let series_cite =
        Cite { kind: RefKind::RecurringSeries, id, source_row_id: None, label: name.clone() };
    let Some(last) = sorted.last() else {
        case.draft.headline = format!("No charges from {name} are in your records.");
        case.draft.next_step = "Import the bank and card exports.".into();
        return Ok(());
    };
    let now = last.amount.minor;
    let at = sorted.iter().rposition(|o| o.amount.minor != now);
    let now_text = case.money(now);
    match at {
        Some(at) if sorted[at].amount.minor < now => {
            let (old, new) = (sorted[at], sorted[at + 1]);
            let was = case.money(old.amount.minor);
            let on = new.date.as_deref().map(|d| case.day_text(d)).unwrap_or_default();
            let statement = format!("{name} rose from {was} to {now_text} on {on}.");
            case.find(
                statement.clone(),
                Some(now),
                Confidence::High,
                vec![series_cite, cite(old), cite(new)],
            );
            case.draft.headline = statement;
            case.draft.next_step = "Compare it with your agreement or latest statement.".into();
        }
        _ => {
            let on = last.date.as_deref().map(|d| case.day_text(d)).unwrap_or_default();
            let statement = format!("{name} last charged {now_text} on {on} and has not gone up.");
            case.find(
                statement.clone(),
                Some(now),
                Confidence::High,
                vec![series_cite, cite(last)],
            );
            case.draft.headline = statement;
            case.draft.next_step = "No action is needed.".into();
        }
    }
    Ok(())
}

/// "What happened here and what should I do?", from the review item itself.
pub(super) fn review_item(case: &mut Case<'_>, id: i64) -> ApiResult<()> {
    let detail = crate::exceptions::get(case.ctx, IdReq { business_id: case.business_id, id })?;
    case.check("Open the review item", "Read this item and its evidence".into());
    let cites: Vec<Cite> = detail
        .evidence
        .iter()
        .take(8)
        .map(|e| Cite {
            kind: e.r#ref.kind,
            id: e.r#ref.id,
            source_row_id: e.sources.first().map(|r| r.source_row_id),
            label: tools::clean(&e.description, 60),
        })
        .collect();
    case.find(
        detail.explanation.clone(),
        detail.summary.cash_impact.as_ref().map(|m| m.minor),
        Confidence::High,
        cites,
    );
    let sentence = |text: &str| format!("{}.", text.trim_end_matches('.'));
    case.draft.headline = format!(
        "{} {}",
        sentence(&detail.summary.title),
        sentence(&tools::clean(&detail.summary.summary, 240))
    );
    case.draft.next_step =
        detail.actions.iter().find(|a| !a.op.starts_with("exception_")).map_or_else(
            || "Check the records above, then mark the item resolved.".into(),
            |a| match a.op.as_str() {
                "match_approve" => {
                    "Review the suggested match and approve it if it is right.".into()
                }
                _ => sentence(&a.label),
            },
        );
    Ok(())
}
