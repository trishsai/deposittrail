//! Helpers shared by the money-out, receivables, fee and dispute modules: findings for the exception queue, evidence rows,
//! paging, ratios, text normalisation and self-contained export documents.

use std::path::{Path, PathBuf};

use jiff::civil::Date;
use rusqlite::{Connection, params};

use crate::api::types::{
    CategoryTag, EvidenceRow, ExportResult, Figure, Money, Period, PeriodKind, PeriodSelector,
    RecordRef, RefKind, RowPage, RowsQueryReq, SortDir, SortKey,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, parse_iso};
use crate::error::{ApiError, ApiResult};
use crate::shared::{decode_cursor, encode_cursor, page_limit, resolve_period, source_refs};

/// Something the exception queue should raise. Plain data: `exceptions` decides severity,
/// score and what to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: &'static str,
    /// Stable across regeneration, so owner state survives.
    pub fingerprint: String,
    pub title: String,
    pub summary: String,
    pub subject_kind: RefKind,
    pub subject_id: i64,
    pub category_id: Option<i64>,
    pub cash_impact_minor: Option<i64>,
    /// Only ever a date that is in the imported records.
    pub due_on: Option<String>,
}

/// Every finding those modules know about. `exceptions::regenerate` needs only this call.
pub fn findings(conn: &Connection, business_id: i64) -> ApiResult<Vec<Finding>> {
    let mut out = crate::payables::findings(conn, business_id)?;
    out.extend(crate::fees::findings(conn, business_id)?);
    out.extend(crate::recurring::findings(conn, business_id)?);
    out.extend(crate::receivables::findings(conn, business_id)?);
    out.extend(crate::chargebacks::findings(conn, business_id)?);
    Ok(out)
}

/// The business's currency and "today".
pub(crate) struct Biz {
    pub id: i64,
    pub name: String,
    pub currency: String,
    pub as_of: Date,
}

impl Biz {
    pub fn load(conn: &Connection, id: i64) -> ApiResult<Self> {
        let b = crate::business::get(conn, id)?;
        let as_of = crate::business::as_of(conn, id)?;
        Ok(Self { id, name: b.name, currency: b.currency, as_of })
    }

    pub fn money(&self, minor: i64) -> Money {
        Money::new(minor, self.currency.clone())
    }

    pub fn show(&self, minor: i64) -> String {
        self.money(minor).to_string()
    }
}

/// `num / den` rounded half away from zero. `None` when `den` is zero or the result overflows.
pub(crate) fn div_round(num: i128, den: i128) -> Option<i64> {
    if den == 0 {
        return None;
    }
    let (n, d) = (num.unsigned_abs(), den.unsigned_abs());
    let q = (n + d / 2) / d;
    let q = i64::try_from(q).ok()?;
    Some(if (num < 0) != (den < 0) { -q } else { q })
}

/// `part / whole` in parts per million.
pub(crate) fn ppm(part: i64, whole: i64) -> Option<i64> {
    div_round(i128::from(part) * 1_000_000, i128::from(whole))
}

/// Parts per million as a percentage with two decimals, e.g. `2.95%`.
pub(crate) fn pct(value_ppm: i64) -> String {
    let hundredths = div_round(i128::from(value_ppm), 100).unwrap_or(0);
    let sign = if hundredths < 0 { "-" } else { "" };
    let a = hundredths.unsigned_abs();
    format!("{sign}{}.{:02}%", a / 100, a % 100)
}

/// Median of a non-empty list; an even count averages the middle pair.
pub(crate) fn median(values: &[i64]) -> Option<i64> {
    let mut v = values.to_vec();
    v.sort_unstable();
    let n = v.len();
    if n == 0 {
        return None;
    }
    if n % 2 == 1 {
        Some(v[n / 2])
    } else {
        div_round(i128::from(v[n / 2 - 1]) + i128::from(v[n / 2]), 2)
    }
}

/// Upper-case words of letters and digits.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_uppercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

pub(crate) fn normalise(text: &str) -> String {
    words(text).join(" ")
}

pub(crate) fn date_of(text: &str) -> ApiResult<Date> {
    parse_iso(text)
}

pub(crate) fn custom(start: &str, end: &str) -> PeriodSelector {
    PeriodSelector {
        kind: PeriodKind::Custom,
        anchor: None,
        start: Some(start.into()),
        end: Some(end.into()),
    }
}

/// The period of the same kind immediately before. `None` for "all time".
pub(crate) fn previous_period(kind: PeriodKind, p: &Period) -> ApiResult<Option<Period>> {
    let start = parse_iso(&p.start)?;
    let end = parse_iso(&p.end)?;
    let day_before = add_days(start, -1)?;
    let selector = match kind {
        PeriodKind::All => return Ok(None),
        PeriodKind::Month | PeriodKind::Quarter => {
            PeriodSelector { kind, anchor: Some(iso(day_before)), start: None, end: None }
        }
        _ => {
            let length = days_between(start, end);
            custom(&iso(add_days(day_before, -length)?), &iso(day_before))
        }
    };
    resolve_period(Some(&selector), day_before).map(Some)
}

