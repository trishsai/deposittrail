//! Transaction tables, drill row sets and search.
//!
//! Large sets are answered in SQL with keyset paging; sets built from a projection are small
//! and paged in memory. Both report the total of the whole set, which is the figure drilled.

use std::fs::File;
use std::io::{BufWriter, Write as _};

use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::Value as Json;

use crate::api::types::{
    Direction, EvidenceRow, ExportResult, Figure, Money, NumberStyle, PageReq, PeriodSelector,
    RecordRef, RefKind, RowPage, RowSet, RowSort, RowsExportReq, RowsQueryReq, SearchGroup,
    SearchHit, SearchReq, SearchResults, SortDir, SortKey, StageState, TransactionsListReq,
    TxnFilter,
};
use crate::cash::{Biz, CASH_ACCOUNTS, CONFIRMED, INTERNAL_TRANSFER, Tags};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};
use crate::shared::{decode_cursor, encode_cursor, page_limit, resolve_period, source_refs};

/// One row of evidence before its sources and category are looked up.
#[derive(Debug, Clone)]
pub struct Line {
    pub r#ref: RecordRef,
    pub date: Option<String>,
    pub description: String,
    pub counterparty: Option<String>,
    pub amount: i64,
    pub category_id: Option<i64>,
    pub source_row_id: Option<i64>,
    pub state: Option<StageState>,
    pub basis: Option<String>,
    pub figures: Vec<Figure>,
}

impl Line {
    pub fn new(kind: RefKind, id: i64, description: String, amount: i64) -> Self {
        Self {
            r#ref: RecordRef { kind, id },
            date: None,
            description,
            counterparty: None,
            amount,
            category_id: None,
            source_row_id: None,
            state: None,
            basis: None,
            figures: Vec::new(),
        }
    }
}

pub fn state_label(state: StageState) -> &'static str {
    match state {
        StageState::Matched => "Matched",
        StageState::InTransit => "In transit",
        StageState::Missing => "Not matched",
        StageState::Uncertain => "Needs your decision",
        StageState::Partial => "Matched with a difference",
    }
}

/// A payout that never came is not waiting for a match; it has not arrived.
fn label_for(kind: RefKind, state: StageState) -> &'static str {
    match (kind, state) {
        (RefKind::Payout, StageState::Missing) => "Not arrived",
        _ => state_label(state),
    }
}

