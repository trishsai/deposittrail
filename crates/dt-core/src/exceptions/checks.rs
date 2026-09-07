//! The money-in conditions, each read straight from the stored records and matches.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};

use super::Raise;
use crate::api::types::{ExceptionKind, RecordRef, RefKind};
use crate::dates::{add_days, iso, parse_iso, spoken, spoken_iso};
use crate::error::ApiResult;
use crate::matching::{add_business_days, business_days_after};
use crate::money::Money;

struct Plain {
    id: i64,
    date: String,
    amount: i64,
    description: String,
    identity: String,
    choices: i64,
}

/// "FERNHILL HOSP GRP" as "Fernhill Hosp Grp".
fn title_case(text: &str) -> String {
    text.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The deposits a grouped payer item stands for. Empty for any other fingerprint.
pub(super) fn payer_members(
    conn: &Connection,
    business_id: i64,
    fingerprint: &str,
) -> ApiResult<Vec<i64>> {
    let Some(rest) = fingerprint.strip_prefix("money_in/payer/") else { return Ok(Vec::new()) };
    let mut parts = rest.splitn(3, '/');
    let (Some(state), Some(_), Some(payer)) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(Vec::new());
    };
    let state = if state == "s" { "suggested" } else { "unexplained" };
    let rows: Vec<(i64, String)> = conn
        .prepare(
            "SELECT id, description_raw FROM v_deposit_status
             WHERE business_id = ?1 AND state = ?2 ORDER BY posted_on DESC, id DESC",
        )?
        .query_map(params![business_id, state], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, d)| crate::matching::payer_text(d) == payer)
        .map(|(id, _)| id)
        .collect())
}

struct Found<'a> {
    conn: &'a Connection,
    business_id: i64,
    currency: &'a str,
    as_of: Date,
    out: Vec<Raise>,
}

