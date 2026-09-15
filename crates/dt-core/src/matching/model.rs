//! The records the engine works from, loaded once per run with indexed queries.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::Date;
use rusqlite::{Connection, Row, params};
use serde_json::Value;

use super::text::{add_business_days, full_words, hint_words, normalize};
use crate::dates::parse_iso;
use crate::error::ApiResult;

pub struct Txn {
    pub id: i64,
    pub account_id: i64,
    pub account_kind: String,
    pub date: Date,
    /// Signed: positive is money in.
    pub amount: i64,
    pub currency: String,
    /// Normalised description, counterparty and reference.
    pub text: String,
    pub description: String,
}

pub struct Payout {
    pub id: i64,
    pub processor_id: i64,
    pub external_id: String,
    pub bank_reference: Option<String>,
    pub created: Date,
    /// Arrival date from the processor, or the creation date plus its usual lag.
    pub expected: Date,
    pub amount: i64,
    pub currency: String,
}

pub struct Processor {
    pub id: i64,
    pub name: String,
    /// Phrases that show a bank line came from this processor.
    pub phrases: Vec<String>,
}

/// A customer or a vendor.
pub struct Party {
    pub id: i64,
    pub name: String,
    pub full: Vec<String>,
    pub hints: Vec<String>,
    /// Alternative names: (normalised phrase, rule that taught it).
    pub aliases: Vec<(String, Option<i64>)>,
}

/// An invoice or bill with something left to pay.
pub struct Item {
    pub id: i64,
    pub party_id: i64,
    pub number: String,
    pub issued: Date,
    pub due: Option<Date>,
    pub remaining: i64,
    pub currency: String,
}

pub struct Payment {
    pub customer_id: Option<i64>,
    pub date: Date,
    pub amount: i64,
}

pub struct BatchEntry {
    pub id: i64,
    pub processor_id: i64,
    pub date: Date,
    pub net: i64,
    pub currency: String,
}

pub struct Rule {
    pub id: i64,
    pub kind: String,
    pub criteria: Value,
}

#[derive(Default)]
pub struct Model {
    pub txns: Vec<Txn>,
    pub payouts: Vec<Payout>,
    pub processors: Vec<Processor>,
    pub customers: Vec<Party>,
    pub vendors: Vec<Party>,
    pub invoices: Vec<Item>,
    pub bills: Vec<Item>,
    pub payments: Vec<Payment>,
    pub batch_entries: Vec<BatchEntry>,
    pub rules: Vec<Rule>,
    /// Records the owner has already placed in an approved match.
    pub taken: HashSet<(&'static str, i64)>,
    /// Keys of matches the owner decided; never proposed or rewritten again.
    pub owner_keys: HashSet<String>,
    /// (bank transaction, other record) pairs the owner rejected.
    pub rejected_pairs: HashSet<(i64, String, i64)>,
    /// Bank transactions with a rejection: never confirmed by a rule afterwards.
    pub no_auto: HashSet<i64>,
}

pub fn date_at(r: &Row<'_>, index: usize) -> rusqlite::Result<Date> {
    let text: String = r.get(index)?;
    parse_iso(&text)
        .map_err(|_| rusqlite::Error::InvalidColumnType(index, text, rusqlite::types::Type::Text))
}

fn opt_date(r: &Row<'_>, index: usize) -> rusqlite::Result<Option<Date>> {
    let text: Option<String> = r.get(index)?;
    Ok(text.and_then(|t| parse_iso(&t).ok()))
}

/// The bank lines of one rejected match, and the records rejected with them.
type Rejected = (Vec<i64>, Vec<(String, i64)>);

fn all<T>(
    conn: &Connection,
    sql: &str,
    business_id: i64,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> ApiResult<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![business_id], map)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Fill in the processor's own identifiers: entries, sales and fees that name a payout or a
/// sale by the processor's id but were imported before it was.
pub fn link_processor_ids(conn: &Connection, business_id: i64) -> ApiResult<()> {
    conn.execute(
        "UPDATE processor_balance_entries SET payout_id = (
             SELECT p.id FROM payouts p WHERE p.business_id = ?1
              AND p.processor_id = processor_balance_entries.processor_id
              AND p.external_id = processor_balance_entries.payout_external_id)
         WHERE business_id = ?1 AND payout_id IS NULL AND payout_external_id IS NOT NULL
           AND EXISTS (SELECT 1 FROM payouts p WHERE p.business_id = ?1
              AND p.processor_id = processor_balance_entries.processor_id
              AND p.external_id = processor_balance_entries.payout_external_id)",
        [business_id],
    )?;
    Ok(())
}