pub fn evidence(conn: &Connection, biz: &Biz, lines: Vec<Line>) -> ApiResult<Vec<EvidenceRow>> {
    let ids: Vec<i64> = lines.iter().filter_map(|l| l.source_row_id).collect();
    let sources = source_refs(conn, &ids)?;
    let mut tags = Tags::default();
    let mut out = Vec::with_capacity(lines.len());
    for l in lines {
        out.push(EvidenceRow {
            r#ref: l.r#ref,
            date: l.date,
            description: l.description,
            counterparty: l.counterparty,
            amount: biz.money(l.amount),
            category: tags.get(conn, l.category_id)?,
            state: l.state,
            state_label: l.state.map(|s| label_for(l.r#ref.kind, s).to_string()),
            sources: l.source_row_id.and_then(|id| sources.get(&id)).cloned().into_iter().collect(),
            basis: l.basis,
            figures: l.figures,
        });
    }
    Ok(out)
}

const DEFAULT_SORT: RowSort = RowSort { key: SortKey::Date, dir: SortDir::Desc };

/// Page a set that was built in memory. The cursor is the position in the sorted set.
pub fn page_lines(
    conn: &Connection,
    biz: &Biz,
    title: &str,
    definition: Option<String>,
    mut lines: Vec<Line>,
    req: &RowsQueryReq,
) -> ApiResult<RowPage> {
    if let Some(search) = req.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let needle = search.to_lowercase();
        lines.retain(|l| {
            l.description.to_lowercase().contains(&needle)
                || l.counterparty.as_ref().is_some_and(|c| c.to_lowercase().contains(&needle))
        });
    }
    let sort = req.sort.unwrap_or(DEFAULT_SORT);
    lines.sort_by(|a, b| {
        let by = match sort.key {
            SortKey::Date => a.date.cmp(&b.date),
            SortKey::Amount => a.amount.cmp(&b.amount),
            SortKey::Description => a.description.cmp(&b.description),
        }
        .then_with(|| (a.r#ref.id).cmp(&b.r#ref.id));
        if sort.dir == SortDir::Desc { by.reverse() } else { by }
    });
    let total_count = lines.len();
    let total: i64 = lines.iter().map(|l| l.amount).sum();
    let start: usize = decode_cursor(req.page.as_ref())?.unwrap_or(0);
    let limit = page_limit(req.page.as_ref());
    let next = start.saturating_add(limit);
    let page: Vec<Line> = lines.into_iter().skip(start).take(limit).collect();
    Ok(RowPage {
        title: title.into(),
        definition,
        rows: evidence(conn, biz, page)?,
        total_count: total_count as i64,
        total: Some(biz.money(total)),
        next_cursor: (next < total_count).then(|| encode_cursor(&next)),
        deposit_status: None,
    })
}

/// How the caller wants a set shown.
#[derive(Clone, Copy, Default)]
pub struct View<'a> {
    pub sort: Option<RowSort>,
    pub search: Option<&'a str>,
    pub page: Option<&'a PageReq>,
}

impl<'a> View<'a> {
    fn of(req: &'a RowsQueryReq) -> Self {
        Self { sort: req.sort, search: req.search.as_deref(), page: req.page.as_ref() }
    }
}

/// A set described by a query yielding `kind, id, date, description, counterparty, amount,
/// category_id, source_row_id`.
pub struct SqlRows {
    pub sql: String,
    pub params: Vec<Sql>,
    /// More than one kind of record, so ids alone do not identify a row.
    pub union: bool,
}

impl SqlRows {
    /// Row count and the sum of amounts over the whole set.
    pub fn totals(&self, conn: &Connection) -> ApiResult<(i64, i64)> {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT count(*), ifnull(sum(amount), 0) FROM ({})",
            self.sql
        ))?;
        Ok(stmt.query_row(params_from_iter(&self.params), |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    fn page(
        &self,
        conn: &Connection,
        sort: RowSort,
        search: Option<&str>,
        page: Option<&PageReq>,
    ) -> ApiResult<(Vec<Line>, Option<String>)> {
        let column = match sort.key {
            SortKey::Date => "date",
            SortKey::Amount => "amount",
            SortKey::Description => "description",
        };
        let (dir, after) = match sort.dir {
            SortDir::Asc => ("ASC", ">"),
            SortDir::Desc => ("DESC", "<"),
        };
        let limit = page_limit(page);
        let mut params = self.params.clone();
        let mut filter = Vec::new();
        if let Some(search) = search {
            filter.push(
                "(description LIKE ? ESCAPE '\\' OR counterparty LIKE ? ESCAPE '\\')".to_string(),
            );
            let escaped = search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            let pattern = Sql::from(format!("%{escaped}%"));
            params.extend([pattern.clone(), pattern]);
        }
        let (key, order) = if self.union {
            (format!("({column}, kind, id)"), format!("{column} {dir}, kind {dir}, id {dir}"))
        } else {
            (format!("({column}, id)"), format!("{column} {dir}, id {dir}"))
        };
        if let Some((value, kind, id)) = decode_cursor::<(Json, String, i64)>(page)? {
            params.push(match value {
                Json::String(s) => Sql::from(s),
                Json::Number(n) => {
                    Sql::from(n.as_i64().ok_or_else(|| ApiError::invalid("bad page cursor"))?)
                }
                _ => return Err(ApiError::invalid("bad page cursor")),
            });
            if self.union {
                params.push(Sql::from(kind));
                filter.push(format!("{key} {after} (?, ?, ?)"));
            } else {
                filter.push(format!("{key} {after} (?, ?)"));
            }
            params.push(Sql::from(id));
        }
        let filter = if filter.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", filter.join(" AND "))
        };
        let sql = format!(
            "SELECT kind, id, date, description, counterparty, amount, category_id, source_row_id
             FROM ({}) {filter} ORDER BY {order} LIMIT {}",
            self.sql,
            limit + 1
        );
        let mut stmt = conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(&params))?;
        let mut lines = Vec::with_capacity(limit);
        let mut last: Option<(Json, String, i64)> = None;
        let mut more = false;
        while let Some(r) = rows.next()? {
            if lines.len() == limit {
                more = true;
                break;
            }
            let kind: String = r.get(0)?;
            let id: i64 = r.get(1)?;
            let date: String = r.get(2)?;
            let description: String = r.get(3)?;
            let amount: i64 = r.get(5)?;
            let value = match sort.key {
                SortKey::Date => Json::from(date.clone()),
                SortKey::Amount => Json::from(amount),
                SortKey::Description => Json::from(description.clone()),
            };
            let ref_kind: RefKind = serde_json::from_value(Json::from(kind.clone()))?;
            let mut line = Line::new(ref_kind, id, description, amount);
            line.date = Some(date);
            line.counterparty = r.get(4)?;
            line.category_id = r.get(6)?;
            line.source_row_id = r.get(7)?;
            lines.push(line);
            last = Some((value, kind, id));
        }
        Ok((lines, last.filter(|_| more).map(|k| encode_cursor(&k))))
    }

    /// The page asked for, with match states on bank rows.
    pub fn respond(
        &self,
        conn: &Connection,
        biz: &Biz,
        title: &str,
        definition: Option<String>,
        view: View<'_>,
    ) -> ApiResult<RowPage> {
        let View { sort, search, page } = view;
        let search = search.map(str::trim).filter(|s| !s.is_empty());
        let (total_count, total) = match search {
            None => self.totals(conn)?,
            Some(search) => {
                let escaped = search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                let mut params = self.params.clone();
                let pattern = Sql::from(format!("%{escaped}%"));
                params.extend([pattern.clone(), pattern]);
                conn.query_row(
                    &format!(
                        "SELECT count(*), ifnull(sum(amount), 0) FROM ({})
                         WHERE description LIKE ? ESCAPE '\\' OR counterparty LIKE ? ESCAPE '\\'",
                        self.sql
                    ),
                    params_from_iter(&params),
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?
            }
        };
        let (mut lines, next_cursor) =
            self.page(conn, sort.unwrap_or(DEFAULT_SORT), search, page)?;
        match_states(conn, &mut lines)?;
        Ok(RowPage {
            title: title.into(),
            definition,
            rows: evidence(conn, biz, lines)?,
            total_count,
            total: Some(biz.money(total)),
            next_cursor,
            deposit_status: None,
        })
    }
}

/// Fill in the match state of the bank rows on a page. Money in takes its state from
/// `v_deposit_status`, the same as every figure about deposits.
fn match_states(conn: &Connection, lines: &mut [Line]) -> ApiResult<()> {
    let mut deposit = conn.prepare_cached(
        "SELECT state, difference_minor, explained_by FROM v_deposit_status WHERE id = ?1",
    )?;
    let mut matched = conn.prepare_cached(&format!(
        "SELECT max(CASE WHEN g.status IN {CONFIRMED} AND g.difference_minor = 0 THEN 3
                         WHEN g.status IN {CONFIRMED} THEN 2
                         WHEN g.status = 'proposed' THEN 1 ELSE 0 END)
         FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
         WHERE m.record_kind = 'bank_transaction' AND m.record_id = ?1"
    ))?;
    for line in lines.iter_mut().filter(|l| l.r#ref.kind == RefKind::BankTransaction) {
        let found: Option<(String, i64, Option<String>)> = deposit
            .query_row([line.r#ref.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        line.state = match found {
            Some((state, difference, by)) => {
                if let Some(kind) = by.filter(|k| k != "match") {
                    line.basis = Some(format!(
                        "{}: explained by what it is",
                        crate::matching::status::kind_label(&kind)
                    ));
                }
                Some(match state.as_str() {
                    "suggested" => StageState::Uncertain,
                    "unexplained" => StageState::Missing,
                    _ if difference != 0 => StageState::Partial,
                    _ => StageState::Matched,
                })
            }
            // Money out, and moves between your own accounts.
            None => match matched.query_row([line.r#ref.id], |r| r.get::<_, Option<i64>>(0))? {
                Some(3) => Some(StageState::Matched),
                Some(2) => Some(StageState::Partial),
                Some(1) => Some(StageState::Uncertain),
                _ => None,
            },
        };
    }
    Ok(())
}

/// Words typed by the owner as an FTS prefix query, or `None` if there is nothing to find.
fn fts_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(8)
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

const BANK_COLUMNS: &str = "'bank_transaction' AS kind, t.id AS id, t.posted_on AS date,
    t.description_raw AS description, t.counterparty_raw AS counterparty,
    t.amount_minor AS amount, t.category_id AS category_id, t.source_row_id AS source_row_id";

/// Bank rows matching a filter.
fn bank_rows(biz: &Biz, f: &TxnFilter) -> ApiResult<SqlRows> {
    let mut sql = format!(
        "SELECT {BANK_COLUMNS} FROM bank_transactions t WHERE t.business_id = ? AND t.currency = ?"
    );
    let mut params = vec![Sql::from(biz.id), Sql::from(biz.currency.clone())];
    if let Some(id) = f.account_id {
        sql.push_str(" AND t.account_id = ?");
        params.push(id.into());
    }
    match f.direction {
        Some(Direction::In) => sql.push_str(" AND t.amount_minor > 0"),
        Some(Direction::Out) => sql.push_str(" AND t.amount_minor < 0"),
        None => {}
    }
    if let Some(id) = f.category_id {
        sql.push_str(" AND t.category_id = ?");
        params.push(id.into());
    }
    for (date, op) in [(&f.date_from, ">="), (&f.date_to, "<=")] {
        if let Some(date) = date {
            crate::dates::parse_iso(date)?;
            sql.push_str(&format!(" AND t.posted_on {op} ?"));
            params.push(date.clone().into());
        }
    }
    for (amount, op) in [(f.amount_min_minor, ">="), (f.amount_max_minor, "<=")] {
        if let Some(amount) = amount {
            sql.push_str(&format!(" AND abs(t.amount_minor) {op} ?"));
            params.push(amount.into());
        }
    }
    if let Some(state) = f.match_state {
        let group = |condition: &str| {
            format!(
                "EXISTS (SELECT 1 FROM match_members m JOIN match_groups g
                         ON g.id = m.match_group_id WHERE m.record_kind = 'bank_transaction'
                         AND m.record_id = t.id AND {condition})"
            )
        };
        let confirmed = format!("g.status IN {CONFIRMED}");
        let deposit = |state: &str| {
            format!(
                "EXISTS (SELECT 1 FROM v_deposit_status v WHERE v.id = t.id AND v.state = '{state}')"
            )
        };
        let condition = match state {
            // Money in by the view; money out has no view, so by its matches.
            StageState::Matched => format!(
                "({} OR (NOT EXISTS (SELECT 1 FROM v_deposit_status v WHERE v.id = t.id) AND {}))",
                "EXISTS (SELECT 1 FROM v_deposit_status v WHERE v.id = t.id
                         AND v.state = 'confirmed' AND v.difference_minor = 0)",
                group(&format!("{confirmed} AND g.difference_minor = 0"))
            ),
            StageState::Partial => group(&format!("{confirmed} AND g.difference_minor <> 0")),
            StageState::Uncertain => {
                format!("{} AND NOT {}", group("g.status = 'proposed'"), group(&confirmed))
            }
            StageState::Missing => format!(
                "({} OR (NOT EXISTS (SELECT 1 FROM v_deposit_status v WHERE v.id = t.id) AND NOT {}))",
                deposit("unexplained"),
                group("g.status IN ('proposed','auto_confirmed','approved')")
            ),
            // A bank row has already landed.
            StageState::InTransit => "0".to_string(),
        };
        sql.push_str(&format!(" AND {condition}"));
    }
    if let Some(search) = f.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        match fts_query(search) {
            Some(q) => {
                sql.push_str(
                    " AND t.id IN (SELECT rowid FROM fts_bank_transactions
                                   WHERE fts_bank_transactions MATCH ?)",
                );
                params.push(q.into());
            }
            None => sql.push_str(" AND 0"),
        }
    }
    Ok(SqlRows { sql, params, union: false })
}

