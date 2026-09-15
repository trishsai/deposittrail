//! Chargeback casebook. A deadline is shown only when the imported records state one, and
//! nothing here predicts or promises the outcome of a dispute.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use base64::Engine as _;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::api::types::{
    ChargebackDetail, ChargebackStatus, ChargebackSummary, ChargebacksListReq, EvidenceAttachReq,
    EvidenceDetachReq, EvidenceItem, EvidenceKind, EvidenceSlot, ExportResult, IdReq, ImportSource,
    PacketExportReq, RecordRef, RefKind, SourceRef,
};
use crate::context::Ctx;
use crate::dates::{days_between, iso, short_iso};
use crate::db::restrict_permissions;
use crate::error::{ApiError, ApiResult};
use crate::shared::source_refs;
use crate::support::{self, Biz, Finding, Row};

const DISCLAIMER: &str = "This packet organizes the records you hold for you to submit to the \
processor yourself. It does not promise any outcome: the processor and card issuer decide.";

const MAX_ATTACHMENT: usize = 25 * 1024 * 1024;

const KINDS: [(EvidenceKind, &str, &str); 8] = [
    (EvidenceKind::Order, "order", "Order"),
    (EvidenceKind::Invoice, "invoice", "Invoice"),
    (EvidenceKind::Receipt, "receipt", "Receipt"),
    (EvidenceKind::DeliveryProof, "delivery_proof", "Proof of delivery"),
    (EvidenceKind::CustomerMessage, "customer_message", "Messages with the customer"),
    (EvidenceKind::PaymentRecord, "payment_record", "Payment record"),
    (EvidenceKind::ProcessorNotice, "processor_notice", "Processor's dispute notice"),
    (EvidenceKind::Other, "other", "Other"),
];

fn kind_str(k: EvidenceKind) -> &'static str {
    KINDS.iter().find(|x| x.0 == k).map_or("other", |x| x.1)
}

fn parse_kind(s: &str) -> EvidenceKind {
    KINDS.iter().find(|x| x.1 == s).map_or(EvidenceKind::Other, |x| x.0)
}

/// What a reviewer usually expects, by the dispute's stated reason.
fn required(reason: Option<&str>) -> &'static [EvidenceKind] {
    use EvidenceKind as E;
    let r = reason.unwrap_or_default().to_lowercase().replace('_', " ");
    if r.contains("not received") {
        &[E::Invoice, E::Receipt, E::DeliveryProof, E::ProcessorNotice]
    } else if r.contains("fraud") || r.contains("unrecognized") || r.contains("unrecognised") {
        &[E::Receipt, E::PaymentRecord, E::DeliveryProof, E::ProcessorNotice]
    } else if r.contains("duplicate") {
        &[E::Receipt, E::PaymentRecord, E::ProcessorNotice]
    } else if r.contains("credit") || r.contains("refund") {
        &[E::PaymentRecord, E::CustomerMessage, E::ProcessorNotice]
    } else if r.contains("unacceptable") || r.contains("described") {
        &[E::Invoice, E::Receipt, E::CustomerMessage, E::ProcessorNotice]
    } else {
        &[E::Invoice, E::Receipt, E::ProcessorNotice]
    }
}

struct Case {
    id: i64,
    processor_name: String,
    sale: Option<i64>,
    invoice: Option<i64>,
    external_id: String,
    opened: String,
    due: Option<String>,
    amount: i64,
    fee: i64,
    reason: Option<String>,
    status: ChargebackStatus,
    source_row_id: i64,
}

fn parse_status(s: &str) -> ChargebackStatus {
    match s {
        "needs_response" => ChargebackStatus::NeedsResponse,
        "under_review" => ChargebackStatus::UnderReview,
        "won" => ChargebackStatus::Won,
        "lost" => ChargebackStatus::Lost,
        _ => ChargebackStatus::Unknown,
    }
}

