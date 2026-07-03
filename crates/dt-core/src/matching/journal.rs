//! Exact undo. While a decision runs, temporary triggers keep the first version of every row it
//! changes; the before and after images are stored with the decision, and undo writes the
//! before images back column by column.
//!
//! Undo refuses when a later change touched the same columns, so it never silently discards
//! newer work. Exception cases are derived, so for them undo restores what is still unchanged
//! and leaves the rest.

use std::collections::HashSet;

use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{ApiError, ApiResult};

/// Parents before children.
const TABLES: &[&str] = &[
    "match_rules",
    "customer_aliases",
    "vendor_aliases",
    "match_groups",
    "match_members",
    "invoice_allocations",
    "vendor_bill_payments",
    "match_status_marks",
    "customer_invoices",
    "vendor_bills",
    "exception_cases",
];

/// Counters and timestamps that later activity may legitimately move.
const VOLATILE: &[&str] = &["times_applied", "updated_at", "learned_from_decision_id"];

type Row = Map<String, Value>;

#[derive(Serialize, Deserialize)]
struct Image {
    t: String,
    id: i64,
    row: Option<Row>,
}

pub struct Journal {
    pub before: Value,
    pub after: Value,
}

fn row_json(conn: &Connection, table: &str, prefix: &str) -> ApiResult<String> {
    let columns: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info(?1)")?
        .query_map([table], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let pairs: Vec<String> = columns.iter().map(|c| format!("'{c}', {prefix}\"{c}\"")).collect();
    Ok(format!("json_object({})", pairs.join(", ")))
}

fn current(conn: &Connection, table: &str, id: i64) -> ApiResult<Option<Row>> {
    let json = row_json(conn, table, "")?;
    let text: Option<String> = conn
        .query_row(&format!("SELECT {json} FROM {table} WHERE id = ?1"), [id], |r| r.get(0))
        .optional()?;
    Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
}

/// Run `f` and return what it changed. Must be called inside a transaction.
pub fn record<T>(conn: &Connection, f: impl FnOnce() -> ApiResult<T>) -> ApiResult<(T, Journal)> {
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS dt_journal (
             seq INTEGER PRIMARY KEY, tbl TEXT, row_id INTEGER, image TEXT);
         DELETE FROM temp.dt_journal;",
    )?;
    for t in TABLES {
        let old = row_json(conn, t, "OLD.")?;
        conn.execute_batch(&format!(
            "CREATE TEMP TRIGGER dt_j_{t}_i AFTER INSERT ON main.{t} BEGIN
                 INSERT INTO dt_journal (tbl, row_id, image) VALUES ('{t}', NEW.id, NULL); END;
             CREATE TEMP TRIGGER dt_j_{t}_u BEFORE UPDATE ON main.{t} BEGIN
                 INSERT INTO dt_journal (tbl, row_id, image) VALUES ('{t}', OLD.id, {old}); END;
             CREATE TEMP TRIGGER dt_j_{t}_d BEFORE DELETE ON main.{t} BEGIN
                 INSERT INTO dt_journal (tbl, row_id, image) VALUES ('{t}', OLD.id, {old}); END;"
        ))?;
    }
    let out = f()?;
    for t in TABLES {
        conn.execute_batch(&format!(
            "DROP TRIGGER dt_j_{t}_i; DROP TRIGGER dt_j_{t}_u; DROP TRIGGER dt_j_{t}_d;"
        ))?;
    }
    let entries: Vec<(String, i64, Option<String>)> = conn
        .prepare("SELECT tbl, row_id, image FROM temp.dt_journal ORDER BY seq")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut seen = HashSet::new();
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for (t, id, image) in entries {
        if !seen.insert((t.clone(), id)) {
            continue;
        }
        let was: Option<Row> = image.map(|i| serde_json::from_str(&i)).transpose()?;
        let now = current(conn, &t, id)?;
        if was != now {
            before.push(Image { t: t.clone(), id, row: was });
            after.push(Image { t, id, row: now });
        }
    }
    Ok((
        out,
        Journal { before: serde_json::to_value(before)?, after: serde_json::to_value(after)? },
    ))
}