/// Money through the cash accounts between two dates, without moves between them. With a
/// direction the amounts are positive, so the total equals that side of the bar.
pub fn movement_rows(biz: &Biz, start: &str, end: &str, direction: Option<Direction>) -> SqlRows {
    let (amount, side) = match direction {
        Some(Direction::In) => ("t.amount_minor", " AND t.amount_minor > 0"),
        Some(Direction::Out) => ("-t.amount_minor", " AND t.amount_minor < 0"),
        None => ("t.amount_minor", ""),
    };
    let sql = format!(
        "SELECT 'bank_transaction' AS kind, t.id AS id, t.posted_on AS date,
                t.description_raw AS description, t.counterparty_raw AS counterparty,
                {amount} AS amount, t.category_id AS category_id,
                t.source_row_id AS source_row_id
         FROM bank_transactions t
         WHERE t.business_id = ? AND t.currency = ? AND t.posted_on BETWEEN ? AND ?
           AND t.account_id IN (SELECT id FROM accounts WHERE kind IN {CASH_ACCOUNTS}
                                AND is_active = 1)
           AND NOT {INTERNAL_TRANSFER}{side}"
    );
    let params = vec![
        Sql::from(biz.id),
        Sql::from(biz.currency.clone()),
        Sql::from(start.to_string()),
        Sql::from(end.to_string()),
    ];
    SqlRows { sql, params, union: false }
}

