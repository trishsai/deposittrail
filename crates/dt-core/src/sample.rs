//! The fictional sample business: generate files, then import them through the normal path.
//!
//! Owner: package B. Deliberately thin: every record comes from the same import operations an
//! owner uses. Only the business, its locations, accounts and processors are created directly,
//! because no operation creates those on their own.

use std::path::Path;

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::api::types::{
    BusinessCreateReq, BusinessIdReq, ColumnAssignment, ImportInspectReq, ImportPlanReq,
    ImportSource, ImportSummary, Inspection, JobRef, LoadSampleReq, LoadSampleResult, NumberStyle,
    ParseOptions, PdfConfirmReq, PdfField, RecordRef, RefKind, SourceKind, TourScenario,
};
use crate::context::Ctx;
use crate::dates::DateOrder;
use crate::error::{ApiError, ApiResult};
use crate::jobs::JobHandle;

/// Seed used when `load_sample` gets none.
pub use dt_sample::DEFAULT_SEED;

/// Harborline column and the import field it fills, as an owner would pair them.
const HARBOR_COLUMNS: [(&str, &str); 9] = [
    ("TXN DT", "date"),
    ("AUTH CD", "transaction_id"),
    ("BATCH NO", "batch_id"),
    ("TXN AMT", "gross"),
    ("DISC AMT", "fee"),
    ("ITEM FEE", "fixed_fee"),
    ("NET AMT", "net"),
    ("SETTLE DT", "payout_date"),
    ("CARD TYPE", "card_brand"),
];

/// Op `load_sample`. Job: generate the sample files and import them. Result: LoadSampleResult.
pub fn load(ctx: &Ctx, req: LoadSampleReq) -> ApiResult<JobRef> {
    let seed = req.seed.unwrap_or(DEFAULT_SEED);
    let job_id = ctx.jobs.spawn(ctx, None, "load_sample", move |ctx, job| {
        Ok(serde_json::to_value(run(ctx, job, seed)?)?)
    })?;
    Ok(JobRef { job_id })
}

struct Setup {
    business_id: i64,
    /// True when an earlier load left the business behind; files already in are skipped.
    resumed: bool,
}

fn setup(ctx: &Ctx) -> ApiResult<Setup> {
    ctx.db.write(|tx| {
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM businesses WHERE is_sample = 1 AND name = ?1",
                [dt_sample::BUSINESS_NAME],
                |r| r.get(0),
            )
            .optional()?;
        let resumed = existing.is_some();
        let business_id = match existing {
            Some(id) => id,
            None => {
                crate::business::insert(
                    tx,
                    &BusinessCreateReq {
                        name: dt_sample::BUSINESS_NAME.into(),
                        currency: "USD".into(),
                        timezone: "America/Los_Angeles".into(),
                        as_of_date: Some(dt_sample::AS_OF.into()),
                    },
                    true,
                )?
                .id
            }
        };
        for name in ["Juniper Street", "Dockside Kiosk"] {
            tx.execute(
                "INSERT OR IGNORE INTO locations (business_id, name) VALUES (?1, ?2)",
                params![business_id, name],
            )?;
        }
        for (name, kind, last4) in [
            (dt_sample::CHECKING, "checking", "4417"),
            (dt_sample::SAVINGS, "savings", "9082"),
            (dt_sample::CARD, "credit_card", "3306"),
        ] {
            tx.execute(
                "INSERT OR IGNORE INTO accounts (business_id, kind, name, institution, last4, currency)
                 VALUES (?1, ?2, ?3, 'First Cedar Bank', ?4, 'USD')",
                params![business_id, kind, name, last4],
            )?;
        }
        for (key, name, lag) in [
            ("square", "Square", 1),
            ("stripe", "Stripe", 2),
            ("harborline", "Harborline Merchant Services", 1),
        ] {
            tx.execute(
                "INSERT OR IGNORE INTO processors (business_id, key, name, account_id, payout_lag_days)
                 VALUES (?1, ?2, ?3,
                     (SELECT id FROM accounts WHERE business_id = ?1 AND kind = 'checking'), ?4)",
                params![business_id, key, name, lag],
            )?;
        }
        Ok(Setup { business_id, resumed })
    })
}

