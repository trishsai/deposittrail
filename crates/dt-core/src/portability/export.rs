//! Exporting a business's data.
//!
//! Owner: package F.

use std::fs::File;
use std::io::{BufWriter, Write};

use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Map, Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::{output_path, stored_file};
use crate::api::types::{ExportBusinessReq, ExportResult};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::db::restrict_permissions;
use crate::error::{ApiError, ApiResult};

const README: &str = "DepositTrail export of one business.\n\n\
json/  every table, exactly as stored.\n\
csv/   the same tables for spreadsheets. Text that a spreadsheet could run as a formula\n\
       starts with an apostrophe here; json/ has it unchanged.\n\
files/ the original files that were imported.\n\n\
Amounts ending _minor are in the currency's smallest unit (cents for USD). Columns ending\n\
_ppm are parts per million, and _micro are millionths.\n\
This export is not encrypted. Keep it somewhere safe.\n";

fn zip_error(e: zip::result::ZipError) -> ApiError {
    ApiError::internal(format!("could not write the export: {e}"))
}

/// Tables that hold business data, found from the schema so new ones are never forgotten.
pub(crate) fn business_tables(conn: &Connection) -> ApiResult<Vec<String>> {
    let tables = conn
        .prepare(
            "SELECT m.name FROM sqlite_master m WHERE m.type = 'table'
               AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) p WHERE p.name = 'business_id')
             ORDER BY m.name",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(tables)
}

fn json_value(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) | ValueRef::Blob(t) => json!(String::from_utf8_lossy(t)),
    }
}

fn csv_cell(v: ValueRef<'_>) -> String {
    match v {
        ValueRef::Null => String::new(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Text(t) | ValueRef::Blob(t) => {
            let s = String::from_utf8_lossy(t);
            if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                format!("'{s}")
            } else {
                s.into_owned()
            }
        }
    }
}

/// Write one table as JSON and CSV. `table` comes from the schema.
fn write_table<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    conn: &Connection,
    table: &str,
    key: &str,
    business_id: i64,
) -> ApiResult<i64> {
    let options = SimpleFileOptions::default();
    let sql = format!("SELECT * FROM {table} WHERE {key} = ?1 ORDER BY id");
    let mut stmt = conn.prepare(&sql)?;
    let names: Vec<String> = stmt.column_names().map(str::to_string).collect();

    zip.start_file(format!("json/{table}.json"), options).map_err(zip_error)?;
    zip.write_all(b"[")?;
    let mut count = 0_i64;
    let mut rows = stmt.query([business_id])?;
    while let Some(row) = rows.next()? {
        let mut object = Map::new();
        for (i, name) in names.iter().enumerate() {
            object.insert(name.clone(), json_value(row.get_ref(i)?));
        }
        if count > 0 {
            zip.write_all(b",\n")?;
        }
        serde_json::to_writer(&mut *zip, &object)?;
        count += 1;
    }
    drop(rows);
    zip.write_all(b"]\n")?;

    zip.start_file(format!("csv/{table}.csv"), options).map_err(zip_error)?;
    let mut csv = csv::Writer::from_writer(Vec::new());
    let bad = |e: csv::Error| ApiError::internal(format!("could not write the export: {e}"));
    csv.write_record(&names).map_err(bad)?;
    let mut rows = stmt.query([business_id])?;
    while let Some(row) = rows.next()? {
        let mut record = Vec::with_capacity(names.len());
        for i in 0..names.len() {
            record.push(csv_cell(row.get_ref(i)?));
        }
        csv.write_record(&record).map_err(bad)?;
        // Hand finished rows to the zip so memory stays flat.
        if csv.get_ref().len() > 256 * 1024 {
            csv.flush()?;
            zip.write_all(csv.get_ref())?;
            csv = csv::Writer::from_writer(Vec::new());
        }
    }
    let rest = csv.into_inner().map_err(|_| ApiError::internal("could not write the export"))?;
    zip.write_all(&rest)?;
    Ok(count)
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') { c } else { '_' })
        .take(100)
        .collect();
    let cleaned = cleaned.trim_matches(['.', ' ']);
    if cleaned.is_empty() { "file".into() } else { cleaned.into() }
}

/// Op `export_business`. Zip of every table for one business plus original files.
pub fn export_business(ctx: &Ctx, req: ExportBusinessReq) -> ApiResult<ExportResult> {
    let id = req.business_id;
    let business = ctx.db.read(|c| crate::business::get(c, id))?;
    let date: String = crate::dates::now_utc().chars().take(10).collect();
    let default =
        format!("{}-export-{date}.zip", safe_name(&business.name).replace(' ', "-").to_lowercase());
    let path = output_path(ctx, req.dest_path.as_deref(), &default)?;
    let partial = path.with_extension("zip.partial");

    let result = ctx.db.read(|conn| {
        let file = File::create(&partial)?;
        restrict_permissions(&partial)?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        zip.start_file("README.txt", SimpleFileOptions::default()).map_err(zip_error)?;
        zip.write_all(README.as_bytes())?;
        let mut rows = write_table(&mut zip, conn, "businesses", "id", id)?;
        for table in business_tables(conn)? {
            rows += write_table(&mut zip, conn, &table, "business_id", id)?;
        }
        let files = conn
            .prepare(
                "SELECT id, name, stored_path FROM source_files WHERE business_id = ?1 ORDER BY id",
            )?
            .query_map([id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (file_id, name, stored) in files {
            let Some(source) = stored.and_then(|s| stored_file(&ctx.data_dir, &s)) else {
                continue;
            };
            let Ok(mut source) = File::open(source) else { continue };
            zip.start_file(
                format!("files/{file_id}-{}", safe_name(&name)),
                SimpleFileOptions::default(),
            )
            .map_err(zip_error)?;
            std::io::copy(&mut source, &mut zip)?;
        }
        zip.finish().map_err(zip_error)?.flush()?;
        Ok(rows)
    });
    let rows = match result {
        Ok(rows) => rows,
        Err(e) => {
            let _ = std::fs::remove_file(&partial);
            return Err(e);
        }
    };
    std::fs::rename(&partial, &path)?;
    ctx.db.write(|tx| {
        audit::append(
            tx,
            NewAudit {
                business_id: Some(id),
                actor: "owner",
                action: "business.export",
                entity: Some(("business", id)),
                detail: json!({ "rows": rows }),
            },
        )
    })?;
    Ok(ExportResult {
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        bytes: i64::try_from(std::fs::metadata(&path)?.len()).unwrap_or(i64::MAX),
        path: path.display().to_string(),
        rows: Some(rows),
    })
}