fn period_rows(biz: &Biz, sql: &str, selector: &PeriodSelector) -> ApiResult<(SqlRows, String)> {
    let period = resolve_period(Some(selector), biz.as_of)?;
    let params = vec![
        Sql::from(biz.id),
        Sql::from(biz.currency.clone()),
        Sql::from(period.start),
        Sql::from(period.end),
    ];
    Ok((SqlRows { sql: sql.into(), params, union: false }, period.label))
}

/// The records named, each with its effect on cash (bills owed are negative).
fn record_lines(conn: &Connection, biz: &Biz, refs: &[RecordRef]) -> ApiResult<Vec<Line>> {
    let mut out = Vec::with_capacity(refs.len());
    let bills = if refs.iter().any(|r| r.kind == RefKind::VendorBill) {
        crate::cash::items::bills(conn, biz)?
    } else {
        Vec::new()
    };
    for r in refs {
        // Each query yields date, description, counterparty, amount, category, source row.
        let sql = match r.kind {
            RefKind::BankTransaction => {
                "SELECT posted_on, description_raw, counterparty_raw, amount_minor, category_id,
                        source_row_id FROM bank_transactions WHERE id = ?1 AND business_id = ?2"
            }
            RefKind::Account => {
                "SELECT b.as_of_date, a.name || ' balance', a.institution, b.balance_minor, NULL,
                        b.source_row_id
                 FROM accounts a JOIN account_balances b ON b.account_id = a.id
                 WHERE a.id = ?1 AND a.business_id = ?2 AND b.as_of_date <= ?3
                 ORDER BY b.as_of_date DESC LIMIT 1"
            }
            RefKind::Payout => {
                "SELECT p.arrival_on, 'Payout ' || p.external_id, pr.name, p.amount_minor, NULL,
                        p.source_row_id
                 FROM payouts p JOIN processors pr ON pr.id = p.processor_id
                 WHERE p.id = ?1 AND p.business_id = ?2"
            }
            RefKind::BalanceEntry => {
                "SELECT e.occurred_date, ifnull(e.description, e.entry_type || ' ' || e.external_id),
                        pr.name, e.net_minor, NULL, e.source_row_id
                 FROM processor_balance_entries e JOIN processors pr ON pr.id = e.processor_id
                 WHERE e.id = ?1 AND e.business_id = ?2"
            }
            RefKind::Invoice => {
                "SELECT i.due_on, 'Invoice ' || i.number, c.name,
                        coalesce(nullif(i.amount_minor - ifnull((SELECT sum(a.amount_minor)
                            FROM invoice_allocations a WHERE a.invoice_id = i.id), 0), 0),
                            i.amount_minor),
                        NULL, i.source_row_id,
                        i.amount_minor > 0 AND i.amount_minor = ifnull((SELECT sum(a.amount_minor)
                            FROM invoice_allocations a WHERE a.invoice_id = i.id), 0)
                 FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
                 WHERE i.id = ?1 AND i.business_id = ?2"
            }
            RefKind::Sale => {
                "SELECT sold_date, 'Sale ' || external_id, NULL, total_minor, NULL, source_row_id
                 FROM sales WHERE id = ?1 AND business_id = ?2"
            }
            RefKind::Refund => {
                "SELECT refunded_date, 'Refund ' || external_id, NULL, -amount_minor, NULL,
                        source_row_id FROM refunds WHERE id = ?1 AND business_id = ?2"
            }
            RefKind::ProcessorFee => {
                "SELECT charged_on, original_name, NULL, -amount_minor, NULL, source_row_id
                 FROM processor_fees WHERE id = ?1 AND business_id = ?2"
            }
            RefKind::RecurringSeries => {
                "SELECT next_expected_on, display_name, NULL, -abs(last_minor), category_id, NULL
                 FROM recurring_series WHERE id = ?1 AND business_id = ?2"
            }
            RefKind::Assumption => {
                "SELECT anchor_date, label, NULL,
                        CASE WHEN kind IN ('payroll','rent','recurring_outflow')
                             THEN -abs(amount_minor) ELSE amount_minor END,
                        category_id, source_row_id
                 FROM forecast_assumptions WHERE id = ?1 AND business_id = ?2"
            }
            RefKind::VendorCredit => {
                "SELECT c.issued_on, trim('Vendor credit ' || ifnull(c.number, '')), v.name,
                        c.amount_minor - c.applied_minor, NULL, c.source_row_id
                 FROM vendor_credits c JOIN vendors v ON v.id = c.vendor_id
                 WHERE c.id = ?1 AND c.business_id = ?2"
            }
            RefKind::VendorBill => {
                if let Some(b) = bills.iter().find(|b| b.id == r.id) {
                    // What is still owed; a settled bill shows what it was for, marked paid.
                    let paid = b.unpaid == 0;
                    let owed = if paid { b.amount } else { b.unpaid };
                    let mut line = Line::new(r.kind, r.id, b.label(), -owed);
                    line.basis = paid.then(|| "Paid".into());
                    line.date = Some(b.due_on.to_string());
                    line.counterparty = Some(b.vendor.clone());
                    line.category_id = b.category_id;
                    line.source_row_id = Some(b.source_row_id);
                    out.push(line);
                }
                continue;
            }
            _ => continue,
        };
        let mut stmt = conn.prepare_cached(sql)?;
        let map = |row: &rusqlite::Row<'_>| {
            let amount: Option<i64> = row.get(3)?;
            let mut line = Line::new(r.kind, r.id, row.get(1)?, amount.unwrap_or(0));
            line.date = row.get(0)?;
            line.counterparty = row.get(2)?;
            line.category_id = row.get(4)?;
            line.source_row_id = row.get(5)?;
            // Only an invoice has a seventh column: whether it is settled.
            line.basis = row.get::<_, bool>(6).unwrap_or(false).then(|| "Paid".into());
            Ok(line)
        };
        let line = if r.kind == RefKind::Account {
            stmt.query_row(params![r.id, biz.id, biz.as_of.to_string()], map).optional()?
        } else {
            stmt.query_row(params![r.id, biz.id], map).optional()?
        };
        out.extend(line);
    }
    Ok(out)
}

