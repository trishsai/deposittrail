//! Helpers every package needs so that figures, periods, paging and source links behave the
//! same way everywhere. Owner: architect (complete; additive changes only).

use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jiff::ToSpan;
use jiff::civil::{Date, date};
use rusqlite::{Connection, params_from_iter};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::api::types::{
    Drill, PageReq, Period, PeriodKind, PeriodSelector, Region, RowSet, RowsQueryReq, SourceRef,
};
use crate::dates::{add_days, iso, parse_iso};
use crate::error::{ApiError, ApiResult};

impl Drill {
    pub fn new(op: &str, args: serde_json::Value) -> Self {
        Self { op: op.into(), args }
    }

    /// The standard drill: `rows_query` over a named row set.
    pub fn rows(business_id: i64, query: RowSet) -> Self {
        let req = RowsQueryReq { business_id, query, sort: None, search: None, page: None };
        // Serialising plain wire types cannot fail.
        Self::new("rows_query", serde_json::to_value(req).unwrap_or_default())
    }
}

/// Source links for a set of `source_rows` ids, keyed by id.
pub fn source_refs(conn: &Connection, ids: &[i64]) -> ApiResult<HashMap<i64, SourceRef>> {
    let mut out = HashMap::with_capacity(ids.len());
    for chunk in ids.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut stmt = conn.prepare(&format!(
            "SELECT source_row_id, file_id, file_name, row_number, page, region_json
             FROM v_sources WHERE source_row_id IN ({marks})"
        ))?;
        let rows = stmt.query_map(params_from_iter(chunk), |r| {
            let region: Option<String> = r.get(5)?;
            Ok(SourceRef {
                source_row_id: r.get(0)?,
                file_id: r.get(1)?,
                file_name: r.get(2)?,
                row_number: r.get(3)?,
                page: r.get(4)?,
                region: region.and_then(|s| serde_json::from_str::<Region>(&s).ok()),
            })
        })?;
        for row in rows {
            let row = row?;
            out.insert(row.source_row_id, row);
        }
    }
    Ok(out)
}

/// Turn a selector into inclusive dates. Month and quarter run to their calendar end.
pub fn resolve_period(selector: Option<&PeriodSelector>, as_of: Date) -> ApiResult<Period> {
    let default = PeriodSelector { kind: PeriodKind::Month, anchor: None, start: None, end: None };
    let s = selector.unwrap_or(&default);
    let anchor = s.anchor.as_deref().map(parse_iso).transpose()?.unwrap_or(as_of);
    let (start, end, label) = match s.kind {
        PeriodKind::Month => {
            (anchor.first_of_month(), anchor.last_of_month(), anchor.strftime("%B %Y").to_string())
        }
        PeriodKind::Quarter => {
            let q = (anchor.month() - 1) / 3;
            let start = date(anchor.year(), q * 3 + 1, 1);
            let end = date(anchor.year(), q * 3 + 3, 1).last_of_month();
            (start, end, format!("Q{} {}", q + 1, anchor.year()))
        }
        PeriodKind::Last30 => (add_days(anchor, -29)?, anchor, "Last 30 days".into()),
        PeriodKind::Last90 => (add_days(anchor, -89)?, anchor, "Last 90 days".into()),
        PeriodKind::Year => {
            let start = anchor
                .checked_sub(1.year())
                .map_err(|_| ApiError::invalid("date is out of range"))?;
            (add_days(start, 1)?, anchor, "Last 12 months".into())
        }
        PeriodKind::All => (date(1900, 1, 1), date(9999, 12, 31), "All time".into()),
        PeriodKind::Custom => {
            let (Some(a), Some(b)) = (&s.start, &s.end) else {
                return Err(ApiError::invalid("a custom period needs a start and an end"));
            };
            let (a, b) = (parse_iso(a)?, parse_iso(b)?);
            if a > b {
                return Err(ApiError::invalid("the period ends before it starts"));
            }
            (a, b, format!("{a} to {b}"))
        }
    };
    Ok(Period { start: iso(start), end: iso(end), label })
}

/// Page size: default 100, at most 500.
pub fn page_limit(page: Option<&PageReq>) -> usize {
    page.and_then(|p| p.limit).unwrap_or(100).clamp(1, 500) as usize
}

/// Keyset cursors are the last row's sort key, opaque to the UI.
pub fn encode_cursor<T: Serialize>(key: &T) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(key).unwrap_or_default())
}

pub fn decode_cursor<T: DeserializeOwned>(page: Option<&PageReq>) -> ApiResult<Option<T>> {
    let Some(cursor) = page.and_then(|p| p.cursor.as_deref()) else { return Ok(None) };
    let bytes = URL_SAFE_NO_PAD.decode(cursor).map_err(|_| ApiError::invalid("bad page cursor"))?;
    serde_json::from_slice(&bytes).map(Some).map_err(|_| ApiError::invalid("bad page cursor"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods() {
        let as_of = date(2026, 12, 17);
        let p = |kind| {
            let s = PeriodSelector { kind, anchor: None, start: None, end: None };
            resolve_period(Some(&s), as_of).map(|p| (p.start, p.end)).ok()
        };
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(p(PeriodKind::Month), pair("2026-12-01", "2026-12-31"));
        assert_eq!(p(PeriodKind::Quarter), pair("2026-10-01", "2026-12-31"));
        assert_eq!(p(PeriodKind::Last30), pair("2026-11-18", "2026-12-17"));
        assert_eq!(p(PeriodKind::Year), pair("2025-12-18", "2026-12-17"));
        assert_eq!(p(PeriodKind::Custom), None);
    }

    #[test]
    fn cursors_round_trip() {
        let page = PageReq { cursor: Some(encode_cursor(&("2026-01-01", 7i64))), limit: None };
        let back: Option<(String, i64)> = decode_cursor(Some(&page)).ok().flatten();
        assert_eq!(back, Some(("2026-01-01".to_string(), 7)));
    }
}