fn id_of(ctx: &Ctx, sql: &str, business_id: i64, value: &str) -> ApiResult<Option<i64>> {
    ctx.db.read(|c| Ok(c.query_row(sql, params![business_id, value], |r| r.get(0)).optional()?))
}

fn options(ctx: &Ctx, business_id: i64, file: &dt_sample::SampleFile) -> ApiResult<ParseOptions> {
    let mut o = ParseOptions::default();
    if let Some(name) = &file.account_name {
        o.account_id = id_of(
            ctx,
            "SELECT id FROM accounts WHERE business_id = ?1 AND name = ?2",
            business_id,
            name,
        )?;
    }
    if let Some(key) = &file.processor_key {
        o.processor_id = id_of(
            ctx,
            "SELECT id FROM processors WHERE business_id = ?1 AND key = ?2",
            business_id,
            key,
        )?;
    }
    // The savings export is day first with a decimal comma; an owner says so when asked.
    if file.account_name.as_deref() == Some(dt_sample::SAVINGS) {
        o.date_order = Some(DateOrder::Dmy);
        o.number_style = Some(NumberStyle::CommaDecimal);
    } else {
        // Every other export is from a company in the United States.
        o.date_order = Some(DateOrder::Mdy);
    }
    Ok(o)
}

fn inspect(ctx: &Ctx, business_id: i64, path: &Path) -> ApiResult<Inspection> {
    let source = ImportSource::Path { path: path.display().to_string() };
    crate::ingest::inspect(
        ctx,
        ImportInspectReq { business_id, source, source_kind: None, options: None },
    )
}

fn harbor_mapping() -> Vec<ColumnAssignment> {
    HARBOR_COLUMNS
        .iter()
        .map(|(column, field)| ColumnAssignment {
            field: (*field).into(),
            column: Some((*column).into()),
        })
        .collect()
}

/// The unfamiliar layout: map the columns once, save that as a template, then let the template
/// do the mapping for every later month.
fn import_harbor(ctx: &Ctx, business_id: i64, path: &Path, chosen: ParseOptions) -> ApiResult<()> {
    let found = inspect(ctx, business_id, path)?;
    let first = found.template_id.is_none();
    let mapping = if first {
        harbor_mapping()
    } else {
        found
            .mapping
            .iter()
            .map(|f| ColumnAssignment { field: f.field.clone(), column: f.column.clone() })
            .collect()
    };
    let mut options = found.options;
    options.processor_id = chosen.processor_id;
    options.date_order = chosen.date_order;
    crate::ingest::commit_deferred(
        ctx,
        ImportPlanReq {
            business_id,
            inspection_id: found.inspection_id,
            source_kind: SourceKind::Generic,
            mapping,
            options,
            limit: None,
            save_template_name: first.then(|| dt_sample::HARBOR_TEMPLATE.to_string()),
        },
    )
}

/// An owner looks at each value read from a document and accepts it.
fn confirm_fields(ctx: &Ctx, business_id: i64, file_id: i64) -> ApiResult<()> {
    let fields: Vec<PdfField> = serde_json::from_value(crate::api::dispatch(
        ctx,
        "pdf_fields",
        json!({ "business_id": business_id, "file_id": file_id }),
    )?)?;
    for f in fields.iter().filter(|f| f.status == crate::api::types::FieldStatus::Unconfirmed) {
        crate::ingest::pdf::confirm_field_deferred(
            ctx,
            PdfConfirmReq { business_id, field_id: f.id, value: None, reject: None },
        )?;
    }
    Ok(())
}

/// Steps that belong to other packages; skipped while they are not built.
fn optional(result: ApiResult<Value>) -> ApiResult<()> {
    match result {
        Ok(_) | Err(ApiError::NotImplemented(_)) => Ok(()),
        Err(e) => Err(e),
    }
}

