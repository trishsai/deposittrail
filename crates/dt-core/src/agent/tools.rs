//! The only things an investigation can do: read the `v_*` views and call read-only core
//! functions.
//!
//! View queries run on a separate read-only connection whose SQLite authorizer denies every
//! table, pragma, write and attach that is not a read of an approved view. The business id is
//! added here and never taken from the caller, and no caller ever supplies SQL text: view,
//! column and operator names are matched against fixed lists and values are bound.

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, params_from_iter};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::api::types::{Avail, FeesReq, IdReq, OutlookReq, PeriodKind, PeriodSelector};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

mod ask;

/// Approved views and their columns. `business_id` is applied by the tool, so it is not listed.
pub const VIEWS: &[(&str, &[&str])] = &[
    (
        "v_sources",
        &[
            "source_row_id",
            "file_id",
            "file_name",
            "row_number",
            "sheet",
            "page",
            "region_json",
            "outcome",
            "import_batch_id",
        ],
    ),
    (
        "v_bank_transactions",
        &[
            "id",
            "account_id",
            "account_name",
            "posted_on",
            "amount_minor",
            "currency",
            "description_raw",
            "counterparty_raw",
            "counterparty_norm",
            "reference",
            "category_id",
            "category_name",
            "vendor_id",
            "customer_id",
            "source_row_id",
        ],
    ),
    (
        "v_sales",
        &[
            "id",
            "location_id",
            "processor_id",
            "processor_name",
            "external_id",
            "sold_at",
            "sold_date",
            "gross_minor",
            "discount_minor",
            "tax_minor",
            "tip_minor",
            "total_minor",
            "currency",
            "tender",
            "channel",
            "status",
            "payout_external_id",
            "customer_id",
            "source_row_id",
        ],
    ),
    (
        "v_processor_fees",
        &[
            "id",
            "processor_id",
            "processor_name",
            "fee_kind",
            "original_name",
            "amount_minor",
            "currency",
            "basis_minor",
            "charged_on",
            "sale_id",
            "payout_id",
            "source_row_id",
        ],
    ),
    (
        "v_payouts",
        &[
            "id",
            "processor_id",
            "processor_name",
            "external_id",
            "created_on",
            "arrival_on",
            "amount_minor",
            "currency",
            "status",
            "source_row_id",
        ],
    ),
    (
        "v_payout_components",
        &["id", "payout_id", "balance_entry_id", "kind", "amount_minor", "source_row_id"],
    ),
    (
        "v_refunds",
        &[
            "id",
            "sale_id",
            "processor_id",
            "payout_id",
            "external_id",
            "refunded_date",
            "amount_minor",
            "currency",
            "reason",
            "source_row_id",
        ],
    ),
    (
        "v_chargebacks",
        &[
            "id",
            "processor_id",
            "sale_id",
            "invoice_id",
            "payout_id",
            "external_id",
            "opened_on",
            "due_on",
            "amount_minor",
            "fee_minor",
            "currency",
            "reason",
            "status",
            "source_row_id",
        ],
    ),
    (
        "v_invoices",
        &[
            "id",
            "customer_id",
            "customer_name",
            "number",
            "issued_on",
            "due_on",
            "amount_minor",
            "paid_minor",
            "open_minor",
            "currency",
            "status",
            "source_row_id",
        ],
    ),
    (
        "v_customer_payments",
        &[
            "id",
            "customer_id",
            "received_on",
            "amount_minor",
            "currency",
            "method",
            "reference",
            "payer_name_raw",
            "bank_transaction_id",
            "source_row_id",
        ],
    ),
    (
        "v_bills",
        &[
            "id",
            "vendor_id",
            "vendor_name",
            "number",
            "issued_on",
            "due_on",
            "amount_minor",
            "paid_minor",
            "currency",
            "status",
            "category_id",
            "po_id",
            "source_row_id",
        ],
    ),
    (
        "v_bill_lines",
        &[
            "id",
            "bill_id",
            "line_no",
            "kind",
            "description",
            "product_id",
            "quantity_micro",
            "unit",
            "pack_size_micro",
            "unit_price_micro",
            "total_minor",
            "source_row_id",
        ],
    ),
    (
        "v_vendor_credits",
        &[
            "id",
            "vendor_id",
            "number",
            "issued_on",
            "amount_minor",
            "applied_minor",
            "currency",
            "reason",
            "applied_bill_id",
            "status",
            "source_row_id",
        ],
    ),
    (
        "v_product_costs",
        &[
            "id",
            "product_id",
            "product_name",
            "vendor_id",
            "effective_on",
            "unit_cost_micro",
            "base_unit",
            "source_row_id",
        ],
    ),
    (
        "v_match_groups",
        &[
            "id",
            "kind",
            "status",
            "confidence_ppm",
            "rank",
            "method",
            "reasons_json",
            "difference_minor",
            "currency",
            "anchor_kind",
            "anchor_id",
        ],
    ),
    ("v_match_members", &["match_group_id", "record_kind", "record_id", "role", "amount_minor"]),
    (
        "v_exceptions",
        &[
            "id",
            "kind",
            "title",
            "summary",
            "severity",
            "priority_score",
            "cash_impact_minor",
            "currency",
            "due_on",
            "status",
            "note",
            "snooze_until",
            "subject_kind",
            "subject_id",
            "category_id",
        ],
    ),
    (
        "v_recurring",
        &[
            "id",
            "display_name",
            "category_id",
            "cadence",
            "typical_minor",
            "last_minor",
            "currency",
            "last_seen_on",
            "next_expected_on",
            "contract_renews_on",
            "classification",
        ],
    ),
    (
        "v_chargeback_evidence",
        &["id", "chargeback_id", "kind", "title", "record_kind", "record_id", "attached_at"],
    ),
];