fn sql_value(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Number(n) => Sql::Integer(n.as_i64().unwrap_or_default()),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

fn order(table: &str) -> usize {
    TABLES.iter().position(|t| *t == table).unwrap_or(TABLES.len())
}

/// Put back the `before` images of a recorded decision.
pub fn revert(conn: &Connection, before: &Value, after: &Value) -> ApiResult<()> {
    let before: Vec<Image> = serde_json::from_value(before.clone())?;
    let after: Vec<Image> = serde_json::from_value(after.clone())?;
    let changes: Vec<(Image, Option<Row>)> =
        before.into_iter().zip(after.into_iter().map(|a| a.row)).collect();
    if changes.iter().any(|(b, _)| !TABLES.contains(&b.t.as_str())) {
        return Err(ApiError::internal("that decision refers to an unknown table"));
    }
    let conflict = || {
        ApiError::Conflict(
            "something changed these records after that decision; undo the later change first"
                .into(),
        )
    };
    for (was, then) in &changes {
        if was.t == "exception_cases" {
            continue;
        }
        let now = current(conn, &was.t, was.id)?;
        let untouched = match (&was.row, then, &now) {
            (_, None, now) => now.is_none(),
            (None, Some(then), Some(now)) => {
                then.iter().all(|(k, v)| VOLATILE.contains(&k.as_str()) || now.get(k) == Some(v))
            }
            (Some(was), Some(then), Some(now)) => then.iter().all(|(k, v)| {
                VOLATILE.contains(&k.as_str()) || was.get(k) == Some(v) || now.get(k) == Some(v)
            }),
            (_, Some(_), None) => false,
        };
        if !untouched {
            return Err(conflict());
        }
    }
    conn.execute_batch("PRAGMA defer_foreign_keys = ON")?;

    // Added rows, children first.
    let mut added: Vec<&(Image, Option<Row>)> =
        changes.iter().filter(|(was, _)| was.row.is_none()).collect();
    added.sort_by_key(|(was, _)| std::cmp::Reverse(order(&was.t)));
    for (was, _) in added {
        let keep_if = if was.t == "exception_cases" {
            " AND note IS NULL AND NOT EXISTS
                 (SELECT 1 FROM exception_events e WHERE e.exception_id = exception_cases.id)"
        } else {
            ""
        };
        conn.execute(&format!("DELETE FROM {} WHERE id = ?1{keep_if}", was.t), [was.id])?;
    }
    // Removed and changed rows, parents first.
    let mut rest: Vec<&(Image, Option<Row>)> =
        changes.iter().filter(|(was, _)| was.row.is_some()).collect();
    rest.sort_by_key(|(was, _)| order(&was.t));
    for (was, then) in rest {
        let Some(row) = &was.row else { continue };
        // Column names come from `pragma_table_info`; anything else is refused by SQLite.
        match then {
            None => {
                let columns: Vec<String> = row.keys().map(|k| format!("\"{k}\"")).collect();
                let marks = vec!["?"; row.len()].join(", ");
                conn.execute(
                    &format!("INSERT INTO {} ({}) VALUES ({marks})", was.t, columns.join(", ")),
                    params_from_iter(row.values().map(sql_value)),
                )?;
            }
            Some(then) => {
                let now = current(conn, &was.t, was.id)?;
                let Some(now) = now else { continue };
                let changed: Vec<(&String, &Value)> = row
                    .iter()
                    .filter(|(k, v)| then.get(*k) != Some(v) && now.get(*k) == then.get(*k))
                    .collect();
                if changed.is_empty() {
                    continue;
                }
                let sets: Vec<String> =
                    changed.iter().map(|(k, _)| format!("\"{k}\" = ?")).collect();
                let mut values: Vec<Sql> = changed.iter().map(|(_, v)| sql_value(v)).collect();
                values.push(Sql::Integer(was.id));
                conn.execute(
                    &format!("UPDATE {} SET {} WHERE id = ?", was.t, sets.join(", ")),
                    params_from_iter(values),
                )?;
            }
        }
    }
    Ok(())
}
