//! Import pipeline: stage, detect, map, preview, save with full source traceability, undo.
//! Preview runs the same code as commit inside a transaction that is rolled back, so what the
//! owner sees is what will happen.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::types::{
    BatchStatus, BusinessIdReq, ColumnAssignment, DuplicateFile, FieldValue, IdReq, ImportBatch,
    ImportCounts, ImportDetail, ImportGetReq, ImportInspectReq, ImportPlanReq, ImportPreview,
    ImportRow, ImportRowDetail, ImportRowReq, ImportSource, ImportSummary, ImportTemplate,
    ImportUndoReq, ImportUndoResult, ImportWarning, Inspection, JobRef, Ok, ParseOptions,
    PreviewRow, RecordRef, RefKind, RowOutcome, RowReason, SourceKind, SourceRef, TemplateSaveReq,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::{DateOrder, now_utc, time_zone};
use crate::error::{ApiError, ApiResult};

pub mod correct;
pub mod csv;
pub mod detect;
pub mod mapping;
pub mod normalize;
pub mod ocr;
pub mod pdf;
pub mod profiles;
pub mod raster;
pub mod write;

use self::csv::{Dialect, Input, RawRow};
use self::normalize::{Evidence, Normalizer, Parsed};
use self::profiles::{kind_from_name, kind_name};
use self::write::{Dedupe, Seen, Target, Writer};

/// Rows saved in one transaction: the fewest and the most. See `commit_csv`.
const BLOCK_ROWS: (usize, usize) = (1000, 10_000);
/// How often a stop is looked for inside a transaction.
const STOP_EVERY: usize = 200;
const MAX_PDF_BYTES: u64 = 40 * 1024 * 1024;
const MAX_BYTES_UPLOAD: usize = 64 * 1024 * 1024;

// ---- staging ----

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Staged {
    pub sha256: String,
    pub name: String,
    pub size_bytes: i64,
    pub encoding: Option<String>,
    pub is_pdf: bool,
    #[serde(skip)]
    pub path: PathBuf,
}

fn staging_dir(ctx: &Ctx) -> ApiResult<PathBuf> {
    let dir = ctx.data_dir.join("files").join("staging");
    std::fs::create_dir_all(&dir)?;
    crate::db::restrict_permissions(&dir)?;
    Result::Ok(dir)
}

fn staged_paths(ctx: &Ctx, business: i64, sha: &str) -> ApiResult<(PathBuf, PathBuf)> {
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError::invalid("that file preview is not valid; choose the file again"));
    }
    let dir = staging_dir(ctx)?;
    Result::Ok((
        dir.join(format!("{business}-{sha}.dat")),
        dir.join(format!("{business}-{sha}.json")),
    ))
}

fn stage(ctx: &Ctx, business: i64, source: &ImportSource) -> ApiResult<Staged> {
    let bytes;
    let (input, name, size) = match source {
        ImportSource::Path { path } => {
            let p = Path::new(path);
            let meta = std::fs::metadata(p).map_err(|_| {
                ApiError::invalid("That file could not be opened. Check it still exists.")
            })?;
            if !meta.is_file() {
                return Err(ApiError::invalid("Choose a file, not a folder."));
            }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            (Input::Path(p), name, meta.len())
        }
        ImportSource::Bytes { name, data_base64 } => {
            if data_base64.len() > MAX_BYTES_UPLOAD / 3 * 4 {
                return Err(ApiError::invalid(
                    "That file is too large to send this way. Choose it from disk.",
                ));
            }
            bytes = base64::engine::general_purpose::STANDARD
                .decode(data_base64)
                .map_err(|_| ApiError::invalid("the file data is damaged"))?;
            let name = name.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
            (Input::Bytes(&bytes), name, bytes.len() as u64)
        }
    };
    let name = csv::redact_text(if name.trim().is_empty() { "file" } else { name.trim() });
    let head = input.head()?;
    if head.starts_with(b"PK\x03\x04") {
        return Err(ApiError::invalid(
            "Excel and zip files are not read directly. In Excel choose Save As, CSV UTF-8.",
        ));
    }
    let is_pdf = head.starts_with(b"%PDF");
    if !is_pdf && name.to_ascii_lowercase().ends_with(".pdf") {
        let inside = if std::str::from_utf8(&head).is_ok_and(|t| !t.contains('\0')) {
            "is a plain text file. If it is a spreadsheet export, rename it to end in .csv"
        } else {
            "does not start the way a PDF does, so it may be damaged or another kind of file. \
             Download it again"
        };
        return Err(ApiError::invalid(format!("{name} is named like a PDF but {inside}.")));
    }
    let (sha256, _) = csv::hash_input(input)?;
    let (data, meta) = staged_paths(ctx, business, &sha256)?;
    let encoding = if is_pdf {
        if size > MAX_PDF_BYTES {
            return Err(ApiError::invalid("That PDF is over 40 MB."));
        }
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut input.open()?, &mut content)?;
        pdf::check_storable(&content)?;
        std::fs::write(&data, &content)?;
        crate::db::restrict_permissions(&data)?;
        None
    } else {
        Some(csv::stage_text(input, &data)?.encoding)
    };
    let staged = Staged {
        sha256,
        name,
        size_bytes: i64::try_from(size).unwrap_or(i64::MAX),
        encoding,
        is_pdf,
        path: data,
    };
    std::fs::write(&meta, serde_json::to_vec(&staged)?)?;
    crate::db::restrict_permissions(&meta)?;
    Result::Ok(staged)
}

fn load_staged(ctx: &Ctx, business: i64, id: &str) -> ApiResult<Staged> {
    let (data, meta) = staged_paths(ctx, business, id)?;
    let text = std::fs::read(meta)
        .map_err(|_| ApiError::not_found("that file preview; choose the file again"))?;
    let mut staged: Staged = serde_json::from_slice(&text)?;
    staged.path = data;
    if !staged.path.is_file() {
        return Err(ApiError::not_found("that file preview; choose the file again"));
    }
    Result::Ok(staged)
}

fn committed_copy(conn: &Connection, business: i64, sha: &str) -> ApiResult<Option<DuplicateFile>> {
    Result::Ok(conn
        .query_row(
            "SELECT f.id, f.name, f.imported_at, b.id FROM source_files f JOIN import_batches b ON b.source_file_id = f.id
             WHERE f.business_id = ?1 AND f.sha256 = ?2 AND b.status = 'committed' ORDER BY b.id DESC LIMIT 1",
            params![business, sha],
            |r| Result::Ok(DuplicateFile { file_id: r.get(0)?, file_name: r.get(1)?, imported_at: r.get(2)?, batch_id: r.get(3)? }),
        )
        .optional()?)
}

// ---- plan ----

/// A CSV file with its dialect and settled formats.
struct Plan {
    staged: Staged,
    kind: SourceKind,
    dialect: Dialect,
    header: Vec<String>,
    mapping: Vec<ColumnAssignment>,
    options: ParseOptions,
    total_rows: i64,
    evidence: Evidence,
    currency: String,
    zone: String,
    /// The first account-column value, already masked.
    account_hint: Option<String>,
}

impl Plan {
    fn normalizer(&self) -> ApiResult<Normalizer> {
        let mut n = Normalizer::new(
            self.kind,
            &self.header,
            &self.mapping,
            &self.options,
            &self.currency,
            time_zone(&self.zone)?,
        )?;
        n.settle(&self.evidence);
        Result::Ok(n)
    }
}

fn dialect_for(staged: &Staged, options: &ParseOptions) -> ApiResult<Dialect> {
    let mut options = options.clone();
    // The stored copy of a UTF-16 file is already UTF-8.
    if options.encoding.is_none()
        || staged.encoding.as_deref().is_some_and(|e| e.starts_with("utf-16"))
    {
        options.encoding = staged
            .encoding
            .clone()
            .map(|e| if e.starts_with("utf-16") { "utf-8".into() } else { e });
    }
    csv::sniff_file(&staged.path, &options)
}