/// Op `transactions_list`. Bank transactions, keyset paginated, sorted and filtered.
pub fn list(ctx: &Ctx, req: TransactionsListReq) -> ApiResult<RowPage> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let filter = req.filter.clone().unwrap_or_default();
        bank_rows(&biz, &filter)?.respond(
            c,
            &biz,
            "Bank transactions",
            None,
            View { sort: req.sort, search: None, page: req.page.as_ref() },
        )
    })
}

/// Op `rows_query`. The exact rows behind any figure (see RowSet). Each set is answered by
/// the module that computes the figure; the remaining arms are here.
pub fn rows_query(ctx: &Ctx, req: RowsQueryReq) -> ApiResult<RowPage> {
    use RowSet as S;
    ctx.db.read(|c| match &req.query {
        S::Payout { .. } => crate::matching::rows(c, &req),
        S::Fees { .. } | S::CardVolume { .. } => crate::fees::rows(c, &req),
        S::Category { .. } | S::Spending { .. } => crate::categories::rows(c, &req),
        S::ReceivablesBucket { .. } | S::CustomerInvoices { .. } => {
            crate::receivables::rows(c, &req)
        }
        S::VendorBills { .. } | S::Charges { .. } | S::Bills { .. } => crate::payables::rows(c, &req),
        S::RouteInvoices { .. } => crate::matching::invoice_rows(c, &req),
        S::Recurring { .. } => crate::recurring::rows(c, &req),
        // The home-screen figures are computed in `dashboard`, so their rows are too.
        S::CashAvailable
        | S::ComingIn
        | S::DueSoon { .. }
        | S::Unexplained { .. }
        | S::Explained { .. }
        | S::Deposits { .. }
        | S::OpenDeposits { .. } => crate::dashboard::rows(c, &req),
        S::CashMovement { start, end, direction } => {
            let biz = Biz::load(c, req.business_id)?;
            crate::dates::parse_iso(start)?;
            crate::dates::parse_iso(end)?;
            let title = match direction {
                Some(Direction::In) => "Money in",
                Some(Direction::Out) => "Money out",
                None => "Money in and out",
            };
            movement_rows(&biz, start, end, *direction).respond(
                c,
                &biz,
                title,
                Some("Bank rows of cash accounts, without moves between your own accounts.".into()),
                View::of(&req),
            )
        }
        S::BankTransactions { filter } => {
            let biz = Biz::load(c, req.business_id)?;
            bank_rows(&biz, filter)?.respond(
                c,
                &biz,
                "Bank transactions",
                None,
                View::of(&req),
            )
        }
        S::Sales { period } => {
            let biz = Biz::load(c, req.business_id)?;
            let (q, label) = period_rows(
                &biz,
                "SELECT 'sale' AS kind, id, sold_date AS date, 'Sale ' || external_id AS description,
                        NULL AS counterparty, total_minor AS amount, NULL AS category_id,
                        source_row_id
                 FROM sales WHERE business_id = ? AND currency = ? AND sold_date BETWEEN ? AND ?
                   AND status <> 'voided'",
                period,
            )?;
            let title = format!("Sales, {label}");
            q.respond(c, &biz, &title, None, View::of(&req),)
        }
        S::Refunds { period } => {
            let biz = Biz::load(c, req.business_id)?;
            let (q, label) = period_rows(
                &biz,
                "SELECT 'refund' AS kind, id, refunded_date AS date,
                        'Refund ' || external_id AS description, NULL AS counterparty,
                        amount_minor AS amount, NULL AS category_id, source_row_id
                 FROM refunds WHERE business_id = ? AND currency = ?
                   AND refunded_date BETWEEN ? AND ?",
                period,
            )?;
            let title = format!("Refunds, {label}");
            q.respond(c, &biz, &title, None, View::of(&req),)
        }
        S::BridgeStep { key, period } => {
            let biz = Biz::load(c, req.business_id)?;
            let mut p = resolve_period(Some(period), biz.as_of)?;
            p.end = p.end.min(biz.as_of.to_string());
            if key == "remainder" {
                return remainder_rows(c, &biz, period, &req);
            }
            let q = crate::cash::bridge::step_rows(&biz, key, &p.start, &p.end)
                .ok_or_else(|| ApiError::invalid("unknown bridge step"))?;
            let title = format!("Cash bridge: {}, {}", key.replace('_', " "), p.label);
            q.respond(c, &biz, &title, None, View::of(&req),)
        }
        S::Week { week_start } => {
            let biz = Biz::load(c, req.business_id)?;
            let start = crate::dates::week_start(crate::dates::parse_iso(week_start)?);
            let p = crate::cash::calendar::projection(c, &biz, None)?;
            let lines = crate::cash::calendar::week_items(c, &biz, &p, start)?
                .into_iter()
                .map(|i| {
                    let (kind, id) = i.r#ref.map_or((RefKind::Business, biz.id), |r| (r.kind, r.id));
                    let mut line = Line::new(kind, id, i.label, i.amount);
                    line.date = Some(i.date.to_string());
                    line.category_id = i.category_id;
                    line.source_row_id = i.source_row_id;
                    line.basis = Some(i.basis);
                    line
                })
                .collect();
            page_lines(c, &biz, &format!("Week of {}", crate::dates::short(start, biz.as_of)), None, lines, &req)
        }
        S::Records { refs } => {
            if refs.len() > 20_000 {
                return Err(ApiError::invalid("too many records at once"));
            }
            let biz = Biz::load(c, req.business_id)?;
            let lines = record_lines(c, &biz, refs)?;
            page_lines(c, &biz, "Records", None, lines, &req)
        }
    })
}