pub const TOOL_NAMES: &[&str] = &[
    "list_views",
    "query_view",
    "get_source_rows",
    "get_match_group",
    "compare_fee_periods",
    "list_exceptions",
    "get_invoice",
    "get_bill",
    "get_chargeback",
    "cash_outlook",
    "can_we_pay",
    "what_if",
    "cash_bridge",
    "invoice_priority",
    "bill_duplicates",
    "spending",
    "stock",
];

/// Rows the model may request at once. Rules read more so their totals are complete.
pub const MODEL_ROW_LIMIT: usize = 40;
/// A ceiling for the rules' own reads, far above a small business's history. It was 5,000,
/// which silently cut off the newest fee rows of the sample.
const HARD_ROW_LIMIT: usize = 500_000;
const MAX_TEXT: usize = 200;

fn columns_of(view: &str) -> ApiResult<&'static [&'static str]> {
    VIEWS
        .iter()
        .find(|v| v.0 == view)
        .map(|v| v.1)
        .ok_or_else(|| ApiError::invalid(format!("\"{view}\" is not a view that can be read")))
}

/// Columns the approved views take from joined tables. SQLite does not say which view a
/// flattened join is being read for, so these are allowed by name. Each is already visible
/// through a view; nothing else of these tables can be read.
const JOINED: &[(&str, &[&str])] = &[
    ("accounts", &["id", "name"]),
    ("categories", &["id", "name"]),
    ("processors", &["id", "name"]),
    ("customers", &["id", "name"]),
    ("vendors", &["id", "name"]),
    ("products", &["id", "name"]),
    ("source_files", &["id", "name"]),
    ("invoice_allocations", &["invoice_id", "amount_minor"]),
    ("vendor_bill_payments", &["bill_id", "amount_minor"]),
];

fn authorize(ctx: AuthContext<'_>) -> Authorization {
    let approved = |name: &str| VIEWS.iter().any(|v| v.0 == name);
    let allowed = match ctx.action {
        AuthAction::Select => true,
        AuthAction::Read { table_name, column_name } => {
            approved(table_name)
                // Reading a base table while SQLite expands an approved view.
                || ctx.accessor.is_some_and(approved)
                || JOINED.iter().any(|(t, c)| {
                    // An empty column name is a join that reads no values from the table.
                    *t == table_name && (column_name.is_empty() || c.contains(&column_name))
                })
        }
        AuthAction::Function { function_name } => {
            ["coalesce", "sum", "count", "like", "lower", "instr", "ifnull"]
                .contains(&function_name)
        }
        _ => false,
    };
    if allowed { Authorization::Allow } else { Authorization::Deny }
}