#[allow(clippy::too_many_arguments)]
fn plan(
    ctx: &Ctx,
    business: i64,
    staged: Staged,
    kind: SourceKind,
    dialect: Dialect,
    mapping: Vec<ColumnAssignment>,
    mut options: ParseOptions,
) -> ApiResult<Plan> {
    let (currency, zone) = ctx.db.read(|c| {
        let b = crate::business::get(c, business)?;
        Result::Ok((b.currency, b.timezone))
    })?;
    let zone = options.timezone.clone().unwrap_or(zone);
    let header = csv::columns(&staged.path, &dialect)?;
    let mut observer =
        Normalizer::new(kind, &header, &mapping, &options, &currency, time_zone(&zone)?)?;
    let missing = observer.missing();
    if !missing.is_empty() {
        return Err(ApiError::invalid(format!("Choose a column for: {}.", missing.join(", "))));
    }
    observer.settle(&Evidence::default());
    let account_column = mapping
        .iter()
        .find(|m| m.field == "account_number")
        .and_then(|m| m.column.as_ref())
        .and_then(|c| header.iter().position(|h| h == c));
    let mut evidence = Evidence::default();
    let mut total_rows = 0;
    let mut account_hint = None;
    csv::for_each_row(&staged.path, &dialect, &mut |row| {
        total_rows += 1;
        observer.observe(&row, &mut evidence);
        if account_hint.is_none() {
            account_hint =
                account_column.and_then(|i| row.cells.get(i)).filter(|c| !c.is_empty()).cloned();
        }
        Result::Ok(())
    })?;
    if options.date_order.is_none() {
        options.date_order = evidence.date_order();
    }
    Result::Ok(Plan {
        staged,
        kind,
        dialect,
        header,
        mapping,
        options,
        total_rows,
        evidence,
        currency,
        zone,
        account_hint,
    })
}

// ---- session ----

fn needs_processor(kind: SourceKind) -> bool {
    use SourceKind as K;
    matches!(
        kind,
        K::SquareTransactions
            | K::SquareTransfers
            | K::SquareItems
            | K::StripeBalance
            | K::StripePayouts
            | K::StripePayments
            | K::StripeRefunds
            | K::StripeDisputes
            | K::Generic
    )
}

fn slug(name: &str) -> String {
    write::norm_name(name).replace(' ', "_")
}

pub(crate) fn resolve_processor(
    conn: &Connection,
    business: i64,
    kind: SourceKind,
    options: &ParseOptions,
    fallback: &str,
) -> ApiResult<i64> {
    use SourceKind as K;
    if let Some(id) = options.processor_id {
        let found: Option<i64> = conn
            .query_row(
                "SELECT id FROM processors WHERE business_id = ?1 AND id = ?2",
                params![business, id],
                |r| r.get(0),
            )
            .optional()?;
        return found.ok_or_else(|| ApiError::not_found("that processor"));
    }
    match kind {
        K::SquareTransactions | K::SquareTransfers | K::SquareItems => {
            write::processor_id(conn, business, "square", "Square")
        }
        K::StripeBalance
        | K::StripePayouts
        | K::StripePayments
        | K::StripeRefunds
        | K::StripeDisputes => write::processor_id(conn, business, "stripe", "Stripe"),
        _ => {
            let name = options
                .account_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(fallback);
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM processors WHERE business_id = ?1 AND (lower(name) = lower(?2) OR key = ?3)",
                    params![business, name, slug(name)],
                    |r| r.get(0),
                )
                .optional()?;
            match existing {
                Some(id) => Result::Ok(id),
                None => write::processor_id(conn, business, &slug(name), name),
            }
        }
    }
}

fn resolve_account(conn: &Connection, plan: &Plan, business: i64) -> ApiResult<i64> {
    let options = &plan.options;
    if let Some(id) = options.account_id {
        let found: Option<i64> = conn
            .query_row(
                "SELECT id FROM accounts WHERE business_id = ?1 AND id = ?2",
                params![business, id],
                |r| r.get(0),
            )
            .optional()?;
        return found.ok_or_else(|| ApiError::not_found("that account"));
    }
    let last4 = plan.account_hint.as_deref().map(|h| {
        let digits: String = h.chars().filter(char::is_ascii_digit).collect();
        digits[digits.len().saturating_sub(4)..].to_string()
    });
    let last4 = last4.filter(|l| !l.is_empty());
    let file = plan.staged.name.to_lowercase();
    let name = match options.account_name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => csv::redact_text(n),
        None => {
            let base = if file.contains("saving") {
                "Savings"
            } else if plan.kind == SourceKind::CardCsv {
                "Business card"
            } else if file.contains("checking") {
                "Checking"
            } else {
                "Bank account"
            };
            last4.as_deref().map_or_else(|| base.to_string(), |l| format!("{base} ••{l}"))
        }
    };
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM accounts WHERE business_id = ?1 AND (lower(name) = lower(?2) OR (?3 IS NOT NULL AND last4 = ?3))
             ORDER BY lower(name) = lower(?2) DESC, id LIMIT 1",
            params![business, name, last4],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = found {
        return Result::Ok(id);
    }
    let lower = name.to_lowercase();
    let kind =
        if plan.kind == SourceKind::CardCsv || lower.contains("card") || lower.contains("visa") {
            "credit_card"
        } else if lower.contains("saving") {
            "savings"
        } else {
            "checking"
        };
    // A name such as "Checking 4417" or "Business Visa ••3306" carries the last four digits.
    let named: String = name.chars().filter(char::is_ascii_digit).collect();
    let last4 = last4.or_else(|| (named.len() == 4).then_some(named));
    conn.execute(
        "INSERT INTO accounts (business_id, kind, name, last4, currency) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![business, kind, name, last4, plan.currency],
    )?;
    Result::Ok(conn.last_insert_rowid())
}

pub(crate) fn upsert_source_file(
    conn: &Connection,
    business: i64,
    staged: &Staged,
    kind: SourceKind,
    delimiter: Option<u8>,
    pages: Option<u32>,
) -> ApiResult<i64> {
    let delimiter = delimiter.map(|d| (d as char).to_string());
    let media = if staged.is_pdf { "application/pdf" } else { "text/csv" };
    let ext = if staged.is_pdf { "pdf" } else { "csv" };
    let stored = format!("files/{business}-{}.{ext}", staged.sha256);
    conn.execute(
        "INSERT INTO source_files (business_id, name, sha256, size_bytes, media_type, detected_source, encoding, delimiter, page_count, stored_path, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (business_id, sha256) DO UPDATE SET name = excluded.name, detected_source = excluded.detected_source,
             encoding = excluded.encoding, delimiter = excluded.delimiter, page_count = excluded.page_count,
             stored_path = excluded.stored_path, imported_at = excluded.imported_at",
        params![business, staged.name, staged.sha256, staged.size_bytes, media, kind_name(kind), staged.encoding, delimiter, pages, stored, now_utc()],
    )?;
    Result::Ok(conn.query_row(
        "SELECT id FROM source_files WHERE business_id = ?1 AND sha256 = ?2",
        params![business, staged.sha256],
        |r| r.get(0),
    )?)
}

/// Refuse a second import of the same bytes and clear away any interrupted attempt.
pub(crate) fn claim_file(conn: &Connection, business: i64, sha: &str) -> ApiResult<()> {
    if let Some(copy) = committed_copy(conn, business, sha)? {
        return Err(ApiError::Conflict(format!(
            "This file was already imported on {} as \"{}\". Undo that import first if you want to import it again.",
            normalize::dated(copy.imported_at.get(..10).unwrap_or("")),
            copy.file_name
        )));
    }
    let stale: Vec<i64> = conn
        .prepare(
            "SELECT b.id FROM import_batches b JOIN source_files f ON f.id = b.source_file_id
             WHERE f.business_id = ?1 AND f.sha256 = ?2 AND b.status IN ('preview', 'failed')",
        )?
        .query_map(params![business, sha], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for batch in stale {
        conn.execute("DELETE FROM source_rows WHERE import_batch_id = ?1", [batch])?;
        conn.execute("DELETE FROM import_batches WHERE id = ?1", [batch])?;
    }
    Result::Ok(())
}

struct Session {
    business: i64,
    batch: i64,
    file: i64,
    target: Target,
    negate: bool,
    dedupe: Dedupe,
    normalizer: Normalizer,
    counts: ImportCounts,
    balances: Balances,
    warnings: Vec<ImportWarning>,
}

impl ImportCounts {
    pub(crate) fn zero() -> Self {
        Self { total: 0, accepted: 0, rejected: 0, needs_review: 0, duplicate: 0, skipped: 0 }
    }

    pub(crate) fn add(&mut self, outcome: RowOutcome) {
        self.total += 1;
        match outcome {
            RowOutcome::Accepted => self.accepted += 1,
            RowOutcome::Rejected => self.rejected += 1,
            RowOutcome::NeedsReview => self.needs_review += 1,
            RowOutcome::Duplicate => self.duplicate += 1,
            RowOutcome::Skipped => self.skipped += 1,
        }
    }
}

pub(crate) fn outcome_name(outcome: RowOutcome) -> &'static str {
    match outcome {
        RowOutcome::Accepted => "accepted",
        RowOutcome::Rejected => "rejected",
        RowOutcome::NeedsReview => "needs_review",
        RowOutcome::Duplicate => "duplicate",
        RowOutcome::Skipped => "skipped",
    }
}