/// What an owner types in after importing: the dispute papers, a promise and the agreed rates.
fn owner_entries(
    ctx: &Ctx,
    business_id: i64,
    dir: &Path,
    contract_file: Option<i64>,
) -> ApiResult<()> {
    for (pattern, key) in dt_sample::CATEGORY_RULES {
        let saved: bool = ctx.db.read(|c| {
            Ok(c.query_row(
                "SELECT EXISTS (SELECT 1 FROM category_rules
                 WHERE business_id = ?1 AND pattern = ?2)",
                params![business_id, pattern],
                |r| r.get(0),
            )?)
        })?;
        let category = id_of(
            ctx,
            "SELECT id FROM categories WHERE business_id = ?1 AND key = ?2",
            business_id,
            key,
        )?;
        if let Some(category_id) = category.filter(|_| !saved) {
            optional(crate::api::dispatch(
                ctx,
                "category_rule_save",
                json!({ "business_id": business_id, "rule": { "category_id": category_id,
                    "field": "description", "pattern": pattern, "match_type": "contains",
                    "priority": 100, "enabled": true } }),
            ))?;
        }
    }
    let dispute = id_of(
        ctx,
        "SELECT id FROM chargebacks WHERE business_id = ?1 AND external_id = ?2",
        business_id,
        "dp_1JSB1208",
    )?;
    if let Some(chargeback_id) = dispute {
        for (path, kind, title) in dt_sample::DISPUTE_EVIDENCE {
            let attached = id_of(
                ctx,
                "SELECT id FROM chargeback_evidence WHERE business_id = ?1 AND title = ?2",
                business_id,
                title,
            )?;
            if attached.is_none() {
                optional(crate::api::dispatch(
                    ctx,
                    "chargeback_evidence_attach",
                    json!({ "business_id": business_id, "chargeback_id": chargeback_id,
                        "kind": kind, "title": title,
                        "source": { "kind": "path", "path": dir.join(path).display().to_string() } }),
                ))?;
            }
        }
    }
    let invoice = id_of(
        ctx,
        "SELECT i.id FROM customer_invoices i WHERE i.business_id = ?1 AND i.number = ?2
         AND NOT EXISTS (SELECT 1 FROM promises_to_pay p WHERE p.invoice_id = i.id)",
        business_id,
        "INV-1039",
    )?;
    if let Some(invoice_id) = invoice {
        optional(crate::api::dispatch(
            ctx,
            "promise_record",
            json!({ "business_id": business_id, "invoice_id": invoice_id,
                "promised_on": "2026-12-11", "amount": { "minor": 246_000, "currency": "USD" },
                "note": "Said on the phone that payment would go out on Friday." }),
        ))?;
    }
    let processor = id_of(
        ctx,
        "SELECT id FROM processors WHERE business_id = ?1 AND key = ?2
         AND NOT EXISTS (SELECT 1 FROM processor_contracts c WHERE c.processor_id = processors.id)",
        business_id,
        "harborline",
    )?;
    if let Some(processor_id) = processor {
        let (rate, fixed, monthly) = dt_sample::HARBOR_CONTRACT;
        let usd = |minor: i64| json!({ "minor": minor, "currency": "USD" });
        optional(crate::api::dispatch(
            ctx,
            "fees_contract_set",
            json!({ "business_id": business_id, "contract": {
                "processor_id": processor_id, "label": "Harborline pricing schedule",
                "effective_from": "2025-12-01", "source_file_id": contract_file,
                "rates": [
                    { "fee_kind": "transaction_percent", "rate_ppm": rate },
                    { "fee_kind": "transaction_fixed", "fixed": usd(fixed) },
                    { "fee_kind": "monthly", "monthly": usd(monthly) },
                ] } }),
        ))?;
    }
    Ok(())
}