fn cases(conn: &Connection, biz: &Biz, only: Option<i64>) -> ApiResult<Vec<Case>> {
    let rows = conn
        .prepare(
            "SELECT c.id, COALESCE(p.name, 'Processor'), c.sale_id, c.invoice_id,
                    c.external_id, c.opened_on, c.due_on, c.amount_minor, c.fee_minor, c.reason,
                    c.status, c.source_row_id
             FROM chargebacks c LEFT JOIN processors p ON p.id = c.processor_id
             WHERE c.business_id = ?1 AND c.currency = ?2 AND (?3 IS NULL OR c.id = ?3)
             ORDER BY c.opened_on DESC, c.id DESC",
        )?
        .query_map(params![biz.id, biz.currency, only], |r| {
            Ok(Case {
                id: r.get(0)?,
                processor_name: r.get(1)?,
                sale: r.get(2)?,
                invoice: r.get(3)?,
                external_id: r.get(4)?,
                opened: r.get(5)?,
                due: r.get(6)?,
                amount: r.get(7)?,
                fee: r.get(8)?,
                reason: r.get(9)?,
                status: parse_status(&r.get::<_, String>(10)?),
                source_row_id: r.get(11)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// An item of evidence before its sources are resolved.
struct Item {
    kind: EvidenceKind,
    id: Option<i64>,
    title: String,
    record: Option<RecordRef>,
    file: Option<i64>,
    note: Option<String>,
    attached_at: Option<String>,
    source_row_id: Option<i64>,
}

impl Item {
    fn record(kind: EvidenceKind, title: String, record: RecordRef, source: Option<i64>) -> Self {
        Self {
            kind,
            id: None,
            title,
            record: Some(record),
            file: None,
            note: None,
            attached_at: None,
            source_row_id: source,
        }
    }
}

struct Sale {
    id: i64,
    external_id: String,
    order_ref: Option<String>,
    customer: Option<i64>,
    date: String,
    total: i64,
    source_row_id: i64,
}

struct Invoice {
    id: i64,
    number: String,
    source_row_id: i64,
}

fn sale_of(conn: &Connection, id: i64) -> ApiResult<Option<Sale>> {
    Ok(conn
        .query_row(
            "SELECT id, external_id, order_ref, customer_id, sold_date, total_minor,
                    source_row_id
             FROM sales WHERE id = ?1",
            [id],
            |r| {
                Ok(Sale {
                    id: r.get(0)?,
                    external_id: r.get(1)?,
                    order_ref: r.get(2)?,
                    customer: r.get(3)?,
                    date: r.get(4)?,
                    total: r.get(5)?,
                    source_row_id: r.get(6)?,
                })
            },
        )
        .optional()?)
}

/// The invoice the dispute names, the one the sale's order reference names, or the only one
/// for that customer and amount.
fn invoice_of(
    conn: &Connection,
    biz: &Biz,
    case: &Case,
    sale: Option<&Sale>,
) -> ApiResult<Option<Invoice>> {
    let order = sale.and_then(|s| s.order_ref.as_deref());
    let customer = sale.and_then(|s| s.customer);
    let found: Vec<Invoice> = conn
        .prepare(
            "SELECT id, number, source_row_id FROM customer_invoices
             WHERE business_id = ?1 AND (id = ?2 OR (?2 IS NULL AND (number = ?3
                    OR (customer_id = ?4 AND amount_minor = ?5))))
             ORDER BY number <> ?3, id",
        )?
        .query_map(params![biz.id, case.invoice, order, customer, case.amount], |r| {
            Ok(Invoice { id: r.get(0)?, number: r.get(1)?, source_row_id: r.get(2)? })
        })?
        .collect::<Result<_, _>>()?;
    let exact = found.first().is_some_and(|i| Some(i.number.as_str()) == order);
    Ok((case.invoice.is_some() || exact || found.len() == 1)
        .then(|| found.into_iter().next())
        .flatten())
}

/// Imported PDFs whose name says what they are and mentions this dispute, sale or invoice.
fn document_items(conn: &Connection, biz: &Biz, keys: &[String]) -> ApiResult<Vec<Item>> {
    let files: Vec<(i64, String)> = conn
        .prepare(
            "SELECT id, name FROM source_files WHERE business_id = ?1
               AND (media_type = 'application/pdf' OR media_type LIKE 'image/%') ORDER BY name, id",
        )?
        .query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let words = |s: &str| support::words(s).concat();
    let keys: Vec<String> = keys.iter().map(|k| words(k)).filter(|k| k.len() >= 4).collect();
    Ok(files
        .into_iter()
        .filter_map(|(id, name)| {
            let flat = words(&name);
            if !keys.iter().any(|k| flat.contains(k)) {
                return None;
            }
            let kind = [
                ("DELIVERY", EvidenceKind::DeliveryProof),
                ("RECEIPT", EvidenceKind::Receipt),
                ("INVOICE", EvidenceKind::Invoice),
                ("NOTICE", EvidenceKind::ProcessorNotice),
                ("ORDER", EvidenceKind::Order),
                ("MESSAGE", EvidenceKind::CustomerMessage),
            ]
            .iter()
            .find(|(word, _)| flat.contains(word))?
            .1;
            Some(Item {
                kind,
                id: None,
                title: name,
                record: Some(RecordRef { kind: RefKind::SourceFile, id }),
                file: Some(id),
                note: None,
                attached_at: None,
                source_row_id: None,
            })
        })
        .collect())
}

/// Evidence found in the imported records, then whatever the owner attached.
fn items(conn: &Connection, biz: &Biz, case: &Case) -> ApiResult<Vec<Item>> {
    let sale = match case.sale {
        Some(id) => sale_of(conn, id)?,
        None => None,
    };
    let mut out = vec![Item::record(
        EvidenceKind::ProcessorNotice,
        format!("{} dispute record", case.processor_name),
        RecordRef { kind: RefKind::Chargeback, id: case.id },
        Some(case.source_row_id),
    )];
    let mut keys = vec![case.external_id.clone()];
    if let Some(s) = &sale {
        let record = RecordRef { kind: RefKind::Sale, id: s.id };
        let total = biz.show(s.total);
        out.push(Item::record(
            EvidenceKind::Order,
            match &s.order_ref {
                Some(order) => format!("Sale {order} on {}", short_iso(&s.date, biz.as_of)),
                None => format!("Sale of {total} on {}", short_iso(&s.date, biz.as_of)),
            },
            record,
            Some(s.source_row_id),
        ));
        out.push(Item::record(
            EvidenceKind::Receipt,
            format!("Processor's sale record: {total} on {}", short_iso(&s.date, biz.as_of)),
            record,
            Some(s.source_row_id),
        ));
        keys.push(s.external_id.clone());
        keys.extend(s.order_ref.clone());
        let entry: Option<(i64, i64)> = conn
            .query_row(
                "SELECT id, source_row_id FROM processor_balance_entries
                 WHERE business_id = ?1 AND sale_id = ?2 AND entry_type = 'charge'
                 ORDER BY id LIMIT 1",
                [biz.id, s.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((id, source)) = entry {
            out.push(Item::record(
                EvidenceKind::PaymentRecord,
                format!("Card charge of {total}"),
                RecordRef { kind: RefKind::BalanceEntry, id },
                Some(source),
            ));
        }
    }
    if let Some(i) = invoice_of(conn, biz, case, sale.as_ref())? {
        out.push(Item::record(
            EvidenceKind::Invoice,
            format!("Invoice {}", i.number),
            RecordRef { kind: RefKind::Invoice, id: i.id },
            Some(i.source_row_id),
        ));
        keys.push(i.number);
    }
    out.extend(document_items(conn, biz, &keys)?);
    let attached: Vec<Item> = conn
        .prepare(
            "SELECT id, kind, title, record_kind, record_id, source_file_id, note, attached_at
             FROM chargeback_evidence WHERE business_id = ?1 AND chargeback_id = ?2
             ORDER BY id",
        )?
        .query_map([biz.id, case.id], |r| {
            let record_kind: Option<String> = r.get(3)?;
            let record_id: Option<i64> = r.get(4)?;
            Ok(Item {
                kind: parse_kind(&r.get::<_, String>(1)?),
                id: Some(r.get(0)?),
                title: r.get(2)?,
                record: record_kind
                    .and_then(|k| serde_json::from_value(serde_json::Value::String(k)).ok())
                    .zip(record_id)
                    .map(|(kind, id)| RecordRef { kind, id }),
                file: r.get(5)?,
                note: r.get(6)?,
                attached_at: r.get(7)?,
                source_row_id: None,
            })
        })?
        .collect::<Result<_, _>>()?;
    // A file the owner attached is listed once, as their attachment.
    out.retain(|i| i.file.is_none() || !attached.iter().any(|a| a.file == i.file));
    out.extend(attached);
    Ok(out)
}

fn summarise(biz: &Biz, case: &Case, items: &[Item]) -> ApiResult<ChargebackSummary> {
    let need = required(case.reason.as_deref());
    let present = need.iter().filter(|k| items.iter().any(|i| i.kind == **k)).count();
    let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
    let days_left =
        case.due.as_deref().map(support::date_of).transpose()?.map(|d| days_between(biz.as_of, d));
    Ok(ChargebackSummary {
        r#ref: RecordRef { kind: RefKind::Chargeback, id: case.id },
        processor_name: case.processor_name.clone(),
        amount: biz.money(case.amount),
        fee: biz.money(case.fee),
        opened_on: case.opened.clone(),
        due_on: case.due.clone(),
        days_left,
        reason: case.reason.clone(),
        status: case.status,
        evidence_present: count(present),
        evidence_required: count(need.len()),
        completion_ppm: support::ppm(count(present), count(need.len())).unwrap_or(0),
    })
}

/// Op `chargebacks_list`. Disputes with deadline and evidence completion.
pub fn list(ctx: &Ctx, req: ChargebacksListReq) -> ApiResult<Vec<ChargebackSummary>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let mut out = Vec::new();
        for case in cases(c, &biz, None)? {
            if req.status.is_some_and(|s| s != case.status) {
                continue;
            }
            out.push(summarise(&biz, &case, &items(c, &biz, &case)?)?);
        }
        // Cases still to answer come first, nearest deadline first.
        out.sort_by_key(|s| {
            (
                s.status != ChargebackStatus::NeedsResponse,
                s.due_on.clone().unwrap_or_else(|| "9999".into()),
            )
        });
        Ok(out)
    })
}

fn one(conn: &Connection, biz: &Biz, id: i64) -> ApiResult<Case> {
    cases(conn, biz, Some(id))?.pop().ok_or_else(|| ApiError::not_found("that dispute"))
}

fn file_sources(conn: &Connection, file: i64) -> ApiResult<Vec<SourceRef>> {
    Ok(conn
        .prepare(
            "SELECT source_row_id, file_id, file_name, row_number, page FROM v_sources
             WHERE file_id = ?1 ORDER BY row_number LIMIT 1",
        )?
        .query_map([file], |r| {
            Ok(SourceRef {
                source_row_id: r.get(0)?,
                file_id: r.get(1)?,
                file_name: r.get(2)?,
                row_number: r.get(3)?,
                page: r.get(4)?,
                region: None,
            })
        })?
        .collect::<Result<_, _>>()?)
}

fn detail_of(conn: &Connection, biz: &Biz, id: i64) -> ApiResult<ChargebackDetail> {
    let case = one(conn, biz, id)?;
    let items = items(conn, biz, &case)?;
    let summary = summarise(biz, &case, &items)?;
    let ids: Vec<i64> = items.iter().filter_map(|i| i.source_row_id).collect();
    let sources = source_refs(conn, &ids)?;
    let need = required(case.reason.as_deref());
    let mut checklist = Vec::new();
    for (kind, _, label) in KINDS {
        let mine: Vec<&Item> = items.iter().filter(|i| i.kind == kind).collect();
        let needed = need.contains(&kind);
        if kind == EvidenceKind::Other && mine.is_empty() {
            continue;
        }
        let mut list = Vec::with_capacity(mine.len());
        for i in &mine {
            let source = match (i.source_row_id, i.file) {
                (Some(row), _) => sources.get(&row).cloned().into_iter().collect(),
                (None, Some(file)) => file_sources(conn, file)?,
                _ => Vec::new(),
            };
            list.push(EvidenceItem {
                id: i.id,
                title: i.title.clone(),
                r#ref: i.record,
                file_id: i.file,
                note: i.note.clone(),
                attached_at: i.attached_at.clone(),
                sources: source,
            });
        }
        checklist.push(EvidenceSlot {
            kind,
            label: label.into(),
            required: needed,
            present: !list.is_empty(),
            items: list,
        });
    }
    // Required items first, missing ones at the top.
    checklist.sort_by_key(|s| (!s.required, s.present));

    let mut related = Vec::new();
    let mut push = |kind, id, date, text: String, amount, source| {
        related.push(Row::new(kind, id, date, text, amount).source(source));
    };
    if let Some(s) = case.sale.map(|s| sale_of(conn, s)).transpose()?.flatten() {
        push(
            RefKind::Sale,
            s.id,
            Some(s.date),
            format!("Sale {}", s.external_id),
            s.total,
            s.source_row_id,
        );
    }
    push(
        RefKind::Chargeback,
        case.id,
        Some(case.opened.clone()),
        "Disputed amount".into(),
        -case.amount,
        case.source_row_id,
    );
    if case.fee != 0 {
        push(
            RefKind::Chargeback,
            case.id,
            Some(case.opened.clone()),
            "Dispute fee".into(),
            -case.fee,
            case.source_row_id,
        );
    }
    let notice = source_refs(conn, &[case.source_row_id])?.into_values().collect();
    Ok(ChargebackDetail {
        summary,
        checklist,
        related: support::evidence(conn, biz, &related)?,
        sources: notice,
        disclaimer: DISCLAIMER.into(),
    })
}

/// Op `chargeback_get`. Evidence checklist and related records.
pub fn get(ctx: &Ctx, req: IdReq) -> ApiResult<ChargebackDetail> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        detail_of(c, &biz, req.id)
    })
}

fn media_type(name: &str) -> &'static str {
    let ext =
        Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "heic" => "image/heic",
        "txt" => "text/plain",
        "eml" => "message/rfc822",
        _ => "application/octet-stream",
    }
}