pub(crate) fn outcome_from(name: &str) -> RowOutcome {
    match name {
        "accepted" => RowOutcome::Accepted,
        "rejected" => RowOutcome::Rejected,
        "needs_review" => RowOutcome::NeedsReview,
        "duplicate" => RowOutcome::Duplicate,
        _ => RowOutcome::Skipped,
    }
}

/// End-of-day balances stated by the file. Files run oldest first or newest first; the running
/// figures themselves say which, so the last transaction of each day can be picked.
#[derive(Default)]
struct Balances {
    #[allow(clippy::type_complexity)]
    days: std::collections::BTreeMap<String, ((i64, i64), (i64, i64))>,
    previous: Option<(i64, i64, String)>,
    ascending: i64,
    descending: i64,
    first_date: Option<String>,
    last_date: Option<String>,
}

impl Balances {
    fn see(&mut self, date: &str, amount: i64, balance: i64, source_row: i64) {
        if let Some((prev_balance, prev_amount, _)) = &self.previous {
            if prev_balance.checked_add(amount) == Some(balance) {
                self.ascending += 1;
            }
            if balance.checked_add(*prev_amount) == Some(*prev_balance) {
                self.descending += 1;
            }
        }
        self.previous = Some((balance, amount, date.to_string()));
        self.first_date.get_or_insert_with(|| date.to_string());
        self.last_date = Some(date.to_string());
        self.days
            .entry(date.to_string())
            .and_modify(|(_, last)| *last = (balance, source_row))
            .or_insert(((balance, source_row), (balance, source_row)));
    }

    fn save(
        &self,
        conn: &Connection,
        business: i64,
        account: i64,
        currency: &str,
    ) -> ApiResult<()> {
        let newest_first = match self.ascending.cmp(&self.descending) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Greater => false,
            std::cmp::Ordering::Equal => self.first_date > self.last_date,
        };
        for (date, (first, last)) in &self.days {
            let (balance, row) = if newest_first { first } else { last };
            conn.execute(
                "INSERT OR IGNORE INTO account_balances (business_id, account_id, as_of_date, balance_minor, currency, source_row_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![business, account, date, balance, currency, row],
            )?;
        }
        Result::Ok(())
    }
}

/// Create the file, batch and target records. `save_template` is only set on commit.
fn begin(
    conn: &Connection,
    plan: &Plan,
    business: i64,
    save_template: Option<&str>,
) -> ApiResult<Session> {
    claim_file(conn, business, &plan.staged.sha256)?;
    let file = upsert_source_file(
        conn,
        business,
        &plan.staged,
        plan.kind,
        Some(plan.dialect.delimiter),
        None,
    )?;
    let mut target = Target::default();
    if matches!(plan.kind, SourceKind::BankCsv | SourceKind::CardCsv) {
        target.account_id = Some(resolve_account(conn, plan, business)?);
    }
    if needs_processor(plan.kind) {
        target.processor_id =
            Some(resolve_processor(conn, business, plan.kind, &plan.options, "Card processor")?);
    }
    let template = match save_template.map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => Some(store_template(
            conn,
            business,
            None,
            name,
            plan.kind,
            &mapping::signature(&plan.header),
            &plan.mapping,
            &plan.options,
        )?),
        None => None,
    };
    let mapping_json = json!({ "columns": plan.header, "mapping": plan.mapping }).to_string();
    conn.execute(
        "INSERT INTO import_batches (business_id, source_file_id, template_id, source_kind, status, account_id, processor_id, mapping_json, options_json, created_at)
         VALUES (?1, ?2, ?3, ?4, 'preview', ?5, ?6, ?7, ?8, ?9)",
        params![business, file, template, kind_name(plan.kind), target.account_id, target.processor_id, mapping_json, serde_json::to_string(&plan.options)?, now_utc()],
    )?;
    let negate = plan.options.negate_amounts.unwrap_or(false);
    Result::Ok(Session {
        business,
        batch: conn.last_insert_rowid(),
        file,
        target,
        negate,
        dedupe: Dedupe::default(),
        normalizer: plan.normalizer()?,
        counts: ImportCounts::zero(),
        balances: Balances::default(),
        warnings: Vec::new(),
    })
}

/// A stored row being written again on the owner's say-so.
struct Stored {
    id: i64,
    /// Write it even though it looks like one already imported.
    force: bool,
}

/// Decide what one row is, store it and, if accepted, its records.
fn process(conn: &Connection, s: &mut Session, row: &RawRow) -> ApiResult<PreviewRow> {
    apply(conn, s, row, None)
}