/// Op `rows_export`. Writes the set a page at a time, so its size does not matter to memory.
pub fn export(ctx: &Ctx, req: RowsExportReq) -> ApiResult<ExportResult> {
    let ledger = matches!(req.query, RowSet::BankTransactions { .. });
    let stem = if ledger { "transactions" } else { "records" };
    let stamp = crate::dates::now_utc().replace([':', '-'], "");
    let path =
        crate::support::export_path(ctx, req.dest_path.as_deref(), &format!("{stem}-{stamp}.csv"))?;
    let mut query = RowsQueryReq {
        business_id: req.business_id,
        query: req.query,
        sort: req.sort,
        search: req.search,
        page: Some(PageReq { cursor: None, limit: Some(500) }),
    };
    let mut page = rows_query(ctx, query.clone())?;
    // Written beside the target and moved into place, so a failure leaves no half file.
    let partial = path.with_extension("csv.partial");
    let written = (|| -> ApiResult<i64> {
        let mut out = BufWriter::new(File::create(&partial)?);
        out.write_all(
            b"Date,Description,Counterparty,Amount,Currency,Category,State,Source file,Row\r\n",
        )?;
        let mut rows = 0_i64;
        loop {
            for row in &page.rows {
                let source = row.sources.first();
                let cells = [
                    row.date.clone().unwrap_or_default(),
                    row.description.clone(),
                    row.counterparty.clone().unwrap_or_default(),
                    row.amount.format_plain(),
                    row.amount.currency.clone(),
                    row.category.as_ref().map_or_else(String::new, |c| c.name.clone()),
                    row.state_label.clone().unwrap_or_else(|| state_word(row.state).into()),
                    source.map_or_else(String::new, |s| s.file_name.clone()),
                    source.map_or_else(String::new, |s| s.row_number.to_string()),
                ];
                let line = cells.iter().map(|c| crate::support::csv_cell(c)).collect::<Vec<_>>();
                let line = line.join(",") + "\r\n";
                out.write_all(line.as_bytes())?;
                rows += 1;
            }
            let Some(cursor) = page.next_cursor.take() else { break };
            query.page = Some(PageReq { cursor: Some(cursor), limit: Some(500) });
            page = rows_query(ctx, query.clone())?;
        }
        out.flush()?;
        Ok(rows)
    })();
    let rows = written.inspect_err(|_| {
        std::fs::remove_file(&partial).ok();
    })?;
    std::fs::rename(&partial, &path)?;
    let bytes = i64::try_from(std::fs::metadata(&path)?.len()).unwrap_or(i64::MAX);
    Ok(crate::support::export_result(&path, bytes, Some(rows)))
}