/// A file name safe to create anywhere: no separators, no leading dot.
fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .map(|c| if c.is_alphanumeric() || " .-_()".contains(c) { c } else { '_' })
        .take(120)
        .collect();
    let clean = clean.trim_start_matches(['.', ' ']).to_string();
    if clean.is_empty() { "attachment".into() } else { clean }
}

fn read_source(source: &ImportSource) -> ApiResult<(String, Vec<u8>)> {
    let too_big = || ApiError::invalid("that file is over 25 MB; attach a smaller one");
    let (name, bytes) = match source {
        ImportSource::Path { path } => {
            let path = Path::new(path);
            let meta = std::fs::metadata(path)
                .map_err(|_| ApiError::invalid("that file could not be opened"))?;
            if !meta.is_file() {
                return Err(ApiError::invalid("choose a file, not a folder"));
            }
            if meta.len() > MAX_ATTACHMENT as u64 {
                return Err(too_big());
            }
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            (name.unwrap_or_default(), std::fs::read(path)?)
        }
        ImportSource::Bytes { name, data_base64 } => (
            name.clone(),
            base64::engine::general_purpose::STANDARD
                .decode(data_base64)
                .map_err(|_| ApiError::invalid("that file arrived damaged; try again"))?,
        ),
    };
    if bytes.len() > MAX_ATTACHMENT {
        return Err(too_big());
    }
    Ok((safe_name(&name), bytes))
}