pub fn processor_phrases(key: &str, name: &str) -> Vec<String> {
    let mut phrases = vec![normalize(key)];
    let words = full_words(name);
    if let Some(first) = words.first()
        && first.len() >= 4
    {
        phrases.push(format!(" {first} "));
    }
    if key.eq_ignore_ascii_case("square") {
        phrases.push(" sq ".into());
    }
    phrases.dedup();
    phrases
}

fn parties(
    conn: &Connection,
    business_id: i64,
    table: &str,
    alias_table: &str,
    key: &str,
) -> ApiResult<Vec<Party>> {
    // Table names are literals from `load`.
    let mut out = all(
        conn,
        &format!("SELECT id, name FROM {table} WHERE business_id = ?1 ORDER BY id"),
        business_id,
        |r| {
            let name: String = r.get(1)?;
            Ok(Party {
                id: r.get(0)?,
                full: full_words(&name),
                hints: hint_words(&name),
                name,
                aliases: Vec::new(),
            })
        },
    )?;
    let index: HashMap<i64, usize> = out.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let aliases = all(
        conn,
        &format!(
            "SELECT a.{key}, a.alias, a.match_rule_id FROM {alias_table} a
             LEFT JOIN match_rules r ON r.id = a.match_rule_id
             WHERE a.business_id = ?1 AND COALESCE(r.enabled, 1) = 1 ORDER BY a.id"
        ),
        business_id,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)),
    )?;
    for (party, alias, rule) in aliases {
        let phrase = normalize(&alias);
        if let Some(&i) = index.get(&party)
            && phrase.trim().len() >= 3
        {
            out[i].aliases.push((phrase, rule));
        }
    }
    Ok(out)
}

impl Model {
    pub fn load(conn: &Connection, business_id: i64) -> ApiResult<Self> {
        let mut m = Model::default();
        m.load_owner_state(conn, business_id)?;
        m.txns = all(
            conn,
            "SELECT t.id, t.account_id, a.kind, t.posted_on, t.amount_minor, t.currency,
                    t.description_raw, t.counterparty_raw, t.reference
             FROM bank_transactions t JOIN accounts a ON a.id = t.account_id
             WHERE t.business_id = ?1 ORDER BY t.posted_on, t.id",
            business_id,
            |r| {
                let description: String = r.get(6)?;
                let extra: [Option<String>; 2] = [r.get(7)?, r.get(8)?];
                let mut joined = description.clone();
                for part in extra.into_iter().flatten() {
                    joined.push(' ');
                    joined.push_str(&part);
                }
                Ok(Txn {
                    id: r.get(0)?,
                    account_id: r.get(1)?,
                    account_kind: r.get(2)?,
                    date: date_at(r, 3)?,
                    amount: r.get(4)?,
                    currency: r.get(5)?,
                    text: normalize(&joined),
                    description,
                })
            },
        )?;
        m.processors = all(
            conn,
            "SELECT id, key, name FROM processors WHERE business_id = ?1 ORDER BY id",
            business_id,
            |r| {
                let (key, name): (String, String) = (r.get(1)?, r.get(2)?);
                Ok(Processor { id: r.get(0)?, phrases: processor_phrases(&key, &name), name })
            },
        )?;
        m.payouts = all(
            conn,
            "SELECT p.id, p.processor_id, p.external_id, p.bank_reference, p.created_on,
                    p.arrival_on, p.amount_minor, p.currency, c.payout_lag_days
             FROM payouts p JOIN processors c ON c.id = p.processor_id
             WHERE p.business_id = ?1 AND p.status NOT IN ('failed','canceled')
               AND p.amount_minor > 0 ORDER BY p.created_on, p.id",
            business_id,
            |r| {
                let created = date_at(r, 4)?;
                let lag: Option<i64> = r.get(8)?;
                Ok(Payout {
                    id: r.get(0)?,
                    processor_id: r.get(1)?,
                    external_id: r.get(2)?,
                    bank_reference: r.get(3)?,
                    created,
                    expected: opt_date(r, 5)?
                        .unwrap_or_else(|| add_business_days(created, lag.unwrap_or(2))),
                    amount: r.get(6)?,
                    currency: r.get(7)?,
                })
            },
        )?;
        m.customers = parties(conn, business_id, "customers", "customer_aliases", "customer_id")?;
        m.vendors = parties(conn, business_id, "vendors", "vendor_aliases", "vendor_id")?;
        // What is left to pay ignores allocations made by rules, which each run recomputes.
        m.invoices = all(
            conn,
            "SELECT i.id, i.customer_id, i.number, i.issued_on, i.due_on, i.amount_minor,
                    i.currency,
                    i.amount_minor - COALESCE((SELECT SUM(a.amount_minor)
                        FROM invoice_allocations a
                        LEFT JOIN match_groups g ON g.id = a.match_group_id
                        WHERE a.invoice_id = i.id
                          AND COALESCE(g.status, 'approved') = 'approved'), 0)
             FROM customer_invoices i
             WHERE i.business_id = ?1 AND i.status NOT IN ('void','disputed')
             ORDER BY i.issued_on, i.id",
            business_id,
            item,
        )?;
        m.bills = all(
            conn,
            "SELECT b.id, b.vendor_id, COALESCE(b.number, ''), b.issued_on, b.due_on,
                    b.amount_minor, b.currency,
                    b.amount_minor - COALESCE((SELECT SUM(p.amount_minor)
                        FROM vendor_bill_payments p
                        LEFT JOIN match_groups g ON g.id = p.match_group_id
                        WHERE p.bill_id = b.id
                          AND COALESCE(g.status, 'approved') = 'approved'), 0)
             FROM vendor_bills b
             WHERE b.business_id = ?1 AND b.status NOT IN ('void','disputed')
               AND b.id NOT IN (SELECT bill_id FROM bill_duplicate_marks)
             ORDER BY b.issued_on, b.id",
            business_id,
            item,
        )?;
        m.invoices.retain(|i| i.remaining > 0);
        m.bills.retain(|i| i.remaining > 0);
        m.payments = all(
            conn,
            "SELECT customer_id, received_on, amount_minor FROM customer_payments
             WHERE business_id = ?1 AND processor_id IS NULL ORDER BY received_on, id",
            business_id,
            |r| Ok(Payment { customer_id: r.get(0)?, date: date_at(r, 1)?, amount: r.get(2)? }),
        )?;
        m.batch_entries = all(
            conn,
            "SELECT id, processor_id, occurred_date, net_minor, currency
             FROM processor_balance_entries
             WHERE business_id = ?1 AND payout_id IS NULL AND payout_external_id IS NULL
               AND entry_type NOT IN ('payout','transfer') ORDER BY occurred_date, id",
            business_id,
            |r| {
                Ok(BatchEntry {
                    id: r.get(0)?,
                    processor_id: r.get(1)?,
                    date: date_at(r, 2)?,
                    net: r.get(3)?,
                    currency: r.get(4)?,
                })
            },
        )?;
        m.rules = all(
            conn,
            "SELECT id, kind, criteria_json FROM match_rules
             WHERE business_id = ?1 AND enabled = 1 ORDER BY id",
            business_id,
            |r| {
                let criteria: String = r.get(2)?;
                Ok(Rule {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    criteria: serde_json::from_str(&criteria).unwrap_or(Value::Null),
                })
            },
        )?;
        Ok(m)
    }