fn apply(
    conn: &Connection,
    s: &mut Session,
    row: &RawRow,
    stored: Option<&Stored>,
) -> ApiResult<PreviewRow> {
    let mut parsed: Parsed = s.normalizer.parse(row);
    let writer = Writer {
        conn,
        business: s.business,
        batch: s.batch,
        kind: s.normalizer.kind,
        currency: &s.normalizer.currency,
        target: s.target,
        negate: s.negate,
    };
    let bank = matches!(writer.kind, SourceKind::BankCsv | SourceKind::CardCsv);
    let mut hash = String::new();
    let mut content = String::new();
    let mut depends_on = None;
    if parsed.outcome == RowOutcome::Accepted
        && let Some((outcome, code, message)) = writer.check(&parsed)?
    {
        parsed.fail(outcome, code, message, None);
    }
    if parsed.outcome == RowOutcome::Accepted {
        let key = write::natural_key(writer.kind, s.target, &parsed);
        let balance = parsed.money("balance");
        let mut seen = s.dedupe.check(conn, s.business, s.batch, row.row_number, &key, balance)?;
        // A corrected row is also compared with the rows of its own file.
        if let (Some(stored), Seen::New(h)) = (stored, &seen) {
            let twin: Option<i64> = conn
                .query_row(
                    "SELECT row_number FROM source_rows WHERE business_id = ?1 AND row_hash = ?2
                       AND outcome = 'accepted' AND id <> ?3 LIMIT 1",
                    params![s.business, h, stored.id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(row) = twin {
                seen = Seen::Duplicate { hash: h.clone(), batch: s.batch, row };
            }
        }
        if let (
            Some(Stored { id, force: true }),
            Seen::Duplicate { hash, .. } | Seen::Conflict { hash, .. },
        ) = (stored, &seen)
        {
            seen = Seen::New(csv::sha256_hex(format!("{hash}\u{1f}accepted\u{1f}{id}").as_bytes()));
        }
        match seen {
            Seen::New(h) => hash = h,
            Seen::Duplicate { hash: h, batch, row: earlier } => {
                hash = h;
                let message = if batch != s.batch {
                    depends_on = Some(batch);
                    format!("Already imported (row {earlier} of an earlier file).")
                } else if earlier == 0 {
                    "Repeats an earlier line exactly, including the running balance.".into()
                } else {
                    format!("Repeats row {earlier} of this file.")
                };
                parsed.fail(RowOutcome::Duplicate, "already_imported", message, None);
            }
            Seen::Conflict { hash: h, batch, row: earlier } => {
                hash = h;
                let place = if batch == s.batch { "of this file" } else { "of an earlier file" };
                parsed.fail(
                    RowOutcome::NeedsReview,
                    "conflict",
                    format!("Row {earlier} {place} has the same identifier but different figures. Check which is right."),
                    None,
                );
            }
        }
        content = key.content;
    }
    let source_row = match stored {
        Some(stored) => {
            conn.execute(
                "UPDATE source_rows SET row_hash = ?2 WHERE id = ?1",
                params![stored.id, hash],
            )?;
            stored.id
        }
        None => {
            conn.prepare_cached(
                "INSERT INTO source_rows (business_id, source_file_id, import_batch_id, row_number, raw_json, row_hash, outcome)
                 VALUES (?1, ?2, ?3, ?4, '{}', ?5, 'skipped')",
            )?
            .execute(params![s.business, s.file, s.batch, row.row_number, hash])?;
            conn.last_insert_rowid()
        }
    };
    let mut extra = serde_json::Map::new();
    let mut record: Option<RecordRef> = None;
    if parsed.outcome == RowOutcome::Accepted {
        conn.execute_batch("SAVEPOINT one_row")?;
        match writer.write(&parsed, source_row, &hash) {
            Result::Ok(written) => {
                conn.execute_batch("RELEASE one_row")?;
                if let Some((code, message)) = written.reason {
                    parsed.fail(written.outcome, code, message, None);
                }
                record = written.record;
                depends_on = written.depends_on;
                extra = written.links;
            }
            Err(e @ (ApiError::InvalidArgs(_) | ApiError::Conflict(_))) => {
                conn.execute_batch("ROLLBACK TO one_row; RELEASE one_row")?;
                parsed.fail(
                    RowOutcome::Rejected,
                    "not_saved",
                    format!("This row could not be saved: {e}."),
                    None,
                );
            }
            Err(e) => return Err(e),
        }
    }
    extra.insert("cells".into(), json!(row.cells));
    if !content.is_empty() {
        extra.insert("content".into(), json!(content));
    }
    if let Some(batch) = depends_on {
        extra.insert("depends_on".into(), json!(batch));
    }
    if let Some(r) = record {
        extra.insert("rec".into(), serde_json::to_value(r)?);
    }
    conn.prepare_cached("UPDATE source_rows SET raw_json = ?2, outcome = ?3, reason_code = ?4, reason = ?5 WHERE id = ?1")?
        .execute(params![
            source_row,
            Value::Object(extra).to_string(),
            outcome_name(parsed.outcome),
            parsed.reasons.first().map(|r| r.code.as_str()),
            (!parsed.reasons.is_empty()).then(|| parsed.reasons.iter().map(|r| r.message.as_str()).collect::<Vec<_>>().join(" ")),
        ])?;
    if bank
        && matches!(parsed.outcome, RowOutcome::Accepted | RowOutcome::Duplicate)
        && let (Some(date), Some(amount), Some(balance)) =
            (parsed.date("posted_on"), write::bank_amount(&parsed), parsed.money("balance"))
    {
        let amount = if s.negate && parsed.money("amount").is_some() { -amount } else { amount };
        s.balances.see(date, amount, balance, source_row);
    }
    s.counts.add(parsed.outcome);
    Result::Ok(PreviewRow {
        row_number: row.row_number,
        raw: row.cells.clone(),
        normalized: s.normalizer.shown(&parsed),
        outcome: parsed.outcome,
        reasons: parsed.reasons,
    })
}

/// Balances, cross-file links, counts and the audit entry.
fn finish(conn: &Connection, s: &Session, plan_currency: &str) -> ApiResult<()> {
    if let Some(account) = s.target.account_id {
        s.balances.save(conn, s.business, account, plan_currency)?;
    }
    write::link(conn, s.business)?;
    finish_batch(conn, s.business, s.batch, &s.counts)
}

pub(crate) fn finish_batch(
    conn: &Connection,
    business: i64,
    batch: i64,
    counts: &ImportCounts,
) -> ApiResult<()> {
    let finished = conn.execute(
        "UPDATE import_batches SET status = 'committed', committed_at = ?2, rows_total = ?3, accepted = ?4, rejected = ?5, needs_review = ?6, duplicate = ?7 WHERE id = ?1 AND status = 'preview'",
        params![batch, now_utc(), counts.total, counts.accepted, counts.rejected, counts.needs_review, counts.duplicate],
    )?;
    // Something else cleared it away as unfinished, so its rows are not all here.
    if finished == 0 {
        return Err(ApiError::Conflict("This import was interrupted. Run it again.".into()));
    }
    audit::append(
        conn,
        NewAudit {
            business_id: Some(business),
            actor: "owner",
            action: "import.commit",
            entity: Some(("import_batch", batch)),
            detail: json!({ "rows": counts.total, "accepted": counts.accepted }),
        },
    )?;
    Result::Ok(())
}

/// Move the staged copy into place and drop the staging files.
pub(crate) fn keep_file(ctx: &Ctx, business: i64, staged: &Staged) -> ApiResult<()> {
    let ext = if staged.is_pdf { "pdf" } else { "csv" };
    let target = ctx.data_dir.join("files").join(format!("{business}-{}.{ext}", staged.sha256));
    std::fs::copy(&staged.path, &target)?;
    crate::db::restrict_permissions(&target)?;
    let (data, meta) = staged_paths(ctx, business, &staged.sha256)?;
    std::fs::remove_file(data).ok();
    std::fs::remove_file(meta).ok();
    Result::Ok(())
}

/// Take back everything an import that did not finish had already saved, including what its
/// rows added to records from other files.
fn abandon(conn: &Connection, business: i64, batch: i64) -> ApiResult<()> {
    let rows = "(SELECT id FROM source_rows WHERE import_batch_id = ?1)";
    remove_records(conn, business, rows, batch)?;
    conn.execute("DELETE FROM source_rows WHERE import_batch_id = ?1", [batch])?;
    conn.execute("UPDATE import_batches SET status = 'failed' WHERE id = ?1", [batch])?;
    Result::Ok(())
}

/// The process ended during an import: nothing of it stays. Called when the data is opened,
/// before anything can be importing.
pub(crate) fn clear_unfinished(db: &crate::db::Db) -> ApiResult<()> {
    db.write(|tx| {
        let unfinished: Vec<(i64, i64)> = tx
            .prepare("SELECT business_id, id FROM import_batches WHERE status = 'preview'")?
            .query_map([], |r| Result::Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (business, batch) in unfinished {
            abandon(tx, business, batch)?;
        }
        Result::Ok(())
    })
}

/// Save the rows in bounded transactions. `progress` is called between them, `stopped` within them.
///
/// Three indexes are ordered by a hash, so each transaction rewrites pages all over them. With
/// blocks of one size a long file writes those pages again for every block: 150,000 rows wrote
/// 8 GB. Blocks that grow with the rows already saved keep that to 1.6 GB.
fn commit_csv(
    ctx: &Ctx,
    business: i64,
    plan: &Plan,
    save_template: Option<&str>,
    stopped: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, u64) -> ApiResult<()>,
) -> ApiResult<ImportSummary> {
    let mut session = ctx.db.write(|tx| begin(tx, plan, business, save_template))?;
    let total = u64::try_from(plan.total_rows).unwrap_or(0);
    let go_on = || {
        if stopped() {
            return Err(ApiError::Conflict("The import was stopped; nothing was kept.".into()));
        }
        Result::Ok(())
    };
    let result = (|| {
        let (fewest, most) = BLOCK_ROWS;
        let mut pending: Vec<RawRow> = Vec::with_capacity(fewest);
        let mut read = 0_usize;
        let mut done = 0_u64;
        let mut flush = |rows: &mut Vec<RawRow>, session: &mut Session| -> ApiResult<()> {
            ctx.db.write(|tx| {
                for (n, row) in rows.iter().enumerate() {
                    if n % STOP_EVERY == 0 {
                        go_on()?;
                    }
                    process(tx, session, row)?;
                }
                Result::Ok(())
            })?;
            done += rows.len() as u64;
            rows.clear();
            progress(done, total)
        };
        csv::for_each_row(&plan.staged.path, &plan.dialect, &mut |row| {
            pending.push(row);
            read += 1;
            if pending.len() >= (read / 8).clamp(fewest, most) {
                flush(&mut pending, &mut session)?;
            }
            Result::Ok(())
        })?;
        flush(&mut pending, &mut session)?;
        go_on()?;
        keep_file(ctx, business, &plan.staged)?;
        ctx.db.write(|tx| finish(tx, &session, &plan.currency))
    })();
    if let Err(e) = result {
        ctx.db.write(|tx| abandon(tx, business, session.batch))?;
        return Err(e);
    }
    Result::Ok(ImportSummary {
        batch_id: session.batch,
        file_id: session.file,
        counts: session.counts,
    })
}

// ---- ops ----

struct Template {
    info: ImportTemplate,
}

fn templates(conn: &Connection, business: i64) -> ApiResult<Vec<Template>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, source_kind, header_signature, mapping_json, options_json, builtin FROM import_templates
         WHERE business_id = ?1 OR business_id IS NULL ORDER BY business_id IS NULL, updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([business], |r| {
            Result::Ok(Template {
                info: ImportTemplate {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    source_kind: kind_from_name(&r.get::<_, String>(2)?),
                    header_signature: r.get(3)?,
                    mapping: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
                    options: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                    builtin: r.get(6)?,
                },
            })
        })?
        .collect::<Result<_, _>>()?;
    Result::Ok(rows)
}

type Assignments = Vec<(String, Option<String>)>;

/// The saved template that fits this header: exactly, or the closest one still usable.
fn matching_template(
    conn: &Connection,
    business: i64,
    columns: &[String],
) -> ApiResult<Option<(ImportTemplate, Assignments, i64)>> {
    let signature = mapping::signature(columns);
    let mut best: Option<(ImportTemplate, Assignments, i64)> = None;
    for t in templates(conn, business)? {
        let Some(saved) = &t.info.header_signature else { continue };
        let score =
            if *saved == signature { 1_000_000 } else { mapping::similarity(saved, &signature) };
        if score < 700_000 || best.as_ref().is_some_and(|(_, _, s)| *s >= score) {
            continue;
        }
        if let Some(applied) = mapping::apply_template(t.info.source_kind, &t.info.mapping, columns)
        {
            best = Some((t.info, applied, score));
        }
    }
    Result::Ok(best)
}

/// Fill unset options from a template's.
fn with_defaults(mut options: ParseOptions, d: &ParseOptions) -> ParseOptions {
    macro_rules! fill {
        ($($f:ident),*) => { $( if options.$f.is_none() { options.$f = d.$f.clone(); } )* };
    }
    fill!(
        delimiter,
        encoding,
        header_row,
        date_order,
        number_style,
        timezone,
        account_id,
        processor_id,
        account_name,
        negate_amounts,
        sheet
    );
    options
}

fn inspect_staged(
    ctx: &Ctx,
    business: i64,
    staged: Staged,
    forced: Option<SourceKind>,
    overrides: &ParseOptions,
) -> ApiResult<Inspection> {
    let duplicate_of = ctx.db.read(|c| committed_copy(c, business, &staged.sha256))?;
    if staged.is_pdf {
        return pdf::inspect(ctx, business, &staged, forced, duplicate_of);
    }
    let mut dialect = dialect_for(&staged, overrides)?;
    let mut columns = csv::columns(&staged.path, &dialect)?;
    let template = ctx
        .db
        .read(|c| matching_template(c, business, &columns))?
        .filter(|(t, _, _)| forced.is_none_or(|k| k == t.source_kind));
    let mut options = overrides.clone();
    if let Some((t, _, _)) = &template {
        options = with_defaults(options, &t.options);
        // An id belongs to the file it was saved from only if it still exists; names are safer.
        dialect = dialect_for(&staged, &options)?;
        columns = csv::columns(&staged.path, &dialect)?;
    }
    let mut samples = Vec::new();
    let mut total = 0_i64;
    csv::for_each_row(&staged.path, &dialect, &mut |row| {
        if samples.len() < 200 {
            samples.push(row.cells);
        }
        total += 1;
        Result::Ok(())
    })?;
    let detection = detect::detect_csv(&staged.name, &columns);
    let mut warnings = Vec::new();
    let mut warn = |code: &str, message: String| {
        warnings.push(ImportWarning { code: code.into(), message, row_number: None })
    };
    let (kind, confidence, reasons, mapping, template_id) = match template {
        Some((t, applied, score)) => {
            let mut suggested = mapping::suggest(t.source_kind, &columns, &samples);
            for m in &mut suggested {
                if let Some((_, column)) = applied.iter().find(|(f, _)| *f == m.field) {
                    m.column = column.clone();
                    m.confidence_ppm = if column.is_some() { score } else { 0 };
                }
            }
            if score < 1_000_000 {
                warn(
                    "format_changed",
                    format!(
                        "The columns differ a little from the last \"{}\" file. Check the mapping.",
                        t.name
                    ),
                );
            }
            (
                t.source_kind,
                score,
                vec![format!("Matches your saved template \"{}\".", t.name)],
                suggested,
                Some(t.id),
            )
        }
        None => {
            let kind = forced.unwrap_or(detection.kind);
            let kind = if kind == SourceKind::Unknown { SourceKind::Generic } else { kind };
            let confidence = if forced.is_some() { 1_000_000 } else { detection.confidence_ppm };
            (kind, confidence, detection.reasons, mapping::suggest(kind, &columns, &samples), None)
        }
    };
    if total == 0 {
        warn("no_rows", "The file has column names but no rows.".into());
    }
    for m in mapping.iter().filter(|m| m.required && m.column.is_none()) {
        warn(
            "missing_column",
            format!("No column found for {}. Choose one before importing.", m.label),
        );
    }
    for m in mapping.iter().filter(|m| m.column.is_some() && m.confidence_ppm < 850_000) {
        warn(
            "uncertain_column",
            format!(
                "{} was guessed from \"{}\". Please check it.",
                m.label,
                m.column.clone().unwrap_or_default()
            ),
        );
    }
    let assignments: Vec<ColumnAssignment> = mapping
        .iter()
        .map(|m| ColumnAssignment { field: m.field.clone(), column: m.column.clone() })
        .collect();
    let mut evidence = Evidence::default();
    let currency = ctx.db.read(|c| Result::Ok(crate::business::get(c, business)?.currency))?;
    let observer =
        Normalizer::new(kind, &columns, &assignments, &options, &currency, time_zone("UTC")?)?;
    for cells in &samples {
        observer.observe(&RawRow { row_number: 0, cells: cells.clone() }, &mut evidence);
    }
    if total > samples.len() as i64 {
        csv::for_each_row(&staged.path, &dialect, &mut |row| {
            observer.observe(&row, &mut evidence);
            Result::Ok(())
        })?;
    }
    if options.date_order.is_none() {
        options.date_order = evidence.date_order();
        if options.date_order.is_none()
            && let Some(example) = &evidence.ambiguous_example
        {
            warn(
                "ambiguous_dates",
                format!(
                    "Dates such as {example} could be month first or day first. Choose one; until then those rows need review."
                ),
            );
        }
    }
    if options.number_style.is_none() {
        options.number_style = Some(evidence.number_style());
    }
    options.header_row = Some(dialect.header_row);
    options.delimiter = Some((dialect.delimiter as char).to_string());
    options.encoding = staged.encoding.clone();
    if kind == SourceKind::CardCsv && options.negate_amounts.is_none() {
        let column = assignments
            .iter()
            .find(|a| a.field == "amount")
            .and_then(|a| a.column.as_ref())
            .and_then(|c| columns.iter().position(|h| h == c));
        if let Some(i) = column {
            let negative = samples
                .iter()
                .filter(|r| r.get(i).is_some_and(|c| c.starts_with('-') || c.starts_with('(')))
                .count();
            if negative * 2 < samples.len() {
                options.negate_amounts = Some(true);
                warn("sign_flipped", "Most amounts are positive, so this card file lists charges as positive numbers. They will be recorded as money out; turn this off if that is wrong.".into());
            }
        }
    }
    if duplicate_of.is_some() {
        warn("already_imported", "This exact file was already imported.".into());
    }
    Result::Ok(Inspection {
        inspection_id: staged.sha256.clone(),
        file_name: staged.name.clone(),
        sha256: staged.sha256.clone(),
        size_bytes: staged.size_bytes,
        detected: kind,
        confidence_ppm: confidence,
        reasons,
        encoding: staged.encoding.clone(),
        delimiter: options.delimiter.clone(),
        header_row: Some(dialect.header_row),
        columns,
        preview_rows: samples.into_iter().take(20).collect(),
        total_rows: total,
        mapping,
        options,
        warnings,
        duplicate_of,
        template_id,
        page_count: None,
    })
}

/// Op `import_inspect`. Stage a file; detect type, encoding, delimiter, header; suggest mapping; flag duplicates. Writes no records.
pub fn inspect(ctx: &Ctx, req: ImportInspectReq) -> ApiResult<Inspection> {
    ctx.db.read(|c| crate::business::get(c, req.business_id).map(|_| ()))?;
    let staged = stage(ctx, req.business_id, &req.source)?;
    inspect_staged(ctx, req.business_id, staged, req.source_kind, &req.options.unwrap_or_default())
}

fn csv_plan(ctx: &Ctx, req: &ImportPlanReq, staged: Staged) -> ApiResult<Plan> {
    if req.mapping.is_empty() {
        return Err(ApiError::invalid("no columns are mapped"));
    }
    if profiles::fields(req.source_kind).is_empty() {
        return Err(ApiError::invalid("that file type only applies to PDF files"));
    }
    let dialect = dialect_for(&staged, &req.options)?;
    plan(
        ctx,
        req.business_id,
        staged,
        req.source_kind,
        dialect,
        req.mapping.clone(),
        req.options.clone(),
    )
}

/// Sentinel used to roll the preview transaction back.
const DISCARD: &str = "preview";

/// Op `import_preview`. Apply a mapping without saving: normalised rows and accepted/rejected/needs-review with reasons.
pub fn preview(ctx: &Ctx, req: ImportPlanReq) -> ApiResult<ImportPreview> {
    let staged = load_staged(ctx, req.business_id, &req.inspection_id)?;
    let limit = req.limit.unwrap_or(100).clamp(1, 1000) as usize;
    if staged.is_pdf {
        return pdf::preview(ctx, req.business_id, &staged, req.source_kind);
    }
    let plan = csv_plan(ctx, &req, staged)?;
    let mut out = None;
    let rolled_back = ctx.db.write(|tx| -> ApiResult<()> {
        let mut session = begin(tx, &plan, req.business_id, None)?;
        let mut rows = Vec::new();
        let mut problems = 0;
        csv::for_each_row(&plan.staged.path, &plan.dialect, &mut |raw| {
            let row = process(tx, &mut session, &raw)?;
            // The first rows, plus the first problems wherever they are.
            if rows.len() < limit {
                rows.push(row);
            } else if row.outcome != RowOutcome::Accepted && problems < 50 {
                problems += 1;
                rows.push(row);
            }
            Result::Ok(())
        })?;
        out = Some(ImportPreview {
            counts: session.counts.clone(),
            rows,
            warnings: std::mem::take(&mut session.warnings),
        });
        Err(ApiError::internal(DISCARD))
    });
    match (out, rolled_back) {
        (Some(preview), _) => Result::Ok(preview),
        (None, Err(e)) => Err(e),
        (None, Result::Ok(())) => Err(ApiError::internal("the preview did not run")),
    }
}

/// Op `import_commit`. Job: save file, rows and records; then run pipeline::after_import. Result: ImportSummary.
pub fn commit(ctx: &Ctx, req: ImportPlanReq) -> ApiResult<JobRef> {
    let staged = load_staged(ctx, req.business_id, &req.inspection_id)?;
    ctx.db.read(|c| {
        if let Some(copy) = committed_copy(c, req.business_id, &staged.sha256)? {
            return Err(ApiError::Conflict(format!("This file was already imported as \"{}\". Undo that import first if you want to import it again.", copy.file_name)));
        }
        Result::Ok(())
    })?;
    let business = req.business_id;
    let id = ctx.jobs.spawn(ctx, Some(business), "import", move |ctx, job| {
        let summary = if staged.is_pdf {
            pdf::commit(ctx, business, &staged, req.source_kind, &req.options)?
        } else {
            let plan = csv_plan(ctx, &req, staged)?;
            commit_csv(
                ctx,
                business,
                &plan,
                req.save_template_name.as_deref(),
                &|| job.is_canceled(),
                &mut |done, total| job.progress(done, Some(total), "Importing rows"),
            )?
        };
        job.progress(1, Some(1), "Checking matches")?;
        crate::pipeline::after_import(ctx, business)?;
        Result::Ok(serde_json::to_value(summary)?)
    })?;
    Result::Ok(JobRef { job_id: id })
}

/// Commit a mapped CSV file now, without a job and without the pipeline that follows.
pub(crate) fn commit_deferred(ctx: &Ctx, req: ImportPlanReq) -> ApiResult<()> {
    let staged = load_staged(ctx, req.business_id, &req.inspection_id)?;
    let plan = csv_plan(ctx, &req, staged)?;
    let template = req.save_template_name.as_deref();
    commit_csv(ctx, req.business_id, &plan, template, &|| false, &mut |_, _| Result::Ok(()))?;
    Result::Ok(())
}

/// Inspect and commit one file synchronously with the suggested mapping plus `overrides`,
/// on the same code path as the UI. Used by `dt-cli` and tests.
pub fn import_file(
    ctx: &Ctx,
    business_id: i64,
    path: &Path,
    source_kind: Option<SourceKind>,
    overrides: ParseOptions,
) -> ApiResult<ImportSummary> {
    let summary = import_file_deferred(ctx, business_id, path, source_kind, overrides)?;
    crate::pipeline::after_import(ctx, business_id)?;
    Result::Ok(summary)
}

/// `import_file` without the pipeline that follows it, for a caller that imports many files
/// and runs `pipeline::after_import` once at the end.
pub(crate) fn import_file_deferred(
    ctx: &Ctx,
    business_id: i64,
    path: &Path,
    source_kind: Option<SourceKind>,
    overrides: ParseOptions,
) -> ApiResult<ImportSummary> {
    ctx.db.read(|c| crate::business::get(c, business_id).map(|_| ()))?;
    let staged = stage(ctx, business_id, &ImportSource::Path { path: path.display().to_string() })?;
    let inspection = inspect_staged(ctx, business_id, staged.clone(), source_kind, &overrides)?;
    let kind = source_kind.unwrap_or(inspection.detected);
    let summary = if staged.is_pdf {
        pdf::commit(ctx, business_id, &staged, kind, &overrides)?
    } else {
        let mapping = inspection
            .mapping
            .iter()
            .map(|m| ColumnAssignment { field: m.field.clone(), column: m.column.clone() })
            .collect();
        let mut options = inspection.options.clone();
        options.encoding = overrides.encoding.clone();
        // The suggested number style is only a reading of the file; keep it unless overridden.
        options.date_order =
            overrides.date_order.or(options.date_order.filter(|o| *o != DateOrder::Ymd));
        let req = ImportPlanReq {
            business_id,
            inspection_id: inspection.inspection_id,
            source_kind: kind,
            mapping,
            options,
            limit: None,
            save_template_name: None,
        };
        let plan = csv_plan(ctx, &req, staged)?;
        commit_csv(ctx, business_id, &plan, None, &|| false, &mut |_, _| Result::Ok(()))?
    };
    Result::Ok(summary)
}

// ---- history ----

const BATCH_COLUMNS: &str =
    "b.id, b.source_file_id, f.name, b.source_kind, b.status, b.rows_total, b.accepted, b.rejected,
    b.needs_review, b.duplicate, b.committed_at, b.undone_at";

fn batch_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<ImportBatch> {
    let (total, accepted, rejected, needs_review, duplicate): (i64, i64, i64, i64, i64) =
        (r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?);
    Result::Ok(ImportBatch {
        batch_id: r.get(0)?,
        file_id: r.get(1)?,
        file_name: r.get(2)?,
        source_kind: kind_from_name(&r.get::<_, String>(3)?),
        status: match r.get::<_, String>(4)?.as_str() {
            "committed" => BatchStatus::Committed,
            "undone" => BatchStatus::Undone,
            "failed" => BatchStatus::Failed,
            _ => BatchStatus::Preview,
        },
        counts: ImportCounts {
            total,
            accepted,
            rejected,
            needs_review,
            duplicate,
            skipped: total - accepted - rejected - needs_review - duplicate,
        },
        committed_at: r.get(10)?,
        undone_at: r.get(11)?,
    })
}

fn batch(conn: &Connection, business: i64, id: i64) -> ApiResult<ImportBatch> {
    conn.query_row(
        &format!("SELECT {BATCH_COLUMNS} FROM import_batches b JOIN source_files f ON f.id = b.source_file_id WHERE b.business_id = ?1 AND b.id = ?2"),
        params![business, id],
        batch_from,
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("that import"))
}

/// Op `import_list`. Import history.
pub fn list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<ImportBatch>> {
    ctx.db.read(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {BATCH_COLUMNS} FROM import_batches b JOIN source_files f ON f.id = b.source_file_id
             WHERE b.business_id = ?1 ORDER BY b.id DESC"
        ))?;
        let rows = stmt.query_map([req.business_id], batch_from)?.collect::<Result<_, _>>()?;
        Result::Ok(rows)
    })
}