/// Keep a copy of an attached file under `files/` and return its `source_files` id.
fn store_file(ctx: &Ctx, business_id: i64, source: &ImportSource) -> ApiResult<i64> {
    let (name, bytes) = read_source(source)?;
    let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    let existing: Option<i64> = ctx.db.read(|c| {
        Ok(c.query_row(
            "SELECT id FROM source_files WHERE business_id = ?1 AND sha256 = ?2",
            params![business_id, sha],
            |r| r.get(0),
        )
        .optional()?)
    })?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let stored = format!("files/evidence-{business_id}-{sha}");
    let path = ctx.data_dir.join(&stored);
    std::fs::write(&path, &bytes)?;
    restrict_permissions(&path)?;
    ctx.db.write(|tx| {
        tx.execute(
            "INSERT INTO source_files (business_id, name, sha256, size_bytes, media_type,
                 detected_source, stored_path, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'evidence', ?6, ?7)",
            params![
                business_id,
                name,
                sha,
                i64::try_from(bytes.len()).unwrap_or(i64::MAX),
                media_type(&name),
                stored,
                crate::dates::now_utc()
            ],
        )?;
        Ok(tx.last_insert_rowid())
    })
}

/// The table holding records of a kind that can be attached.
fn table_of(kind: RefKind) -> Option<&'static str> {
    Some(match kind {
        RefKind::Sale => "sales",
        RefKind::Invoice => "customer_invoices",
        RefKind::CustomerPayment => "customer_payments",
        RefKind::BankTransaction => "bank_transactions",
        RefKind::BalanceEntry => "processor_balance_entries",
        RefKind::Payout => "payouts",
        RefKind::Refund => "refunds",
        RefKind::SourceFile => "source_files",
        _ => return None,
    })
}