fn run(ctx: &Ctx, job: &JobHandle, seed: u32) -> ApiResult<LoadSampleResult> {
    let dir = ctx.data_dir.join("sample").join(seed.to_string());
    job.progress(0, None, "Writing the sample files")?;
    let manifest =
        dt_sample::generate(seed, &dir).map_err(|e| ApiError::internal(e.to_string()))?;
    let Setup { business_id, resumed } = setup(ctx)?;
    let total = manifest.files.len() as u64;
    let import_all = || -> ApiResult<(i64, Option<i64>)> {
        let mut imported = 0;
        let mut contract_file = None;
        for (n, file) in manifest.files.iter().enumerate() {
            if job.is_canceled() {
                return Err(ApiError::Conflict("loading the sample was stopped".into()));
            }
            job.progress(n as u64, Some(total), &format!("Importing {}", file.path))?;
            let path = dir.join(&file.path);
            if resumed
                && inspect(ctx, business_id, &path)?
                    .duplicate_of
                    .is_some_and(|d| d.batch_id.is_some())
            {
                continue;
            }
            let kind: SourceKind = serde_json::from_value(json!(file.source_kind))?;
            let chosen = options(ctx, business_id, file)?;
            if kind == SourceKind::Generic {
                import_harbor(ctx, business_id, &path, chosen)?;
                imported += 1;
                continue;
            }
            let summary: ImportSummary = match crate::ingest::import_file_deferred(
                ctx,
                business_id,
                &path,
                Some(kind),
                chosen,
            ) {
                Ok(s) => s,
                // The scan needs the operating system's text recognition.
                Err(ApiError::Unavailable(_)) if file.path.ends_with("nd-7790.pdf") => continue,
                Err(e) => return Err(e),
            };
            imported += 1;
            if matches!(kind, SourceKind::PdfInvoice | SourceKind::PdfStatement) {
                confirm_fields(ctx, business_id, summary.file_id)?;
            }
            if kind == SourceKind::PdfContract {
                contract_file = Some(summary.file_id);
            }
        }
        Ok((imported, contract_file))
    };
    // Categories, recurring charges, matching and exceptions run once over everything, also
    // when the load stops part way, so no imported record is left unprocessed.
    let outcome = import_all();
    let processed = crate::pipeline::after_import(ctx, business_id);
    let (imported, contract_file) = outcome?;
    processed?;
    job.progress(total, Some(total), "Matching the records")?;
    owner_entries(ctx, business_id, &dir, contract_file)?;
    crate::pipeline::after_import(ctx, business_id)?;
    Ok(LoadSampleResult { business_id, files_imported: imported })
}

/// The record a scenario's `kind:value` locator names, if it has been imported.
fn locate(ctx: &Ctx, business_id: i64, locator: &str) -> ApiResult<Option<RecordRef>> {
    let Some((what, value)) = locator.split_once(':') else { return Ok(None) };
    let (kind, sql) = match what {
        "payout" => {
            (RefKind::Payout, "SELECT id FROM payouts WHERE business_id = ?1 AND external_id = ?2")
        }
        "invoice" => (
            RefKind::Invoice,
            "SELECT id FROM customer_invoices WHERE business_id = ?1 AND number = ?2",
        ),
        // Bill numbers are typed with a space in one export and a hyphen in the documents.
        "bill" => (
            RefKind::VendorBill,
            "SELECT id FROM vendor_bills WHERE business_id = ?1
             AND replace(number, ' ', '-') = replace(?2, ' ', '-') ORDER BY id LIMIT 1",
        ),
        "credit" => (
            RefKind::VendorCredit,
            "SELECT id FROM vendor_credits WHERE business_id = ?1 AND number = ?2",
        ),
        "processor" => {
            (RefKind::Processor, "SELECT id FROM processors WHERE business_id = ?1 AND key = ?2")
        }
        "recurring" => (
            RefKind::RecurringSeries,
            "SELECT id FROM recurring_series WHERE business_id = ?1
             AND instr(lower(display_name), ?2) > 0 ORDER BY id LIMIT 1",
        ),
        "dispute" => (
            RefKind::Chargeback,
            "SELECT id FROM chargebacks WHERE business_id = ?1 AND external_id = ?2",
        ),
        "bank" => (
            RefKind::BankTransaction,
            "SELECT id FROM bank_transactions WHERE business_id = ?1 AND description_raw = ?2
             ORDER BY posted_on DESC, id DESC LIMIT 1",
        ),
        "file" => (
            RefKind::SourceFile,
            "SELECT id FROM source_files WHERE business_id = ?1 AND name = ?2",
        ),
        _ => return Ok(None),
    };
    Ok(id_of(ctx, sql, business_id, value)?.map(|id| RecordRef { kind, id }))
}

/// Op `sample_tour`. Scenarios to verify, each with where to look.
pub fn tour(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<TourScenario>> {
    let business = ctx.db.read(|c| crate::business::get(c, req.business_id))?;
    if !business.is_sample {
        return Err(ApiError::Unavailable(
            "The tour is for the sample business. Load the sample to use it.".into(),
        ));
    }
    dt_sample::scenarios()
        .into_iter()
        .map(|s| {
            Ok(TourScenario {
                r#ref: match &s.locator {
                    Some(l) => locate(ctx, req.business_id, l)?,
                    None => None,
                },
                section: serde_json::from_value(json!(s.section))?,
                id: s.id,
                title: s.title,
                look_for: s.look_for,
            })
        })
        .collect()
}