impl Found<'_> {
    fn money(&self, minor: i64) -> Money {
        Money::new(minor, self.currency)
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        kind: ExceptionKind,
        fingerprint: String,
        title: String,
        summary: String,
        subject: (RefKind, i64),
        impact: i64,
        due_on: Option<Date>,
    ) {
        self.out.push(Raise {
            kind,
            fingerprint: format!("money_in/{fingerprint}"),
            title,
            summary,
            subject: RecordRef { kind: subject.0, id: subject.1 },
            cash_impact_minor: Some(impact),
            due_on,
            category_id: None,
            breaks_buffer: false,
        });
    }

    /// Payouts past their date with nothing in the bank.
    fn late_payouts(&mut self) -> ApiResult<()> {
        let (first, last): (Option<String>, Option<String>) = self.conn.query_row(
            "SELECT MIN(t.posted_on), MAX(t.posted_on) FROM bank_transactions t
             JOIN accounts a ON a.id = t.account_id
             WHERE t.business_id = ?1 AND a.kind IN ('checking','savings','cash')",
            [self.business_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (Some(first), Some(last)) = (first, last) else { return Ok(()) };
        // Only claim lateness for days the imported bank records cover.
        let first = parse_iso(&first)?;
        let day = parse_iso(&last)?.min(self.as_of);
        type Row =
            (i64, String, String, String, Option<String>, i64, Option<i64>, String, Option<String>);
        let rows: Vec<Row> = self
            .conn
            .prepare(
                "SELECT p.id, p.external_id, c.name, p.created_on, p.arrival_on, p.amount_minor,
                        c.payout_lag_days, c.key,
                        (SELECT g.method FROM match_members m
                         JOIN match_groups g ON g.id = m.match_group_id
                         WHERE m.record_kind = 'payout' AND m.record_id = p.id
                           AND g.status = 'proposed' ORDER BY g.rank LIMIT 1)
                 FROM payouts p JOIN processors c ON c.id = p.processor_id
                 WHERE p.business_id = ?1 AND p.status NOT IN ('failed','canceled')
                   AND p.amount_minor > 0 AND p.created_on <= ?2
                   AND NOT EXISTS (SELECT 1 FROM match_members m
                       JOIN match_groups g ON g.id = m.match_group_id
                       WHERE m.record_kind = 'payout' AND m.record_id = p.id
                         AND g.status IN ('auto_confirmed','approved'))
                 ORDER BY p.created_on, p.id",
            )?
            .query_map(params![self.business_id, iso(self.as_of)], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        for (id, external, processor, created, arrival, amount, lag, key, proposed) in rows {
            let expected = match arrival {
                Some(d) => parse_iso(&d)?,
                None => add_business_days(parse_iso(&created)?, lag.unwrap_or(2)),
            };
            let late = business_days_after(expected, day);
            // A deposit that disagrees is worth saying at once; lateness needs bank records.
            let differs = proposed.as_deref() == Some("amount_differs");
            if !differs && (expected < first || late < 1) {
                continue;
            }
            let amount_text = self.money(amount);
            match proposed.as_deref() {
                Some("amount_differs") => self.add(
                    ExceptionKind::ProcessorBankMismatch,
                    format!("bank_differs/{key}/{external}"),
                    format!("{processor} payout of {amount_text} does not match the bank"),
                    "A deposit arrived around the expected date with a different amount. Compare \
                         them and approve the match with its difference, or reject it."
                        .to_string(),
                    (RefKind::Payout, id),
                    amount,
                    Some(expected),
                ),
                // An exact candidate is waiting for the owner; the deposit's case covers it.
                Some(_) => {}
                None if late >= 3 => self.add(
                    ExceptionKind::MissingDeposit,
                    format!("missing/{key}/{external}"),
                    format!("{processor} payout of {amount_text} has not arrived"),
                    format!(
                        "It was expected on {} and the bank records through {} do not show \
                         it. Check the processor's dashboard and ask them to trace it.",
                        spoken(expected, self.as_of),
                        spoken(day, self.as_of)
                    ),
                    (RefKind::Payout, id),
                    amount,
                    Some(expected),
                ),
                None => self.add(
                    ExceptionKind::DelayedPayout,
                    format!("delayed/{key}/{external}"),
                    format!("{processor} payout of {amount_text} is late"),
                    format!(
                        "It was expected on {}. Payouts often arrive a day or two late; \
                         import newer bank records to check again.",
                        spoken(expected, self.as_of)
                    ),
                    (RefKind::Payout, id),
                    amount,
                    Some(expected),
                ),
            }
        }
        Ok(())
    }

    /// Payouts whose own lines do not add up to their amount.
    fn payout_breakdowns(&mut self) -> ApiResult<()> {
        let rows: Vec<(i64, String, String, String, i64, i64)> = self
            .conn
            .prepare(
                "WITH parts AS (
                     SELECT payout_id, SUM(amount_minor) AS total FROM payout_components
                     WHERE business_id = ?1 GROUP BY payout_id),
                 entries AS (
                     SELECT payout_id, SUM(net_minor) AS total FROM processor_balance_entries
                     WHERE business_id = ?1 AND payout_id IS NOT NULL
                       AND entry_type NOT IN ('payout','transfer') GROUP BY payout_id)
                 SELECT p.id, p.external_id, c.name, c.key, p.amount_minor,
                        COALESCE(parts.total, entries.total)
                 FROM payouts p JOIN processors c ON c.id = p.processor_id
                 LEFT JOIN parts ON parts.payout_id = p.id
                 LEFT JOIN entries ON entries.payout_id = p.id
                 WHERE p.business_id = ?1 AND p.status NOT IN ('failed','canceled')
                   AND COALESCE(parts.total, entries.total) != p.amount_minor
                 ORDER BY p.id",
            )?
            .query_map([self.business_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?
            .collect::<Result<_, _>>()?;
        for (id, external, processor, key, amount, total) in rows {
            let gap = amount.saturating_sub(total).saturating_abs();
            self.add(
                ExceptionKind::ProcessorBankMismatch,
                format!("breakdown/{key}/{external}"),
                format!("{processor} records do not add up to a payout"),
                format!(
                    "The payout is {} but its sales, refunds and fees add up to {}. Import the \
                     full activity export, or ask {processor} about the difference.",
                    self.money(amount),
                    self.money(total)
                ),
                (RefKind::Payout, id),
                gap,
                None,
            );
        }
        Ok(())
    }

    fn differences(&mut self) -> ApiResult<()> {
        let rows: Vec<(i64, String, i64, String, i64)> = self
            .conn
            .prepare(
                "SELECT g.id, g.proposal_key, g.difference_minor, t.posted_on, t.amount_minor
                 FROM match_groups g
                 JOIN bank_transactions t ON t.id = g.anchor_id AND g.anchor_kind = 'bank_transaction'
                 WHERE g.business_id = ?1 AND g.status IN ('auto_confirmed','approved')
                   AND g.difference_minor != 0 ORDER BY g.id",
            )?
            .query_map([self.business_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<_, _>>()?;
        for (id, key, difference, date, amount) in rows {
            let gap = difference.saturating_abs();
            self.add(
                ExceptionKind::UnexplainedDifference,
                format!("difference/{key}"),
                format!("{} of a matched amount is unexplained", self.money(gap)),
                format!(
                    "The bank line of {} on {} and the records matched to it differ by {}. \
                     Find the missing record or confirm the reason.",
                    self.money(amount.saturating_abs()),
                    spoken_iso(&date, self.as_of),
                    self.money(gap)
                ),
                (RefKind::MatchGroup, id),
                gap,
                None,
            );
        }
        Ok(())
    }

    /// Deposits that wait for a suggestion to be approved, and those nothing explains.
    fn open_deposits(&mut self) -> ApiResult<()> {
        let has_invoices: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM customer_invoices WHERE business_id = ?1)",
            [self.business_id],
            |r| r.get(0),
        )?;
        let has_payouts: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM payouts WHERE business_id = ?1)",
            [self.business_id],
            |r| r.get(0),
        )?;
        if !has_invoices && !has_payouts {
            return Ok(());
        }
        let suggestions: HashMap<i64, (i64, bool)> = self
            .conn
            .prepare(
                "SELECT m.record_id, COUNT(*), MIN(g.method = 'amount_differs')
                 FROM match_groups g JOIN match_members m ON m.match_group_id = g.id
                 WHERE g.business_id = ?1 AND g.status = 'proposed'
                   AND m.record_kind = 'bank_transaction' AND m.role = 'target'
                 GROUP BY m.record_id",
            )?
            .query_map([self.business_id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<Result<_, _>>()?;
        type Row = (i64, i64, String, i64, String, bool);
        let rows: Vec<Row> = self
            .conn
            .prepare(
                "SELECT v.id, v.account_id, v.posted_on, v.amount_minor, v.description_raw,
                        EXISTS (SELECT 1 FROM exception_cases e WHERE e.business_id = ?1
                            AND e.subject_kind = 'bank_transaction' AND e.subject_id = v.id
                            AND e.status IN ('open','snoozed')
                            AND substr(e.fingerprint, 1, 16) = 'money_in_search/')
                 FROM v_deposit_status v
                 WHERE v.business_id = ?1 AND v.posted_on <= ?2
                   AND v.state IN ('suggested','unexplained')
                 ORDER BY v.posted_on, v.id",
            )?
            .query_map(params![self.business_id, iso(self.as_of)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut twin = self.conn.prepare(
            "SELECT t.posted_on FROM bank_transactions t
             WHERE t.account_id = ?1 AND t.posted_on >= ?2 AND t.posted_on <= ?3
               AND t.amount_minor = ?4 AND t.description_raw = ?5 AND t.id != ?6
               AND EXISTS (SELECT 1 FROM match_members m
                   JOIN match_groups g ON g.id = m.match_group_id
                   WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                     AND g.status IN ('auto_confirmed','approved'))
             ORDER BY t.posted_on LIMIT 1",
        )?;
        // Deposits whose one suggestion pays customer invoices: (how many, first customer).
        let mut covers: HashMap<i64, (i64, String)> = HashMap::new();
        let mut customer = self.conn.prepare(
            "SELECT c.name FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
             WHERE i.id = ?1",
        )?;
        for (invoice, a) in crate::matching::awaiting_confirmation(self.conn, self.business_id)? {
            let name: String = customer.query_row([invoice], |r| r.get(0))?;
            covers.entry(a.bank_transaction_id).or_insert((0, name)).0 += 1;
        }
        // Deposits with nothing special to say, to be grouped by payer.
        let mut plain: Vec<Plain> = Vec::new();
        for (id, account, date, amount, description, too_many) in rows {
            let posted = parse_iso(&date)?;
            let (choices, only_differs) = suggestions.get(&id).copied().unwrap_or((0, false));
            // The payout that disagrees with this deposit already has its own case.
            if only_differs {
                continue;
            }
            let text = self.money(amount);
            let identity = format!("{account}/{date}/{amount}/{description}");
            let first: Option<String> = if choices == 0 {
                twin.query_row(
                    params![account, iso(add_days(posted, -5)?), date, amount, description, id],
                    |r| r.get(0),
                )
                .optional()?
            } else {
                None
            };
            if let Some(first) = first {
                self.add(
                    ExceptionKind::DuplicateDeposit,
                    format!("duplicate/{identity}"),
                    format!("A deposit of {text} appears twice"),
                    format!(
                        "\"{description}\" posted on {} and again on {}, and only one is \
                         explained. Ask your bank whether the second will be reversed.",
                        spoken_iso(&first, self.as_of),
                        spoken_iso(&date, self.as_of)
                    ),
                    (RefKind::BankTransaction, id),
                    amount,
                    None,
                );
            } else if let Some((count, name)) = covers.get(&id) {
                let noun = if *count == 1 { "invoice" } else { "invoices" };
                self.add(
                    ExceptionKind::UnmatchedTransfer,
                    format!("unmatched/{identity}"),
                    format!("Confirm what the {text} deposit pays"),
                    format!(
                        "It looks like payment for {count} {noun} from {name}. Confirm the match \
                         before chasing anything it covers."
                    ),
                    (RefKind::BankTransaction, id),
                    amount,
                    None,
                );
            } else if !too_many {
                plain.push(Plain { id, date, amount, description, identity, choices });
            }
        }
        self.payers(plain)
    }

    /// One item per payer and kind of decision, however many deposits it covers.
    fn payers(&mut self, plain: Vec<Plain>) -> ApiResult<()> {
        let dismissed: std::collections::HashSet<i64> = self
            .conn
            .prepare(
                "SELECT subject_id FROM exception_cases WHERE business_id = ?1
                     AND subject_kind = 'bank_transaction' AND status = 'dismissed'
                     AND substr(fingerprint, 1, 19) = 'money_in/unmatched/'",
            )?
            .query_map([self.business_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut groups: Vec<((bool, String), Vec<Plain>)> = Vec::new();
        for p in plain {
            let payer = crate::matching::payer_text(&p.description);
            // A deposit already set aside keeps its own item, so it stays set aside.
            let key = if payer.is_empty() || dismissed.contains(&p.id) {
                (p.choices > 0, format!("#{}", p.id))
            } else {
                (p.choices > 0, payer)
            };
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => g.1.push(p),
                None => groups.push((key, vec![p])),
            }
        }
        for ((suggested, payer), members) in groups {
            let today = self.as_of;
            if let [one] = members.as_slice() {
                let summary = match one.choices {
                    0 => "Nothing imported explains it. Import the matching records or choose \
                          them yourself."
                        .to_string(),
                    1 => "One suggested match is waiting for your approval.".to_string(),
                    n => format!("{n} matches are possible. Choose the right one."),
                };
                self.add(
                    ExceptionKind::UnmatchedTransfer,
                    format!("unmatched/{}", one.identity),
                    format!("Deposit of {} needs a match", self.money(one.amount)),
                    format!(
                        "\"{}\" on {}. {summary}",
                        one.description,
                        spoken_iso(&one.date, today)
                    ),
                    (RefKind::BankTransaction, one.id),
                    one.amount,
                    None,
                );
                continue;
            }
            let total = members.iter().fold(0i64, |a, m| a.saturating_add(m.amount));
            let (Some(first), Some(last)) = (members.first(), members.last()) else { continue };
            let n = members.len();
            let name = title_case(&payer);
            let range = format!(
                "{} in all, from {} to {}.",
                self.money(total),
                spoken_iso(&first.date, today),
                spoken_iso(&last.date, today)
            );
            let (title, rest) = if suggested {
                (
                    format!("{n} deposits from {name} wait for you"),
                    "Each has a suggested match. Approve them from Money in; ticking \
                     \"remember this\" records the payer's name for later imports.",
                )
            } else {
                (
                    format!("{n} deposits from {name} are not explained"),
                    "Nothing imported explains them. Import the matching records or choose them \
                     yourself.",
                )
            };
            let state = if suggested { "s" } else { "u" };
            let (date, id) = (last.date.clone(), last.id);
            self.add(
                ExceptionKind::UnmatchedTransfer,
                format!("payer/{state}/{date}/{payer}"),
                title,
                format!("{range} {rest}"),
                (RefKind::BankTransaction, id),
                total,
                None,
            );
        }
        Ok(())
    }

    /// Refunds the processor reports that never came out of a payout.
    fn refunds(&mut self) -> ApiResult<()> {
        let before = iso(add_days(self.as_of, -7)?);
        let rows: Vec<(i64, String, String, String, i64, String)> = self
            .conn
            .prepare(
                "SELECT r.id, r.external_id, c.name, c.key, r.amount_minor, r.refunded_date
                 FROM refunds r JOIN processors c ON c.id = r.processor_id
                 WHERE r.business_id = ?1 AND r.payout_id IS NULL AND r.refunded_date <= ?2
                   AND EXISTS (SELECT 1 FROM processor_balance_entries e
                       WHERE e.processor_id = r.processor_id AND e.occurred_date >= r.refunded_date)
                   AND NOT EXISTS (SELECT 1 FROM processor_balance_entries e
                       WHERE e.processor_id = r.processor_id AND e.entry_type = 'refund'
                         AND abs(e.gross_minor) = r.amount_minor
                         AND (e.sale_id IS NULL OR r.sale_id IS NULL OR e.sale_id = r.sale_id)
                         AND e.occurred_date >= date(r.refunded_date, '-3 days')
                         AND e.occurred_date <= date(r.refunded_date, '+14 days'))
                 ORDER BY r.id",
            )?
            .query_map(params![self.business_id, before], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?
            .collect::<Result<_, _>>()?;
        for (id, external, processor, key, amount, date) in rows {
            self.add(
                ExceptionKind::UnaccountedRefund,
                format!("refund/{key}/{external}"),
                format!("Refund of {} is not in any payout", self.money(amount)),
                format!(
                    "{processor} recorded the refund on {}, but its activity shows no money \
                     taken back. Check how the customer was refunded.",
                    spoken_iso(&date, self.as_of)
                ),
                (RefKind::Refund, id),
                amount,
                None,
            );
        }
        Ok(())
    }

    /// Open disputes that stand out: repeated within 90 days, or with no sale behind them.
    fn chargebacks(&mut self) -> ApiResult<()> {
        let rows: Vec<(i64, String, i64, i64, bool, i64)> = self
            .conn
            .prepare(
                "SELECT c.id, c.external_id, c.amount_minor, c.fee_minor, c.sale_id IS NULL,
                        (SELECT COUNT(*) FROM chargebacks o WHERE o.business_id = c.business_id
                             AND o.processor_id IS c.processor_id AND o.id != c.id
                             AND o.opened_on >= date(c.opened_on, '-90 days')
                             AND o.opened_on <= c.opened_on)
                 FROM chargebacks c
                 WHERE c.business_id = ?1 AND c.status IN ('needs_response','under_review','unknown')
                 ORDER BY c.id",
            )?
            .query_map([self.business_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?
            .collect::<Result<_, _>>()?;
        for (id, external, amount, fee, no_sale, earlier) in rows {
            let why = if earlier > 0 {
                "It is not the first dispute in 90 days."
            } else if no_sale {
                "No imported sale matches it."
            } else {
                continue;
            };
            let total = amount.saturating_add(fee);
            self.add(
                ExceptionKind::UnusualChargeback,
                format!("chargeback/{external}"),
                format!("Unusual dispute of {}", self.money(amount)),
                format!("{why} Review the order before responding."),
                (RefKind::Chargeback, id),
                total,
                None,
            );
        }
        Ok(())
    }
}

pub(super) fn find(
    conn: &Connection,
    business_id: i64,
    currency: &str,
    as_of: Date,
) -> ApiResult<Vec<Raise>> {
    let mut found = Found { conn, business_id, currency, as_of, out: Vec::new() };
    found.late_payouts()?;
    found.payout_breakdowns()?;
    found.differences()?;
    found.open_deposits()?;
    found.refunds()?;
    found.chargebacks()?;
    Ok(found.out)
}