/// Op `chargeback_evidence_attach`. Attach a record or file as evidence.
pub fn evidence_attach(ctx: &Ctx, req: EvidenceAttachReq) -> ApiResult<ChargebackDetail> {
    let title = req.title.trim().to_string();
    if title.is_empty() || title.len() > 200 {
        return Err(ApiError::invalid("give the evidence a short title"));
    }
    if req.r#ref.is_some() == req.source.is_some() {
        return Err(ApiError::invalid("attach either a record or a file"));
    }
    // Check the case before writing any file.
    ctx.db.read(|c| support::require(c, "chargebacks", req.business_id, req.chargeback_id))?;
    let file = req.source.as_ref().map(|s| store_file(ctx, req.business_id, s)).transpose()?;
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        if let Some(r) = req.r#ref {
            let table = table_of(r.kind)
                .ok_or_else(|| ApiError::invalid("that kind of record cannot be attached"))?;
            support::require(tx, table, biz.id, r.id)?;
        }
        let record_kind = req
            .r#ref
            .map(|r| serde_json::to_value(r.kind))
            .transpose()?
            .and_then(|v| v.as_str().map(str::to_string));
        let file =
            file.or_else(|| req.r#ref.filter(|r| r.kind == RefKind::SourceFile).map(|r| r.id));
        tx.execute(
            "INSERT INTO chargeback_evidence (business_id, chargeback_id, kind, title,
                 record_kind, record_id, source_file_id, note, attached_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                biz.id,
                req.chargeback_id,
                kind_str(req.kind),
                title,
                record_kind,
                req.r#ref.map(|r| r.id),
                file,
                req.note,
                crate::dates::now_utc()
            ],
        )?;
        let id = tx.last_insert_rowid();
        support::audit(
            tx,
            biz.id,
            "chargeback.evidence_attach",
            ("chargeback", req.chargeback_id),
            json!({ "evidence_id": id }),
        )?;
        detail_of(tx, &biz, req.chargeback_id)
    })
}