/// Op `import_get`. Row-level outcome of one batch, filterable and paginated.
pub fn get(ctx: &Ctx, req: ImportGetReq) -> ApiResult<ImportDetail> {
    ctx.db.read(|c| {
        let info = batch(c, req.business_id, req.batch_id)?;
        let columns = columns_of(c, req.batch_id)?;
        let outcome = req.outcome.map(outcome_name);
        let search = req.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let filter = "import_batch_id = ?1 AND (?2 IS NULL OR outcome = ?2)
            AND (?3 IS NULL OR instr(lower(coalesce(json_extract(raw_json, '$.cells'), '')), lower(?3)) > 0)";
        let total_count: i64 = c.query_row(&format!("SELECT count(*) FROM source_rows WHERE {filter}"), params![req.batch_id, outcome, search], |r| r.get(0))?;
        // A cursor wins; otherwise a few rows of context before the one asked for.
        let after: i64 = crate::shared::decode_cursor(req.page.as_ref())?
            .unwrap_or_else(|| req.from_source_row.map_or(0, |id| id.saturating_sub(9)));
        let limit = crate::shared::page_limit(req.page.as_ref());
        #[allow(clippy::type_complexity)]
        let found: Vec<(i64, String, String, Option<String>, Option<String>)> = c
            .prepare(&format!("SELECT id, raw_json, outcome, reason_code, reason FROM source_rows WHERE {filter} AND id > ?4 ORDER BY id LIMIT ?5"))?
            .query_map(params![req.batch_id, outcome, search, after, limit as i64 + 1], |r| {
                Result::Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<_, _>>()?;
        let more = found.len() > limit;
        let ids: Vec<i64> = found.iter().take(limit).map(|r| r.0).collect();
        let mut sources = crate::shared::source_refs(c, &ids)?;
        let mut rows = Vec::with_capacity(ids.len());
        for (id, raw, outcome, code, reason) in found.into_iter().take(limit) {
            let Some(source) = sources.remove(&id) else { continue };
            rows.push(import_row(c, &columns, source, &raw, &outcome, code, reason)?);
        }
        let next_cursor = (more).then(|| ids.last().map(crate::shared::encode_cursor)).flatten();
        Result::Ok(ImportDetail { batch: info, columns, rows, total_count, next_cursor })
    })
}

fn columns_of(conn: &Connection, batch: i64) -> ApiResult<Vec<String>> {
    let json: String = conn.query_row(
        "SELECT coalesce(json_extract(mapping_json, '$.columns'), '[\"Field\",\"Value\"]')
         FROM import_batches WHERE id = ?1",
        [batch],
        |r| r.get(0),
    )?;
    Result::Ok(serde_json::from_str(&json).unwrap_or_default())
}

fn import_row(
    conn: &Connection,
    columns: &[String],
    source: SourceRef,
    raw: &str,
    outcome: &str,
    code: Option<String>,
    reason: Option<String>,
) -> ApiResult<ImportRow> {
    let raw: Value = serde_json::from_str(raw)?;
    let cells = raw["cells"].as_array().cloned().unwrap_or_default();
    Result::Ok(ImportRow {
        correction: correct::of_row(conn, source.source_row_id, columns)?,
        source,
        raw: cells
            .iter()
            .enumerate()
            .map(|(i, v)| FieldValue {
                field: columns.get(i).cloned().unwrap_or_else(|| format!("Column {}", i + 1)),
                value: v.as_str().unwrap_or_default().to_string(),
            })
            .collect(),
        outcome: outcome_from(outcome),
        reasons: reason
            .map(|message| vec![RowReason { code: code.unwrap_or_default(), message, field: None }])
            .unwrap_or_default(),
        record: serde_json::from_value(raw["rec"].clone()).ok(),
    })
}

/// Op `import_row_get`. The file and the row behind any source row.
pub fn row_get(ctx: &Ctx, req: ImportRowReq) -> ApiResult<ImportRowDetail> {
    ctx.db.read(|c| {
        #[allow(clippy::type_complexity)]
        let (batch_id, raw, outcome, code, reason): (
            i64,
            String,
            String,
            Option<String>,
            Option<String>,
        ) = c
            .query_row(
                "SELECT import_batch_id, raw_json, outcome, reason_code, reason FROM source_rows
                 WHERE id = ?1 AND business_id = ?2",
                [req.source_row_id, req.business_id],
                |r| Result::Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that row"))?;
        let columns = columns_of(c, batch_id)?;
        let source = crate::shared::source_refs(c, &[req.source_row_id])?
            .remove(&req.source_row_id)
            .ok_or_else(|| ApiError::not_found("that row"))?;
        Result::Ok(ImportRowDetail {
            batch: batch(c, req.business_id, batch_id)?,
            row: import_row(c, &columns, source, &raw, &outcome, code, reason)?,
        })
    })
}

// ---- undo ----

/// Tables whose rows a batch creates, with the reference kind matching uses for them.
const CREATED: &[(&str, Option<RefKind>)] = &[
    ("bank_transactions", Some(RefKind::BankTransaction)),
    ("sales", Some(RefKind::Sale)),
    ("sale_items", None),
    ("processor_balance_entries", Some(RefKind::BalanceEntry)),
    ("processor_fees", Some(RefKind::ProcessorFee)),
    ("payouts", Some(RefKind::Payout)),
    ("refunds", Some(RefKind::Refund)),
    ("chargebacks", Some(RefKind::Chargeback)),
    ("customer_invoices", Some(RefKind::Invoice)),
    ("customer_payments", Some(RefKind::CustomerPayment)),
    ("vendor_bills", Some(RefKind::VendorBill)),
    ("vendor_bill_lines", None),
    ("vendor_credits", Some(RefKind::VendorCredit)),
    ("purchase_orders", Some(RefKind::PurchaseOrder)),
    ("purchase_order_lines", None),
    ("receiving_records", Some(RefKind::ReceivingRecord)),
    ("receiving_lines", None),
    ("inventory_snapshots", None),
    ("recipe_lines", None),
    ("account_balances", None),
];

/// Why this batch cannot be removed, if it cannot.
fn blockers(conn: &Connection, business: i64, batch: i64) -> ApiResult<Option<String>> {
    let dependent: Option<String> = conn
        .query_row(
            "SELECT f.name FROM source_rows s JOIN import_batches b ON b.id = s.import_batch_id JOIN source_files f ON f.id = s.source_file_id
             WHERE s.business_id = ?1 AND b.status = 'committed' AND s.import_batch_id <> ?2 AND json_extract(s.raw_json, '$.depends_on') = ?2
             ORDER BY b.id DESC LIMIT 1",
            params![business, batch],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(name) = dependent {
        return Result::Ok(Some(format!(
            "\"{name}\" was imported later and builds on this file. Undo that import first."
        )));
    }
    let rows = "(SELECT id FROM source_rows WHERE import_batch_id = ?1)";
    owner_blockers(conn, rows, batch)
}

/// Why records made from these rows cannot be removed: the owner has worked on them.
fn owner_blockers(conn: &Connection, rows: &str, key: i64) -> ApiResult<Option<String>> {
    for (table, kind) in CREATED {
        let Some(kind) = kind else { continue };
        let kind = serde_json::to_value(kind)?.as_str().unwrap_or_default().to_string();
        let approved: bool = conn
            .prepare(&format!(
                "SELECT 1 FROM {table} t WHERE t.source_row_id IN {rows} AND (
                    EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                            WHERE m.record_kind = ?2 AND m.record_id = t.id AND g.status = 'approved')
                    OR EXISTS (SELECT 1 FROM approval_decisions d WHERE d.business_id = t.business_id AND d.subject_kind = ?2
                            AND d.subject_id = t.id AND d.state = 'approved'))"
            ))?
            .exists(params![key, kind])?;
        if approved {
            return Result::Ok(Some("You approved a match or action that uses records from this file. Undo that decision first.".into()));
        }
    }
    let owner_work = [
        (
            format!(
                "SELECT 1 FROM vendor_bills WHERE source_row_id IN {rows} AND (approved_at IS NOT NULL OR status IN ('approved','scheduled'))"
            ),
            "You approved a bill from this file. Withdraw the approval first.",
        ),
        (
            format!(
                "SELECT 1 FROM promises_to_pay p JOIN customer_invoices i ON i.id = p.invoice_id WHERE i.source_row_id IN {rows}"
            ),
            "A promise to pay is recorded against an invoice from this file. Removing the file would lose it.",
        ),
        (
            format!(
                "SELECT 1 FROM reminder_drafts d JOIN customer_invoices i ON i.id = d.invoice_id WHERE i.source_row_id IN {rows}"
            ),
            "A reminder was saved for an invoice from this file. Removing the file would lose it.",
        ),
        (
            format!(
                "SELECT 1 FROM chargeback_evidence e JOIN chargebacks c ON c.id = e.chargeback_id WHERE c.source_row_id IN {rows}"
            ),
            "Evidence is attached to a dispute from this file. Detach it first.",
        ),
        (
            format!(
                "SELECT 1 FROM bank_transactions WHERE source_row_id IN {rows} AND category_source = 'user'"
            ),
            "You set categories on transactions from this file. Removing it would lose them; change them back first.",
        ),
    ];
    for (sql, message) in owner_work {
        if conn.prepare(&sql)?.exists([key])? {
            return Result::Ok(Some(message.into()));
        }
    }
    Result::Ok(None)
}

fn remove_batch(conn: &Connection, business: i64, id: i64) -> ApiResult<i64> {
    let info = batch(conn, business, id)?;
    if info.status != BatchStatus::Committed {
        return Err(ApiError::Conflict(
            "That import is not in place, so there is nothing to undo.".into(),
        ));
    }
    if let Some(reason) = blockers(conn, business, id)? {
        return Err(ApiError::Conflict(reason));
    }
    let rows = "(SELECT id FROM source_rows WHERE import_batch_id = ?1)";
    let removed = remove_records(conn, business, rows, id)?;
    conn.execute("DELETE FROM source_rows WHERE import_batch_id = ?1", [id])?;
    conn.execute(
        "UPDATE import_batches SET status = 'undone', undone_at = ?2 WHERE id = ?1",
        params![id, now_utc()],
    )?;
    audit::append(
        conn,
        NewAudit {
            business_id: Some(business),
            actor: "owner",
            action: "import.undo",
            entity: Some(("import_batch", id)),
            detail: json!({ "removed": removed }),
        },
    )?;
    Result::Ok(removed)
}

/// Delete everything made from the rows that `rows` (a subquery over `?1 = key`) selects.
/// The rows themselves stay.
fn remove_records(conn: &Connection, business: i64, rows: &str, key: i64) -> ApiResult<i64> {
    let mut refs = Vec::new();
    let mut removed = 0_i64;
    for (table, kind) in CREATED {
        let ids: Vec<i64> = conn
            .prepare(&format!("SELECT id FROM {table} WHERE source_row_id IN {rows}"))?
            .query_map([key], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        removed += ids.len() as i64;
        if let Some(kind) = kind {
            refs.extend(ids.into_iter().map(|id| RecordRef { kind: *kind, id }));
        }
    }
    match crate::matching::forget_records(conn, business, &refs) {
        Result::Ok(_) | Err(ApiError::NotImplemented(_)) => {}
        Err(e) => return Err(e),
    }
    // Amounts these rows added to a deposit or order that another file created.
    for (name, sql) in [
        ("payout_add", "UPDATE payouts SET amount_minor = amount_minor - ?2 WHERE id = ?1"),
        ("po_add", "UPDATE purchase_orders SET total_minor = total_minor - ?2 WHERE id = ?1"),
    ] {
        let adds: Vec<(i64, i64)> = conn
            .prepare(&format!(
                "SELECT json_extract(raw_json, '$.{name}'), json_extract(raw_json, '$.amount') FROM source_rows
                 WHERE id IN {rows} AND json_extract(raw_json, '$.{name}') IS NOT NULL"
            ))?
            .query_map([key], |r| Result::Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (target, amount) in adds {
            conn.execute(sql, params![target, amount])?;
        }
    }
    let invoices: Vec<i64> = conn
        .prepare(&format!(
            "SELECT a.invoice_id FROM invoice_allocations a JOIN customer_payments p ON p.id = a.payment_id WHERE p.source_row_id IN {rows}"
        ))?
        .query_map([key], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    // Products these rows introduced, unless other rows' lines now use them.
    removed += conn.execute(
        &format!(
            "DELETE FROM products WHERE source_row_id IN {rows}
               AND NOT EXISTS (SELECT 1 FROM vendor_bill_lines l WHERE l.product_id = products.id AND l.source_row_id NOT IN {rows})
               AND NOT EXISTS (SELECT 1 FROM purchase_order_lines l WHERE l.product_id = products.id AND l.source_row_id NOT IN {rows})
               AND NOT EXISTS (SELECT 1 FROM receiving_lines l WHERE l.product_id = products.id AND l.source_row_id NOT IN {rows})
               AND NOT EXISTS (SELECT 1 FROM sale_items l WHERE l.product_id = products.id AND l.source_row_id NOT IN {rows})
               AND NOT EXISTS (SELECT 1 FROM inventory_snapshots l WHERE l.product_id = products.id AND l.source_row_id NOT IN {rows})
               AND NOT EXISTS (SELECT 1 FROM recipe_lines l WHERE (l.item_product_id = products.id OR l.ingredient_product_id = products.id) AND l.source_row_id NOT IN {rows})"
        ),
        [key],
    )? as i64;
    // Lines before their headers: the reverse of the order they were created in. Payout parts
    // are not records of their own, so they are not counted.
    conn.execute(&format!("DELETE FROM payout_components WHERE source_row_id IN {rows}"), [key])?;
    for (table, _) in CREATED.iter().rev() {
        conn.execute(&format!("DELETE FROM {table} WHERE source_row_id IN {rows}"), [key])?;
    }
    conn.execute(&format!("DELETE FROM pdf_fields WHERE source_row_id IN {rows}"), [key])?;
    for invoice in invoices {
        write::refresh_invoice_status(conn, invoice)?;
    }
    Result::Ok(removed)
}

/// Op `import_undo`. Remove everything one batch created.
pub fn undo(ctx: &Ctx, req: ImportUndoReq) -> ApiResult<ImportUndoResult> {
    let removed = ctx.db.write(|tx| remove_batch(tx, req.business_id, req.batch_id))?;
    crate::pipeline::after_import(ctx, req.business_id)?;
    Result::Ok(ImportUndoResult { batch_id: req.batch_id, removed_records: removed })
}

// ---- templates ----

#[allow(clippy::too_many_arguments)]
fn store_template(
    conn: &Connection,
    business: i64,
    id: Option<i64>,
    name: &str,
    kind: SourceKind,
    signature: &str,
    mapping: &[ColumnAssignment],
    options: &ParseOptions,
) -> ApiResult<i64> {
    let name = name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(ApiError::invalid("give the template a name"));
    }
    // Ids of this particular import do not belong in a reusable template.
    let mut options = options.clone();
    options.account_id = None;
    options.processor_id = None;
    let now = now_utc();
    let existing = match id {
        Some(id) => Some(id),
        None => conn
            .query_row("SELECT id FROM import_templates WHERE business_id = ?1 AND name = ?2 AND builtin = 0", params![business, name], |r| r.get(0))
            .optional()?,
    };
    let (mapping, options) = (serde_json::to_string(mapping)?, serde_json::to_string(&options)?);
    if let Some(id) = existing {
        let changed = conn.execute(
            "UPDATE import_templates SET name = ?3, source_kind = ?4, header_signature = ?5, mapping_json = ?6, options_json = ?7, updated_at = ?8
             WHERE id = ?2 AND business_id = ?1 AND builtin = 0",
            params![business, id, name, kind_name(kind), signature, mapping, options, now],
        )?;
        if changed == 0 {
            return Err(ApiError::not_found("that template"));
        }
        return Result::Ok(id);
    }
    conn.execute(
        "INSERT INTO import_templates (business_id, name, source_kind, header_signature, mapping_json, options_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![business, name, kind_name(kind), signature, mapping, options, now],
    )?;
    Result::Ok(conn.last_insert_rowid())
}

/// Op `template_list`. Saved mapping templates.
pub fn template_list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<ImportTemplate>> {
    ctx.db
        .read(|c| Result::Ok(templates(c, req.business_id)?.into_iter().map(|t| t.info).collect()))
}

/// Op `template_save`. Create or update a mapping template.
pub fn template_save(ctx: &Ctx, req: TemplateSaveReq) -> ApiResult<ImportTemplate> {
    let t = req.template;
    let signature = t.header_signature.clone().unwrap_or_else(|| {
        let columns: Vec<String> = t.mapping.iter().filter_map(|m| m.column.clone()).collect();
        mapping::signature(&columns)
    });
    ctx.db.write(|tx| {
        crate::business::get(tx, req.business_id)?;
        let id = store_template(
            tx,
            req.business_id,
            t.id,
            &t.name,
            t.source_kind,
            &signature,
            &t.mapping,
            &t.options,
        )?;
        templates(tx, req.business_id)?
            .into_iter()
            .map(|t| t.info)
            .find(|t| t.id == id)
            .ok_or_else(|| ApiError::not_found("that template"))
    })
}

/// Op `template_delete`. Delete a user template.
pub fn template_delete(ctx: &Ctx, req: IdReq) -> ApiResult<Ok> {
    ctx.db.write(|tx| {
        let changed = tx.execute(
            "DELETE FROM import_templates WHERE business_id = ?1 AND id = ?2 AND builtin = 0",
            params![req.business_id, req.id],
        )?;
        if changed == 0 {
            return Err(ApiError::not_found("that template"));
        }
        Result::Ok(Ok { ok: true })
    })
}