fn state_word(state: Option<StageState>) -> &'static str {
    match state {
        Some(StageState::Matched) => "Matched",
        Some(StageState::Partial) => "Matched with a difference",
        Some(StageState::Uncertain) => "Suggested",
        Some(StageState::InTransit) => "On the way",
        Some(StageState::Missing) => "Not matched",
        None => "",
    }
}

/// The part of a balance change no imported row accounts for: a single derived line.
fn remainder_rows(
    conn: &Connection,
    biz: &Biz,
    period: &PeriodSelector,
    req: &RowsQueryReq,
) -> ApiResult<RowPage> {
    let mut lines = Vec::new();
    if let crate::api::types::Avail::Ok { data } =
        crate::cash::bridge::build(conn, biz, Some(period))?
    {
        for step in data.steps.iter().filter(|s| s.key == "remainder") {
            let mut line =
                Line::new(RefKind::Business, biz.id, step.label.clone(), step.amount.minor);
            line.date = Some(data.period.end.clone());
            line.basis = Some(step.explanation.clone());
            lines.push(line);
        }
    }
    page_lines(conn, biz, "Not explained by imported rows", None, lines, req)
}

/// Op `search`. Search across all record kinds.
pub fn search(ctx: &Ctx, req: SearchReq) -> ApiResult<SearchResults> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let limit = i64::from(req.limit.unwrap_or(8).clamp(1, 50));
        let text = req.query.trim();
        let Some(query) = fts_query(text) else {
            return Ok(SearchResults { query: req.query.clone(), groups: Vec::new() });
        };
        // A typed amount also finds rows of exactly that value.
        let amount = text
            .chars()
            .any(|ch| ch.is_ascii_digit())
            .then(|| Money::parse(text, &biz.currency, NumberStyle::Auto).ok())
            .flatten()
            .map(|m| m.minor.abs());
        // (kind, FTS table, columns: id, title, subtitle, amount, date; source table, amount column)
        let kinds: [(RefKind, &str, &str, &str, Option<&str>); 6] = [
            (
                RefKind::BankTransaction,
                "fts_bank_transactions",
                "r.id, r.description_raw,
                 (SELECT name FROM accounts WHERE id = r.account_id), r.amount_minor, r.posted_on",
                "bank_transactions",
                Some("amount_minor"),
            ),
            (
                RefKind::Invoice,
                "fts_invoices",
                "r.id, 'Invoice ' || r.number,
                 (SELECT name FROM customers WHERE id = r.customer_id), r.amount_minor,
                 r.issued_on",
                "customer_invoices",
                Some("amount_minor"),
            ),
            (
                RefKind::VendorBill,
                "fts_bills",
                "r.id, 'Bill ' || ifnull(r.number, 'without a number'),
                 (SELECT name FROM vendors WHERE id = r.vendor_id), r.amount_minor, r.issued_on",
                "vendor_bills",
                Some("amount_minor"),
            ),
            (RefKind::Vendor, "fts_vendors", "r.id, r.name, 'Vendor', NULL, NULL", "vendors", None),
            (
                RefKind::Customer,
                "fts_customers",
                "r.id, r.name, ifnull(r.email, 'Customer'), NULL, NULL",
                "customers",
                None,
            ),
            (
                RefKind::SourceFile,
                "fts_files",
                "r.id, r.name, 'Imported file', NULL, substr(r.imported_at, 1, 10)",
                "source_files",
                None,
            ),
        ];
        let mut groups = Vec::new();
        for (kind, fts, columns, table, amount_column) in kinds {
            let map = |r: &rusqlite::Row<'_>| {
                Ok(SearchHit {
                    r#ref: RecordRef { kind, id: r.get(0)? },
                    title: r.get(1)?,
                    subtitle: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    amount: r.get::<_, Option<i64>>(3)?.map(|m| biz.money(m)),
                    date: r.get(4)?,
                })
            };
            let mut hits: Vec<SearchHit> = c
                .prepare_cached(&format!(
                    "SELECT {columns} FROM {fts} f JOIN {table} r ON r.id = f.rowid
                     WHERE {fts} MATCH ?1 AND r.business_id = ?2
                     ORDER BY f.rowid DESC LIMIT ?3"
                ))?
                .query_map(params![query, biz.id, limit], map)?
                .collect::<Result<_, _>>()?;
            if let (Some(value), Some(column)) = (amount, amount_column) {
                let exact: Vec<SearchHit> = c
                    .prepare_cached(&format!(
                        "SELECT {columns} FROM {table} r
                         WHERE r.business_id = ?2 AND r.{column} IN (?1, -?1)
                         ORDER BY r.id DESC LIMIT ?3"
                    ))?
                    .query_map(params![value, biz.id, limit], map)?
                    .collect::<Result<_, _>>()?;
                for hit in exact.into_iter().rev() {
                    hits.retain(|h| h.r#ref != hit.r#ref);
                    hits.insert(0, hit);
                }
                hits.truncate(usize::try_from(limit).unwrap_or(8));
            }
            if !hits.is_empty() {
                groups.push(SearchGroup { kind, hits });
            }
        }
        Ok(SearchResults { query: req.query.clone(), groups })
    })
}