/// Op `chargeback_evidence_detach`. Remove attached evidence. The stored copy of the file is
/// kept, so detaching can be undone by attaching it again.
pub fn evidence_detach(ctx: &Ctx, req: EvidenceDetachReq) -> ApiResult<ChargebackDetail> {
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        let chargeback: i64 = tx
            .query_row(
                "SELECT chargeback_id FROM chargeback_evidence
                 WHERE business_id = ?1 AND id = ?2",
                [biz.id, req.evidence_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that evidence"))?;
        tx.execute("DELETE FROM chargeback_evidence WHERE id = ?1", [req.evidence_id])?;
        support::audit(
            tx,
            biz.id,
            "chargeback.evidence_detach",
            ("chargeback", chargeback),
            json!({ "evidence_id": req.evidence_id }),
        )?;
        detail_of(tx, &biz, chargeback)
    })
}

/// The original rows behind a record, as readable lines.
fn raw_rows(conn: &Connection, ids: &[i64]) -> ApiResult<BTreeMap<i64, String>> {
    let mut stmt = conn.prepare("SELECT raw_json FROM source_rows WHERE id = ?1")?;
    let mut out = BTreeMap::new();
    for &id in ids {
        let raw: Option<String> = stmt.query_row([id], |r| r.get(0)).optional()?;
        let Some(raw) = raw else { continue };
        let value: serde_json::Value = serde_json::from_str(&raw)?;
        let plain =
            |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
        let text = match &value {
            serde_json::Value::Object(map) => {
                map.iter().map(|(k, v)| format!("{k}: {}", plain(v))).collect::<Vec<_>>().join("; ")
            }
            serde_json::Value::Array(list) => list.iter().map(plain).collect::<Vec<_>>().join("; "),
            other => plain(other),
        };
        out.insert(id, text);
    }
    Ok(out)
}

struct Packet {
    index: String,
    list_csv: String,
    /// Name inside the packet, and the stored original.
    files: Vec<(String, String)>,
    count: i64,
    stem: String,
}