/// A running month or quarter is compared to date against the full previous one; say so.
pub(crate) fn labelled(biz: &Biz, mut p: Period, previous: Option<&Period>) -> ApiResult<Period> {
    if let Some(prev) = previous
        && parse_iso(&p.start)? <= biz.as_of
        && parse_iso(&p.end)? > biz.as_of
    {
        p.label = format!("{} to date, against all of {}", p.label, prev.label);
    }
    Ok(p)
}

pub(crate) fn kind_of(selector: Option<&PeriodSelector>) -> PeriodKind {
    selector.map_or(PeriodKind::Month, |s| s.kind)
}

/// Category tag by id, for rows.
pub(crate) fn category_tag(conn: &Connection, id: i64) -> ApiResult<Option<CategoryTag>> {
    use rusqlite::OptionalExtension as _;
    Ok(conn
        .query_row(
            "SELECT name, colour_key, custom_colour FROM categories WHERE id = ?1",
            [id],
            |r| {
                Ok(CategoryTag {
                    r#ref: RecordRef { kind: RefKind::Category, id },
                    name: r.get(0)?,
                    colour_key: r.get(1)?,
                    custom_colour: r.get(2)?,
                })
            },
        )
        .optional()?)
}

/// One row of evidence before its source links are resolved.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub kind: RefKind,
    pub id: i64,
    pub date: Option<String>,
    pub description: String,
    pub counterparty: Option<String>,
    pub amount: i64,
    pub category_id: Option<i64>,
    pub source_row_ids: Vec<i64>,
    pub figures: Vec<Figure>,
    pub basis: Option<String>,
}

impl Row {
    pub fn new(
        kind: RefKind,
        id: i64,
        date: Option<String>,
        description: String,
        amount: i64,
    ) -> Self {
        Self {
            kind,
            id,
            date,
            description,
            counterparty: None,
            amount,
            category_id: None,
            source_row_ids: Vec::new(),
            figures: Vec::new(),
            basis: None,
        }
    }

    pub fn source(mut self, id: i64) -> Self {
        self.source_row_ids.push(id);
        self
    }

    pub fn party(mut self, name: impl Into<String>) -> Self {
        self.counterparty = Some(name.into());
        self
    }
}

/// Attach sources and category tags.
pub(crate) fn evidence(conn: &Connection, biz: &Biz, rows: &[Row]) -> ApiResult<Vec<EvidenceRow>> {
    let ids: Vec<i64> = rows.iter().flat_map(|r| r.source_row_ids.iter().copied()).collect();
    let sources = source_refs(conn, &ids)?;
    let mut tags = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let category = match r.category_id {
            Some(id) => {
                if let std::collections::hash_map::Entry::Vacant(slot) = tags.entry(id) {
                    slot.insert(category_tag(conn, id)?);
                }
                tags.get(&id).cloned().flatten()
            }
            None => None,
        };
        out.push(EvidenceRow {
            r#ref: RecordRef { kind: r.kind, id: r.id },
            date: r.date.clone(),
            description: r.description.clone(),
            counterparty: r.counterparty.clone(),
            amount: biz.money(r.amount),
            category,
            state: None,
            state_label: None,
            sources: r.source_row_ids.iter().filter_map(|id| sources.get(id).cloned()).collect(),
            basis: r.basis.clone(),
            figures: r.figures.clone(),
        });
    }
    Ok(out)
}

/// Sum without wrapping.
pub(crate) fn total(rows: &[Row]) -> ApiResult<i64> {
    rows.iter()
        .try_fold(0_i64, |a, r| a.checked_add(r.amount))
        .ok_or_else(|| ApiError::internal("total is too large"))
}

/// Search, sort and page a complete row set. The total covers every matching row.
pub(crate) fn page(
    conn: &Connection,
    biz: &Biz,
    req: &RowsQueryReq,
    title: &str,
    definition: &str,
    mut rows: Vec<Row>,
) -> ApiResult<RowPage> {
    if let Some(q) = req.search.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let q = q.to_lowercase();
        rows.retain(|r| {
            r.description.to_lowercase().contains(&q)
                || r.counterparty.as_deref().is_some_and(|c| c.to_lowercase().contains(&q))
        });
    }
    let (key, dir) = req.sort.map_or((SortKey::Date, SortDir::Desc), |s| (s.key, s.dir));
    rows.sort_by(|a, b| {
        let order = match key {
            SortKey::Date => a.date.cmp(&b.date),
            SortKey::Amount => a.amount.cmp(&b.amount),
            SortKey::Description => a.description.cmp(&b.description),
        }
        .then(a.id.cmp(&b.id));
        if dir == SortDir::Desc { order.reverse() } else { order }
    });
    let sum = total(&rows)?;
    let offset: usize = decode_cursor(req.page.as_ref())?.unwrap_or(0);
    let limit = page_limit(req.page.as_ref());
    let slice: Vec<Row> = rows.iter().skip(offset).take(limit).cloned().collect();
    let next = offset + slice.len();
    Ok(RowPage {
        title: title.into(),
        definition: Some(definition.into()),
        rows: evidence(conn, biz, &slice)?,
        total_count: i64::try_from(rows.len()).unwrap_or(i64::MAX),
        total: Some(biz.money(sum)),
        next_cursor: (next < rows.len()).then(|| encode_cursor(&next)),
        deposit_status: None,
    })
}

