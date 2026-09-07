//! The owner's decision about a row an import rejected or held: fix it, take it as it is, or
//! leave it out. The row's own text is never changed, the result goes through the same write
//! path as an import, and every decision can be undone.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::csv::{self, RawRow};
use super::normalize::{Evidence, Normalizer};
use super::profiles::kind_from_name;
use super::write::{self, Dedupe, Target};
use super::{Balances, Session, Stored, apply, batch, owner_blockers, remove_records};
use crate::api::types::{
    BatchStatus, ColumnAssignment, FieldValue, ImportCounts, ParseOptions, RowAction,
    RowCorrection, RowOutcome, RowReason, RowResolution, RowResolveReq, RowResolveResult,
    RowUndoReq, RowUndoResult,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::{now_utc, time_zone};
use crate::error::{ApiError, ApiResult};

const ONE_ROW: &str = "(SELECT id FROM source_rows WHERE id = ?1)";
const MOST_ROWS: usize = 5_000;

struct Held {
    batch: i64,
    row_number: i64,
    raw: String,
    outcome: String,
    code: Option<String>,
    reason: Option<String>,
    hash: String,
}

fn held(conn: &Connection, business: i64, id: i64) -> ApiResult<Held> {
    conn.query_row(
        "SELECT import_batch_id, row_number, raw_json, outcome, reason_code, reason, row_hash
         FROM source_rows WHERE id = ?1 AND business_id = ?2",
        [id, business],
        |r| {
            Ok(Held {
                batch: r.get(0)?,
                row_number: r.get(1)?,
                raw: r.get(2)?,
                outcome: r.get(3)?,
                code: r.get(4)?,
                reason: r.get(5)?,
                hash: r.get(6)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("that row"))
}

fn cells_of(raw: &Value) -> Vec<String> {
    raw["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| c.as_str().unwrap_or_default().to_string())
        .collect()
}

/// The session the batch was imported with, ready to write one more row into it.
fn session(conn: &Connection, business: i64, batch_id: i64) -> ApiResult<(Session, Vec<String>)> {
    let info = batch(conn, business, batch_id)?;
    if info.status != BatchStatus::Committed {
        return Err(ApiError::Conflict("That import is not in place any more.".into()));
    }
    let (kind, file, mapping, options, account_id, processor_id): (
        String,
        i64,
        Option<String>,
        Option<String>,
        Option<i64>,
        Option<i64>,
    ) = conn.query_row(
        "SELECT source_kind, source_file_id, mapping_json, options_json, account_id, processor_id
         FROM import_batches WHERE id = ?1",
        [batch_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    if kind.starts_with("pdf_") {
        return Err(ApiError::invalid(
            "Values read from a document are confirmed or corrected on the document itself.",
        ));
    }
    let mapping: Value = serde_json::from_str(mapping.as_deref().unwrap_or("{}"))?;
    let columns: Vec<String> = serde_json::from_value(mapping["columns"].clone())?;
    let assignments: Vec<ColumnAssignment> = serde_json::from_value(mapping["mapping"].clone())?;
    let options: ParseOptions = serde_json::from_str(options.as_deref().unwrap_or("{}"))?;
    let business_row = crate::business::get(conn, business)?;
    let zone = options.timezone.clone().unwrap_or(business_row.timezone);
    let mut normalizer = Normalizer::new(
        kind_from_name(&kind),
        &columns,
        &assignments,
        &options,
        &business_row.currency,
        time_zone(&zone)?,
    )?;
    // Dates and numbers are read the way the rest of the file was.
    let mut evidence = Evidence::default();
    let mut rows = conn.prepare("SELECT raw_json FROM source_rows WHERE import_batch_id = ?1")?;
    let mut rows = rows.query([batch_id])?;
    while let Some(r) = rows.next()? {
        let raw: Value = serde_json::from_str(&r.get::<_, String>(0)?)?;
        normalizer.observe(&RawRow { row_number: 0, cells: cells_of(&raw) }, &mut evidence);
    }
    normalizer.settle(&evidence);
    let session = Session {
        business,
        batch: batch_id,
        file,
        target: Target { account_id, processor_id },
        negate: options.negate_amounts.unwrap_or(false),
        dedupe: Dedupe::default(),
        normalizer,
        counts: ImportCounts::zero(),
        balances: Balances::default(),
        warnings: Vec::new(),
    };
    Ok((session, columns))
}

fn reason(code: &str, message: impl Into<String>) -> Vec<RowReason> {
    vec![RowReason { code: code.into(), message: message.into(), field: None }]
}

fn recount(conn: &Connection, batch_id: i64) -> ApiResult<()> {
    conn.execute(
        "UPDATE import_batches SET
             accepted = (SELECT count(*) FROM source_rows WHERE import_batch_id = ?1 AND outcome = 'accepted'),
             rejected = (SELECT count(*) FROM source_rows WHERE import_batch_id = ?1 AND outcome = 'rejected'),
             needs_review = (SELECT count(*) FROM source_rows WHERE import_batch_id = ?1 AND outcome = 'needs_review'),
             duplicate = (SELECT count(*) FROM source_rows WHERE import_batch_id = ?1 AND outcome = 'duplicate')
         WHERE id = ?1",
        [batch_id],
    )?;
    Ok(())
}

/// The corrected cells: the file's own, with the owner's values put in their columns.
fn corrected(
    columns: &[String],
    original: &[String],
    values: &[FieldValue],
) -> ApiResult<Vec<String>> {
    let mut cells = original.to_vec();
    cells.resize(columns.len(), String::new());
    for value in values {
        let at = columns
            .iter()
            .position(|c| *c == value.field)
            .ok_or_else(|| ApiError::invalid(format!("There is no column {}.", value.field)))?;
        cells[at] = csv::redact_text(value.value.trim());
    }
    Ok(cells)
}

fn resolve_one(
    conn: &Connection,
    business: i64,
    id: i64,
    action: RowAction,
    values: &[FieldValue],
) -> ApiResult<RowResolution> {
    let row = held(conn, business, id)?;
    let refused = |reasons| {
        Ok(RowResolution {
            source_row_id: id,
            applied: false,
            outcome: super::outcome_from(&row.outcome),
            reasons,
            record: None,
            correction_id: None,
        })
    };
    if row.outcome == "accepted" {
        return refused(reason("already_accepted", "This row is already in your records."));
    }
    let active: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM row_corrections WHERE source_row_id = ?1 AND undone_at IS NULL)",
        [id],
        |r| r.get(0),
    )?;
    if active {
        return refused(reason("decided", "You already decided on this row. Undo that first."));
    }
    let (mut session, columns) = session(conn, business, row.batch)?;
    let raw: Value = serde_json::from_str(&row.raw)?;
    let original = cells_of(&raw);
    let cells = match action {
        RowAction::Fix => Some(corrected(&columns, &original, values)?),
        _ => None,
    };

    conn.execute_batch("SAVEPOINT decide_row")?;
    let (outcome, record) = if action == RowAction::Skip {
        conn.execute(
            "UPDATE source_rows SET outcome = 'skipped', reason_code = 'skipped_by_you',
                 reason = 'You chose to leave this row out.' WHERE id = ?1",
            [id],
        )?;
        (RowOutcome::Skipped, None)
    } else {
        let input = RawRow {
            row_number: row.row_number,
            cells: cells.clone().unwrap_or_else(|| original.clone()),
        };
        let stored = Stored { id, force: action == RowAction::Accept };
        let written = apply(conn, &mut session, &input, Some(&stored))?;
        if written.outcome != RowOutcome::Accepted {
            conn.execute_batch("ROLLBACK TO decide_row; RELEASE decide_row")?;
            return refused(written.reasons);
        }
        // The stored text stays the file's own.
        conn.execute(
            "UPDATE source_rows SET raw_json = json_set(raw_json, '$.cells', json(?2)) WHERE id = ?1",
            params![id, serde_json::to_string(&original)?],
        )?;
        let record: Option<String> = conn.query_row(
            "SELECT json_extract(raw_json, '$.rec') FROM source_rows WHERE id = ?1",
            [id],
            |r| r.get(0),
        )?;
        (written.outcome, record.and_then(|r| serde_json::from_str(&r).ok()))
    };
    conn.execute(
        "INSERT INTO row_corrections (business_id, source_row_id, action, cells_json,
             previous_outcome, previous_reason_code, previous_reason, previous_hash,
             previous_raw_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            business,
            id,
            action_name(action),
            cells.as_ref().map(serde_json::to_string).transpose()?,
            row.outcome,
            row.code,
            row.reason,
            row.hash,
            row.raw,
            now_utc()
        ],
    )?;
    let correction_id = conn.last_insert_rowid();
    write::link(conn, business)?;
    recount(conn, row.batch)?;
    audit::append(
        conn,
        NewAudit {
            business_id: Some(business),
            actor: "owner",
            action: "import.row_decide",
            entity: Some(("source_row", id)),
            detail: json!({ "decision": action_name(action), "correction": correction_id }),
        },
    )?;
    conn.execute_batch("RELEASE decide_row")?;
    Ok(RowResolution {
        source_row_id: id,
        applied: true,
        outcome,
        reasons: Vec::new(),
        record,
        correction_id: Some(correction_id),
    })
}

fn action_name(action: RowAction) -> &'static str {
    match action {
        RowAction::Accept => "accept",
        RowAction::Skip => "skip",
        RowAction::Fix => "fix",
    }
}

/// Op `import_rows_resolve`.
pub fn resolve(ctx: &Ctx, req: RowResolveReq) -> ApiResult<RowResolveResult> {
    let values = req.values.unwrap_or_default();
    match (req.action, req.source_row_ids.len()) {
        (_, 0) => return Err(ApiError::invalid("choose at least one row")),
        (_, n) if n > MOST_ROWS => {
            return Err(ApiError::invalid("choose no more than 5,000 rows at a time"));
        }
        (RowAction::Fix, n) if n != 1 || values.is_empty() => {
            return Err(ApiError::invalid("fix one row at a time, giving the corrected values"));
        }
        _ => {}
    }
    let rows = ctx.db.write(|tx| {
        req.source_row_ids
            .iter()
            .map(|&id| resolve_one(tx, req.business_id, id, req.action, &values))
            .collect::<ApiResult<Vec<_>>>()
    })?;
    let applied = rows.iter().filter(|r| r.applied).count();
    if applied > 0 {
        crate::pipeline::after_import(ctx, req.business_id)?;
    }
    Ok(RowResolveResult {
        applied: i64::try_from(applied).unwrap_or(i64::MAX),
        refused: i64::try_from(rows.len() - applied).unwrap_or(i64::MAX),
        rows,
    })
}

fn undo_one(conn: &Connection, business: i64, correction: i64) -> ApiResult<i64> {
    #[allow(clippy::type_complexity)]
    let (id, outcome, code, why, hash, raw): (
        i64,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT source_row_id, previous_outcome, previous_reason_code, previous_reason,
                    previous_hash, previous_raw_json
             FROM row_corrections WHERE id = ?1 AND business_id = ?2 AND undone_at IS NULL",
            [correction, business],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that decision, or it was already undone"))?;
    if let Some(reason) = owner_blockers(conn, ONE_ROW, id)? {
        return Err(ApiError::Conflict(reason));
    }
    let removed = remove_records(conn, business, ONE_ROW, id)?;
    conn.execute(
        "UPDATE source_rows SET outcome = ?2, reason_code = ?3, reason = ?4, row_hash = ?5,
             raw_json = ?6 WHERE id = ?1",
        params![id, outcome, code, why, hash, raw],
    )?;
    conn.execute(
        "UPDATE row_corrections SET undone_at = ?2 WHERE id = ?1",
        params![correction, now_utc()],
    )?;
    let batch_id: i64 =
        conn.query_row("SELECT import_batch_id FROM source_rows WHERE id = ?1", [id], |r| {
            r.get(0)
        })?;
    recount(conn, batch_id)?;
    audit::append(
        conn,
        NewAudit {
            business_id: Some(business),
            actor: "owner",
            action: "import.row_undo",
            entity: Some(("source_row", id)),
            detail: json!({ "correction": correction, "removed": removed }),
        },
    )?;
    Ok(removed)
}

/// Op `import_rows_undo`. All of the decisions are undone, or none.
pub fn undo(ctx: &Ctx, req: RowUndoReq) -> ApiResult<RowUndoResult> {
    if req.correction_ids.is_empty() {
        return Err(ApiError::invalid("choose at least one decision to undo"));
    }
    let removed = ctx.db.write(|tx| {
        req.correction_ids.iter().try_fold(0_i64, |total, &id| {
            Ok::<_, ApiError>(total + undo_one(tx, req.business_id, id)?)
        })
    })?;
    crate::pipeline::after_import(ctx, req.business_id)?;
    Ok(RowUndoResult {
        undone: i64::try_from(req.correction_ids.len()).unwrap_or(i64::MAX),
        removed_records: removed,
    })
}

/// The decision in force on a row, for the import detail.
pub(super) fn of_row(
    conn: &Connection,
    source_row: i64,
    columns: &[String],
) -> ApiResult<Option<RowCorrection>> {
    let found: Option<(i64, String, Option<String>, String, String, String)> = conn
        .query_row(
            "SELECT id, action, cells_json, previous_raw_json, actor, created_at
             FROM row_corrections WHERE source_row_id = ?1 AND undone_at IS NULL",
            [source_row],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    let Some((id, action, cells, previous, actor, at)) = found else { return Ok(None) };
    let original = cells_of(&serde_json::from_str(&previous)?);
    let cells: Vec<String> =
        cells.map(|c| serde_json::from_str(&c)).transpose()?.unwrap_or_default();
    let values = cells
        .into_iter()
        .enumerate()
        .filter(|(i, v)| original.get(*i).map_or(!v.is_empty(), |o| o != v))
        .map(|(i, value)| FieldValue {
            field: columns.get(i).cloned().unwrap_or_else(|| format!("Column {}", i + 1)),
            value,
        })
        .collect();
    Ok(Some(RowCorrection {
        id,
        action: serde_json::from_value(Value::String(action))?,
        values,
        actor,
        at,
    }))
}