    fn load_owner_state(&mut self, conn: &Connection, business_id: i64) -> ApiResult<()> {
        let rows = all(
            conn,
            "SELECT g.id, g.status, g.proposal_key, g.anchor_kind, g.anchor_id,
                    m.record_kind, m.record_id, m.role
             FROM match_groups g JOIN match_members m ON m.match_group_id = g.id
             WHERE g.business_id = ?1 AND g.status IN ('approved','rejected')
             ORDER BY g.id, m.id",
            business_id,
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                ))
            },
        )?;
        let mut rejected: BTreeMap<i64, Rejected> = BTreeMap::new();
        for (group, status, key, kind, id, role) in rows {
            self.owner_keys.insert(key);
            if status == "approved" {
                // Invoices and bills can be part paid again; their remainder guards them.
                if let Some(kind) =
                    ["bank_transaction", "payout", "balance_entry"].into_iter().find(|k| *k == kind)
                {
                    self.taken.insert((kind, id));
                }
            } else {
                let entry = rejected.entry(group).or_default();
                if kind == "bank_transaction" && role == "target" {
                    entry.0.push(id);
                } else {
                    entry.1.push((kind, id));
                }
            }
        }
        for (targets, sources) in rejected.into_values() {
            for &txn in &targets {
                self.no_auto.insert(txn);
                if let [(kind, id)] = sources.as_slice() {
                    self.rejected_pairs.insert((txn, kind.clone(), *id));
                }
            }
        }
        Ok(())
    }
}

fn item(r: &Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        party_id: r.get(1)?,
        number: r.get(2)?,
        issued: date_at(r, 3)?,
        due: opt_date(r, 4)?,
        currency: r.get(6)?,
        remaining: r.get(7)?,
    })
}