/// Record an owner change in the audit trail.
pub(crate) fn audit(
    conn: &Connection,
    business_id: i64,
    action: &str,
    entity: (&str, i64),
    detail: serde_json::Value,
) -> ApiResult<()> {
    crate::audit::append(
        conn,
        crate::audit::NewAudit {
            business_id: Some(business_id),
            actor: "owner",
            action,
            entity: Some(entity),
            detail,
        },
    )?;
    Ok(())
}

/// Fail unless `id` belongs to the business. `table` is always a literal.
pub(crate) fn require(conn: &Connection, table: &str, business_id: i64, id: i64) -> ApiResult<()> {
    let found: bool = conn.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE business_id = ?1 AND id = ?2)"),
        params![business_id, id],
        |r| r.get(0),
    )?;
    if found { Ok(()) } else { Err(ApiError::not_found("that record")) }
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// One CSV cell. Text that a spreadsheet would run as a formula is prefixed with `'`.
pub(crate) fn csv_cell(text: &str) -> String {
    let numeric = !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || "-.,".contains(c));
    let text = if !numeric && text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// A print-ready page with no external resources.
pub(crate) fn html_document(title: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:\">\
<title>{}</title><style>{}</style></head><body>\n{body}\n</body></html>\n",
        escape(title),
        "@page{margin:18mm}\
body{font:10.5pt/1.5 -apple-system,'Segoe UI',Helvetica,Arial,sans-serif;color:#1c1f24;max-width:180mm;margin:24px auto;padding:0 16px}\
h1{font-size:20pt;letter-spacing:-.01em;margin:0 0 4px}h2{font-size:12.5pt;margin:24px 0 8px;page-break-after:avoid}\
p{margin:6px 0}.muted{color:#5b616b}\
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;font-size:9.5pt}\
th{text-align:left;font-weight:600;border-bottom:1.5px solid #1c1f24;padding:4px 8px 4px 0}\
td{border-bottom:1px solid #dfe2e7;padding:4px 8px 4px 0;vertical-align:top}\
tr{page-break-inside:avoid}th.num,td.num{text-align:right;padding-right:0}\
.note{border:1px solid #c9ced6;border-radius:8px;padding:10px 14px;margin:16px 0}"
    )
}

/// An HTML table. Columns named in `numeric` are right aligned. Cells are escaped here.
pub(crate) fn html_table(headers: &[&str], numeric: &[usize], rows: &[Vec<String>]) -> String {
    let class = |i: usize| if numeric.contains(&i) { " class=\"num\"" } else { "" };
    let mut out = String::from("<table><thead><tr>");
    for (i, h) in headers.iter().enumerate() {
        out.push_str(&format!("<th{}>{}</th>", class(i), escape(h)));
    }
    out.push_str("</tr></thead><tbody>");
    for row in rows {
        out.push_str("<tr>");
        for (i, cell) in row.iter().enumerate() {
            out.push_str(&format!("<td{}>{}</td>", class(i), escape(cell)));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

/// Where an export goes: the owner's choice, else `exports/<default_name>`.
pub(crate) fn export_path(ctx: &Ctx, dest: Option<&str>, default_name: &str) -> ApiResult<PathBuf> {
    match dest {
        Some(d) => {
            let path = PathBuf::from(d);
            if !path.is_absolute() {
                return Err(ApiError::invalid("choose a full path for the export"));
            }
            Ok(path)
        }
        None => Ok(ctx.data_dir.join("exports").join(default_name)),
    }
}

pub(crate) fn write_export(
    path: &Path,
    bytes: &[u8],
    rows: Option<i64>,
) -> ApiResult<ExportResult> {
    std::fs::write(path, bytes)?;
    Ok(export_result(path, i64::try_from(bytes.len()).unwrap_or(i64::MAX), rows))
}

pub(crate) fn export_result(path: &Path, bytes: i64, rows: Option<i64>) -> ExportResult {
    ExportResult {
        path: path.display().to_string(),
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        bytes,
        rows,
    }
}