/// A read-only connection that can see nothing but the approved views.
pub fn connect(ctx: &Ctx) -> ApiResult<Connection> {
    let mut conn = ctx.db.open_readonly()?;
    conn.authorizer(Some(authorize))?;
    Ok(conn)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    column: String,
    op: String,
    #[serde(default)]
    value: Value,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryArgs {
    view: String,
    #[serde(default)]
    columns: Vec<String>,
    #[serde(default)]
    filters: Vec<Filter>,
    order_by: Option<String>,
    #[serde(default)]
    descending: bool,
    limit: Option<usize>,
}

fn args<T: serde::de::DeserializeOwned>(tool: &str, value: &Value) -> ApiResult<T> {
    let value = if value.is_null() { json!({}) } else { value.clone() };
    serde_json::from_value(value).map_err(|e| ApiError::invalid(format!("{tool}: {e}")))
}

fn bind(value: &Value) -> ApiResult<Sql> {
    Ok(match value {
        Value::String(s) if s.len() <= MAX_TEXT => Sql::Text(s.clone()),
        Value::Number(n) => Sql::Integer(
            n.as_i64().ok_or_else(|| ApiError::invalid("numbers in filters must be whole"))?,
        ),
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        _ => return Err(ApiError::invalid("a filter value must be short text or a whole number")),
    })
}

fn cell(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null | ValueRef::Blob(_) => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        // Imported text is data. Control characters are removed and length is bounded.
        ValueRef::Text(t) => json!(clean(&String::from_utf8_lossy(t), MAX_TEXT)),
    }
}