fn packet(conn: &Connection, req: &PacketExportReq) -> ApiResult<Packet> {
    let biz = Biz::load(conn, req.business_id)?;
    let case = one(conn, &biz, req.chargeback_id)?;
    let detail = detail_of(conn, &biz, case.id)?;
    let e = support::escape;
    let mut files: Vec<(String, String)> = Vec::new();
    let mut names: BTreeMap<i64, String> = BTreeMap::new();
    let mut list = vec![
        ["Evidence", "Needed", "Included", "Where it comes from", "File"]
            .map(str::to_string)
            .to_vec(),
    ];
    let mut sections = String::new();
    let mut count = 0_i64;
    for slot in &detail.checklist {
        let needed = if slot.required { "expected" } else { "optional" };
        sections.push_str(&format!("<h2>{}</h2>", e(&slot.label)));
        if slot.items.is_empty() {
            sections.push_str(if slot.required {
                "<p><strong>Missing.</strong> Nothing on file.</p>"
            } else {
                "<p class=\"muted\">Nothing on file.</p>"
            });
            list.push(vec![
                slot.label.clone(),
                needed.into(),
                "no".into(),
                String::new(),
                String::new(),
            ]);
            continue;
        }
        for item in &slot.items {
            count += 1;
            let mut link = String::new();
            if let Some(file) = item.file_id {
                if let Some(existing) = names.get(&file) {
                    link = existing.clone();
                } else {
                    let found: Option<(String, Option<String>)> = conn
                        .query_row(
                            "SELECT name, stored_path FROM source_files
                             WHERE business_id = ?1 AND id = ?2",
                            [biz.id, file],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?;
                    if let Some((name, Some(stored))) = found {
                        link = format!("evidence/{:02}-{}", files.len() + 1, safe_name(&name));
                        files.push((link.clone(), stored));
                        names.insert(file, link.clone());
                    }
                }
            }
            sections.push_str(&format!("<p><strong>{}</strong>", e(&item.title)));
            if !link.is_empty() {
                let href: String = link.replace('%', "%25").replace(' ', "%20").replace('#', "%23");
                sections.push_str(&format!(" · <a href=\"{}\">{}</a>", e(&href), e(&link)));
            } else if item.file_id.is_some() {
                sections.push_str(" · the file is no longer stored; attach it again");
            }
            sections.push_str("</p>");
            if let Some(note) = &item.note {
                sections.push_str(&format!("<p>{}</p>", e(note)));
            }
            let ids: Vec<i64> = item.sources.iter().map(|s| s.source_row_id).collect();
            let raw = raw_rows(conn, &ids)?;
            let mut origin = Vec::new();
            for s in &item.sources {
                let at = format!("{}, row {}", s.file_name, s.row_number);
                sections.push_str(&format!("<p class=\"muted\">From {}", e(&at)));
                if let Some(text) = raw.get(&s.source_row_id) {
                    sections.push_str(&format!(": {}", e(text)));
                }
                sections.push_str("</p>");
                origin.push(at);
            }
            list.push(vec![
                format!("{}: {}", slot.label, item.title),
                needed.into(),
                "yes".into(),
                origin.join("; "),
                link,
            ]);
        }
    }

    let s = &detail.summary;
    let facts = vec![
        vec!["Business".into(), biz.name.clone()],
        vec!["Processor".into(), case.processor_name.clone()],
        vec!["Dispute reference".into(), case.external_id.clone()],
        vec!["Reason given".into(), case.reason.clone().unwrap_or_else(|| "not stated".into())],
        vec!["Disputed amount".into(), biz.show(case.amount)],
        vec!["Dispute fee".into(), biz.show(case.fee)],
        vec!["Opened".into(), case.opened.clone()],
        vec![
            "Evidence due".into(),
            case.due.clone().unwrap_or_else(|| "no date in the imported records".into()),
        ],
    ];
    let missing: Vec<&str> = detail
        .checklist
        .iter()
        .filter(|c| c.required && !c.present)
        .map(|c| c.label.as_str())
        .collect();
    let mut body = format!(
        "<h1>Dispute evidence</h1><p class=\"muted\">Prepared from records as of {}.</p>",
        iso(biz.as_of)
    );
    body.push_str(&support::html_table(&["Detail", "Value"], &[], &facts));
    body.push_str(&format!(
        "<p>{} of {} expected items are included.{}</p>",
        s.evidence_present,
        s.evidence_required,
        if missing.is_empty() {
            String::new()
        } else {
            format!(" Missing: {}.", e(&missing.join(", ")))
        }
    ));
    body.push_str(&format!("<div class=\"note\">{}</div>", e(DISCLAIMER)));
    body.push_str(&sections);

    let list_csv = list
        .iter()
        .map(|row| row.iter().map(|c| support::csv_cell(c)).collect::<Vec<_>>().join(",") + "\r\n")
        .collect();
    let reference: String = safe_name(&case.external_id).replace(' ', "-");
    Ok(Packet {
        index: support::html_document("Dispute evidence", &body),
        list_csv,
        files,
        count,
        stem: format!("dispute-{reference}"),
    })
}

fn write_zip(ctx: &Ctx, path: &Path, p: &Packet) -> ApiResult<()> {
    let bad = |e: zip::result::ZipError| ApiError::internal(format!("zip error: {e}"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in
        [("index.html", p.index.as_bytes()), ("evidence-list.csv", p.list_csv.as_bytes())]
    {
        zip.start_file(name, options).map_err(bad)?;
        zip.write_all(bytes)?;
    }
    for (name, stored) in &p.files {
        zip.start_file(name.as_str(), options).map_err(bad)?;
        zip.write_all(&std::fs::read(ctx.data_dir.join(stored))?)?;
    }
    zip.finish().map_err(bad)?;
    Ok(())
}

fn write_folder(ctx: &Ctx, dir: &Path, p: &Packet) -> ApiResult<u64> {
    std::fs::create_dir_all(dir.join("evidence"))?;
    std::fs::write(dir.join("index.html"), &p.index)?;
    std::fs::write(dir.join("evidence-list.csv"), &p.list_csv)?;
    let mut bytes = (p.index.len() + p.list_csv.len()) as u64;
    for (name, stored) in &p.files {
        bytes += std::fs::copy(ctx.data_dir.join(stored), dir.join(name))?;
    }
    Ok(bytes)
}

/// Op `chargeback_packet_export`. Organised evidence packet for manual submission: a zip, or
/// a folder when the chosen path does not end in `.zip`.
pub fn packet_export(ctx: &Ctx, req: PacketExportReq) -> ApiResult<ExportResult> {
    let p = ctx.db.read(|c| packet(c, &req))?;
    let path = support::export_path(ctx, req.dest_path.as_deref(), &format!("{}.zip", p.stem))?;
    let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let bytes = if is_zip {
        write_zip(ctx, &path, &p)?;
        std::fs::metadata(&path)?.len()
    } else {
        write_folder(ctx, &path, &p)?
    };
    ctx.db.write(|tx| {
        support::audit(
            tx,
            req.business_id,
            "chargeback.packet_export",
            ("chargeback", req.chargeback_id),
            json!({ "items": p.count }),
        )
    })?;
    Ok(support::export_result(&path, i64::try_from(bytes).unwrap_or(i64::MAX), Some(p.count)))
}

/// Disputes still to answer whose stated deadline has not passed.
pub fn findings(conn: &Connection, business_id: i64) -> ApiResult<Vec<Finding>> {
    let biz = Biz::load(conn, business_id)?;
    let mut out = Vec::new();
    for case in cases(conn, &biz, None)? {
        if case.status != ChargebackStatus::NeedsResponse {
            continue;
        }
        let s = summarise(&biz, &case, &items(conn, &biz, &case)?)?;
        let Some(due) = s.due_on.clone().filter(|_| s.days_left.is_some_and(|d| d >= 0)) else {
            continue;
        };
        out.push(Finding {
            kind: "dispute_deadline",
            fingerprint: format!("dispute_deadline:{}", case.id),
            title: format!(
                "{} dispute evidence due {}",
                case.processor_name,
                short_iso(&due, biz.as_of)
            ),
            summary: format!(
                "{} disputed. {} of {} expected items are on file.",
                biz.show(case.amount),
                s.evidence_present,
                s.evidence_required
            ),
            subject_kind: RefKind::Chargeback,
            subject_id: case.id,
            category_id: None,
            cash_impact_minor: Some(case.amount.saturating_add(case.fee)),
            due_on: Some(due),
        });
    }
    Ok(out)
}