/// Strip control characters and cap the length of text that came from a file.
pub fn clean(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// `query_view`: rows of one approved view for one business, with whole-set totals.
fn query_view(conn: &Connection, business_id: i64, q: &QueryArgs, max: usize) -> ApiResult<Value> {
    let all = columns_of(&q.view)?;
    let known = |c: &str| -> ApiResult<&'static str> {
        all.iter()
            .find(|k| **k == c)
            .copied()
            .ok_or_else(|| ApiError::invalid(format!("{} has no column \"{c}\"", q.view)))
    };
    let columns: Vec<&str> = if q.columns.is_empty() {
        all.to_vec()
    } else {
        q.columns.iter().map(|c| known(c)).collect::<ApiResult<_>>()?
    };
    let mut wher = String::from("business_id = ?");
    let mut binds = vec![Sql::Integer(business_id)];
    if q.filters.len() > 12 {
        return Err(ApiError::invalid("too many filters"));
    }
    for f in &q.filters {
        let col = known(&f.column)?;
        match f.op.as_str() {
            "eq" | "ne" | "lt" | "lte" | "gt" | "gte" => {
                let op = match f.op.as_str() {
                    "eq" => "=",
                    "ne" => "<>",
                    "lt" => "<",
                    "lte" => "<=",
                    "gt" => ">",
                    _ => ">=",
                };
                wher.push_str(&format!(" AND {col} {op} ?"));
                binds.push(bind(&f.value)?);
            }
            "contains" => {
                wher.push_str(&format!(" AND instr(lower({col}), lower(?)) > 0"));
                binds.push(bind(&f.value)?);
            }
            "in" => {
                let list =
                    f.value.as_array().filter(|l| !l.is_empty() && l.len() <= 500).ok_or_else(
                        || ApiError::invalid("\"in\" needs a list of 1 to 500 values"),
                    )?;
                wher.push_str(&format!(" AND {col} IN ({})", vec!["?"; list.len()].join(",")));
                for v in list {
                    binds.push(bind(v)?);
                }
            }
            "is_null" => wher.push_str(&format!(" AND {col} IS NULL")),
            "not_null" => wher.push_str(&format!(" AND {col} IS NOT NULL")),
            other => return Err(ApiError::invalid(format!("unknown filter operator \"{other}\""))),
        }
    }

    // Totals cover every matching row, not only the ones returned.
    let money: Vec<&str> = columns.iter().filter(|c| c.ends_with("_minor")).copied().collect();
    let sums: String = money.iter().map(|c| format!(", COALESCE(SUM({c}), 0)")).collect();
    let (count, totals) = conn.query_row(
        &format!("SELECT count(*){sums} FROM {} WHERE {wher}", q.view),
        params_from_iter(&binds),
        |r| {
            let mut totals = Map::new();
            for (i, c) in money.iter().enumerate() {
                totals.insert((*c).to_string(), json!(r.get::<_, i64>(i + 1)?));
            }
            Ok((r.get::<_, i64>(0)?, totals))
        },
    )?;

    let max = max.clamp(1, HARD_ROW_LIMIT);
    let limit = q.limit.unwrap_or(max).clamp(1, max);
    let mut sql = format!("SELECT {} FROM {} WHERE {wher}", columns.join(", "), q.view);
    if let Some(order) = &q.order_by {
        let col = known(order)?;
        sql.push_str(&format!(" ORDER BY {col}{}", if q.descending { " DESC" } else { "" }));
    }
    sql.push_str(&format!(" LIMIT {limit}"));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params_from_iter(&binds), |r| {
            let mut row = Map::new();
            for (i, c) in columns.iter().enumerate() {
                row.insert((*c).to_string(), cell(r.get_ref(i)?));
            }
            Ok(Value::Object(row))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let truncated = count > rows.len() as i64;
    Ok(
        json!({ "view": q.view, "rows": rows, "row_count": count, "truncated": truncated, "totals": totals }),
    )
}

fn rows_where(
    conn: &Connection,
    business_id: i64,
    view: &str,
    filters: &[(&str, &str, Value)],
) -> ApiResult<Value> {
    let q = QueryArgs {
        view: view.into(),
        columns: Vec::new(),
        filters: filters
            .iter()
            .map(|(c, o, v)| Filter { column: (*c).into(), op: (*o).into(), value: v.clone() })
            .collect(),
        order_by: None,
        descending: false,
        limit: None,
    };
    query_view(conn, business_id, &q, HARD_ROW_LIMIT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeePeriods {
    processor_id: Option<i64>,
    current_start: String,
    current_end: String,
    previous_start: String,
    previous_end: String,
}

fn period(start: &str, end: &str) -> PeriodSelector {
    PeriodSelector {
        kind: PeriodKind::Custom,
        anchor: None,
        start: Some(start.into()),
        end: Some(end.into()),
    }
}

/// Fee amounts by processor and name for two periods, plus the effective rate when the fee
/// module can compute it.
fn compare_fee_periods(
    ctx: &Ctx,
    conn: &Connection,
    business_id: i64,
    p: &FeePeriods,
) -> ApiResult<Value> {
    for d in [&p.current_start, &p.current_end, &p.previous_start, &p.previous_end] {
        crate::dates::parse_iso(d)?;
    }
    let side = |start: &str, end: &str| -> ApiResult<Value> {
        let mut stmt = conn.prepare(
            "SELECT processor_id, processor_name, original_name, fee_kind,
                    SUM(amount_minor), COALESCE(SUM(basis_minor), 0), count(*)
             FROM v_processor_fees
             WHERE business_id = ?1 AND charged_on >= ?2 AND charged_on <= ?3
               AND (?4 IS NULL OR processor_id = ?4)
             GROUP BY processor_id, processor_name, original_name, fee_kind
             ORDER BY processor_name, original_name",
        )?;
        let fees = stmt
            .query_map(rusqlite::params![business_id, start, end, p.processor_id], |r| {
                Ok(json!({
                    "processor_id": r.get::<_, i64>(0)?,
                    "processor_name": clean(&r.get::<_, String>(1)?, MAX_TEXT),
                    "name": clean(&r.get::<_, String>(2)?, MAX_TEXT),
                    "fee_kind": r.get::<_, String>(3)?,
                    "amount_minor": r.get::<_, i64>(4)?,
                    "basis_minor": r.get::<_, i64>(5)?,
                    "count": r.get::<_, i64>(6)?,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let req =
            FeesReq { business_id, processor_id: p.processor_id, period: Some(period(start, end)) };
        let rate = match crate::fees::overview(ctx, req) {
            Ok(Avail::Ok { data }) => json!({
                "rate_ppm": data.rate_ppm,
                "total_fees_minor": data.total_fees.minor,
                "card_volume_minor": data.card_volume.minor,
            }),
            _ => Value::Null,
        };
        Ok(json!({ "start": start, "end": end, "fees": fees, "effective": rate }))
    };
    Ok(json!({
        "current": side(&p.current_start, &p.current_end)?,
        "previous": side(&p.previous_start, &p.previous_end)?,
    }))
}

fn cash_outlook(ctx: &Ctx, business_id: i64, days: u32) -> ApiResult<Value> {
    let req = OutlookReq {
        business_id,
        horizon_days: Some(days.clamp(1, 90)),
        scenario_id: None,
        adjustments: None,
    };
    let held = ctx.db.read(|c| {
        let biz = crate::cash::Biz::load(c, business_id)?;
        Ok(crate::cash::balances::position(c, &biz)?.amount())
    })?;
    Ok(match crate::cash::forecast::outlook(ctx, req) {
        Ok(Avail::Ok { data }) => json!({
            "available": true,
            "as_of": data.as_of,
            "held_minor": held,
            "opening_accounts": data.accounts_label,
            "opening_minor": data.opening.minor,
            "days": data.days.iter().map(|d| json!({
                "date": d.date,
                "expected_minor": d.expected.minor,
                "low_minor": d.low.minor,
                "inflows_minor": d.inflows.minor,
                "outflows_minor": d.outflows.minor,
            })).collect::<Vec<_>>(),
            "disclaimer": data.disclaimer,
        }),
        Ok(Avail::NotAvailable { reason, needs }) => {
            json!({ "available": false, "reason": reason, "needs": needs })
        }
        Err(ApiError::NotImplemented(_)) => {
            json!({ "available": false, "reason": "the cash outlook is not available", "needs": [] })
        }
        Err(e) => return Err(e),
    })
}

/// Run one tool. `max_rows` caps what a view query returns.
pub fn call(
    ctx: &Ctx,
    business_id: i64,
    tool: &str,
    input: &Value,
    max_rows: usize,
) -> ApiResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct None_ {}
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct SourceRows {
        source_row_ids: Vec<i64>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Group {
        match_group_id: i64,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Exceptions {
        status: Option<String>,
        limit: Option<usize>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Invoice {
        invoice_id: i64,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Bill {
        bill_id: i64,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Chargeback {
        chargeback_id: i64,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Outlook {
        horizon_days: Option<u32>,
    }

    let conn = connect(ctx)?;
    match tool {
        "list_views" => {
            let _: None_ = args(tool, input)?;
            Ok(json!({ "views": VIEWS.iter()
                .map(|(v, c)| json!({ "view": v, "columns": c }))
                .collect::<Vec<_>>() }))
        }
        "query_view" => query_view(&conn, business_id, &args::<QueryArgs>(tool, input)?, max_rows),
        "get_source_rows" => {
            let a: SourceRows = args(tool, input)?;
            if a.source_row_ids.is_empty() || a.source_row_ids.len() > 500 {
                return Err(ApiError::invalid("give 1 to 500 source row ids"));
            }
            rows_where(
                &conn,
                business_id,
                "v_sources",
                &[("source_row_id", "in", json!(a.source_row_ids))],
            )
        }
        "get_match_group" => {
            let a: Group = args(tool, input)?;
            let group = rows_where(
                &conn,
                business_id,
                "v_match_groups",
                &[("id", "eq", json!(a.match_group_id))],
            )?;
            let members = rows_where(
                &conn,
                business_id,
                "v_match_members",
                &[("match_group_id", "eq", json!(a.match_group_id))],
            )?;
            Ok(json!({ "group": group["rows"], "members": members["rows"] }))
        }
        "compare_fee_periods" => {
            compare_fee_periods(ctx, &conn, business_id, &args::<FeePeriods>(tool, input)?)
        }
        "list_exceptions" => {
            let a: Exceptions = args(tool, input)?;
            let q = QueryArgs {
                view: "v_exceptions".into(),
                columns: Vec::new(),
                filters: vec![Filter {
                    column: "status".into(),
                    op: "eq".into(),
                    value: json!(a.status.unwrap_or_else(|| "open".into())),
                }],
                order_by: Some("priority_score".into()),
                descending: true,
                limit: a.limit,
            };
            query_view(&conn, business_id, &q, max_rows)
        }
        "get_invoice" => {
            let a: Invoice = args(tool, input)?;
            let invoice =
                rows_where(&conn, business_id, "v_invoices", &[("id", "eq", json!(a.invoice_id))])?;
            Ok(json!({ "invoice": invoice["rows"] }))
        }
        "get_bill" => {
            let a: Bill = args(tool, input)?;
            let bill =
                rows_where(&conn, business_id, "v_bills", &[("id", "eq", json!(a.bill_id))])?;
            let lines = rows_where(
                &conn,
                business_id,
                "v_bill_lines",
                &[("bill_id", "eq", json!(a.bill_id))],
            )?;
            Ok(json!({ "bill": bill["rows"], "lines": lines["rows"] }))
        }
        "get_chargeback" => {
            let a: Chargeback = args(tool, input)?;
            let found = rows_where(
                &conn,
                business_id,
                "v_chargebacks",
                &[("id", "eq", json!(a.chargeback_id))],
            )?;
            let attached = rows_where(
                &conn,
                business_id,
                "v_chargeback_evidence",
                &[("chargeback_id", "eq", json!(a.chargeback_id))],
            )?;
            // The casebook also finds evidence in imported records; use its checklist if built.
            let checklist =
                match crate::chargebacks::get(ctx, IdReq { business_id, id: a.chargeback_id }) {
                    Ok(d) => json!(d.checklist.iter().map(|s| json!({
                    "kind": s.kind, "label": s.label, "required": s.required, "present": s.present,
                })).collect::<Vec<_>>()),
                    Err(ApiError::NotImplemented(_) | ApiError::NotFound(_)) => Value::Null,
                    Err(e) => return Err(e),
                };
            Ok(
                json!({ "chargeback": found["rows"], "attached": attached["rows"], "checklist": checklist }),
            )
        }
        "cash_outlook" => {
            let a: Outlook = args(tool, input)?;
            cash_outlook(ctx, business_id, a.horizon_days.unwrap_or(42))
        }
        "can_we_pay" => ask::can_we_pay(ctx, business_id, input),
        "what_if" => ask::what_if(ctx, business_id, input),
        "cash_bridge" => ask::cash_bridge(ctx, business_id, input),
        "invoice_priority" => ask::invoice_priority(ctx, business_id, input),
        "bill_duplicates" => ask::bill_duplicates(ctx, business_id, input),
        "spending" => ask::spending(ctx, business_id, input),
        "stock" => ask::stock(ctx, business_id, input),
        other => Err(ApiError::invalid(format!("there is no tool named \"{other}\""))),
    }
}

/// Strict JSON schemas for the model.
pub fn schemas() -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": description,
            "parameters": { "type": "object", "properties": properties, "required": required,
                "additionalProperties": false } } })
    };
    let int = json!({ "type": "integer" });
    let date = json!({ "type": "string", "description": "YYYY-MM-DD" });
    let views: Vec<&str> = VIEWS.iter().map(|v| v.0).collect();
    // Small models guess column names unless they are in front of them.
    let columns: Vec<String> =
        VIEWS.iter().map(|(view, c)| format!("{view}({})", c.join(", "))).collect();
    vec![
        tool("list_views", "List the readable views and their columns.", json!({}), &[]),
        tool(
            "query_view",
            &format!(
                "Read rows of one view. Amounts ending _minor are cents. Views and their columns: {}",
                columns.join("; ")
            ),
            json!({
                "view": { "type": "string", "enum": views },
                "columns": { "type": "array", "items": { "type": "string" } },
                "filters": { "type": "array", "items": { "type": "object", "additionalProperties": false,
                    "properties": {
                        "column": { "type": "string" },
                        "op": { "type": "string", "enum": ["eq","ne","lt","lte","gt","gte","contains","in","is_null","not_null"] },
                        "value": {} },
                    "required": ["column", "op"] } },
                "order_by": { "type": "string" },
                "descending": { "type": "boolean" },
                "limit": { "type": "integer", "minimum": 1, "maximum": MODEL_ROW_LIMIT },
            }),
            &["view"],
        ),
        tool(
            "get_source_rows",
            "Which file and row records came from.",
            json!({ "source_row_ids": { "type": "array", "items": int } }),
            &["source_row_ids"],
        ),
        tool(
            "get_match_group",
            "One proposed or confirmed match and its members.",
            json!({ "match_group_id": int }),
            &["match_group_id"],
        ),
        tool(
            "compare_fee_periods",
            "Processor fees by name for two date ranges.",
            json!({
                "processor_id": int, "current_start": date, "current_end": date,
                "previous_start": date, "previous_end": date,
            }),
            &["current_start", "current_end", "previous_start", "previous_end"],
        ),
        tool(
            "list_exceptions",
            "Items waiting for the owner.",
            json!({ "status": { "type": "string" }, "limit": int }),
            &[],
        ),
        tool("get_invoice", "One customer invoice.", json!({ "invoice_id": int }), &["invoice_id"]),
        tool("get_bill", "One vendor bill and its lines.", json!({ "bill_id": int }), &["bill_id"]),
        tool(
            "get_chargeback",
            "One dispute and its evidence.",
            json!({ "chargeback_id": int }),
            &["chargeback_id"],
        ),
        tool(
            "cash_outlook",
            "Projected daily cash balance.",
            json!({ "horizon_days": { "type": "integer", "minimum": 1, "maximum": 90 } }),
            &[],
        ),
        tool(
            "can_we_pay",
            "Whether paying on a day keeps cash above zero and the owner's cushion. Give a \
             bill_id, or a vendor_id for all its open bills, or amount_minor (cents). date is \
             optional. Reads only.",
            json!({ "bill_id": int, "vendor_id": int,
                "amount_minor": { "type": "integer", "minimum": 1 }, "date": date }),
            &[],
        ),
        tool(
            "what_if",
            "The cash forecast with one change, beside the forecast without it. Nothing is \
             saved. customer_late needs customer_id or invoice_id and days; cost_change \
             category_id and rate_ppm (150000 is up 15%); sales_change rate_ppm; move_bill \
             bill_ids and date or days.",
            json!({
                "change": { "type": "string",
                    "enum": ["customer_late", "cost_change", "sales_change", "move_bill"] },
                "customer_id": int, "invoice_id": int, "category_id": int,
                "bill_ids": { "type": "array", "items": int },
                "days": { "type": "integer", "minimum": -366, "maximum": 366 },
                "rate_ppm": { "type": "integer", "minimum": -1000000, "maximum": 10000000 },
                "date": date,
            }),
            &["change"],
        ),
        tool(
            "cash_bridge",
            "Why cash moved in a period, as signed steps from the starting to the ending balance.",
            json!({ "period": { "type": "string", "enum": ["month", "last_month", "quarter", "year"] } }),
            &[],
        ),
        tool(
            "invoice_priority",
            "Which unpaid customer invoices to chase first, and who owes the most.",
            json!({}),
            &[],
        ),
        tool(
            "bill_duplicates",
            "Bills that look entered or paid twice, and vendor credits not yet used.",
            json!({}),
            &[],
        ),
        tool(
            "spending",
            "Money spent in a period, by category, or on one category, vendor or processor by \
             payee. payee finds words on the bank line. period is month, last_month, quarter, last_quarter, year, last_year or a \
             month such as 2026-11.",
            json!({ "period": { "type": "string" }, "category_id": int, "vendor_id": int,
                "processor_id": int, "payee": { "type": "string" } }),
            &[],
        ),
        tool(
            "stock",
            "What is on hand, how fast it is used, when it runs out and what to order.",
            json!({}),
            &[],
        ),
    ]
}
