//! Turn mapped cells into typed values. Original text is kept in `source_rows`; nothing is
//! guessed: an unreadable value rejects the row, an ambiguous one marks it needs-review.

use std::collections::BTreeMap;

use jiff::civil::{Date, date};
use jiff::tz::TimeZone;

use crate::api::types::{
    ColumnAssignment, FieldValue, ParseOptions, RowOutcome, RowReason, SourceKind,
};
use crate::dates::{DateOrder, parse_iso, parse_numeric};
use crate::error::{ApiError, ApiResult};
use crate::ingest::csv::RawRow;
use crate::ingest::profiles::{FieldType, TargetField, fields};
use crate::money::{Money, MoneyError, NumberStyle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Val {
    Text(String),
    Money(i64),
    /// Calendar date in the business time zone, and the full timestamp when the file had one.
    Date {
        date: String,
        at: Option<String>,
    },
    Micro(i64),
}

#[derive(Debug, Clone)]
pub struct Parsed {
    pub values: BTreeMap<&'static str, Val>,
    pub outcome: RowOutcome,
    pub reasons: Vec<RowReason>,
}

impl Parsed {
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(name) {
            Some(Val::Text(s)) => Some(s),
            _ => None,
        }
    }

    pub fn money(&self, name: &str) -> Option<i64> {
        match self.values.get(name) {
            Some(Val::Money(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn micro(&self, name: &str) -> Option<i64> {
        match self.values.get(name) {
            Some(Val::Micro(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn date(&self, name: &str) -> Option<&str> {
        match self.values.get(name) {
            Some(Val::Date { date, .. }) => Some(date),
            _ => None,
        }
    }

    pub fn at(&self, name: &str) -> Option<&str> {
        match self.values.get(name) {
            Some(Val::Date { at, .. }) => at.as_deref(),
            _ => None,
        }
    }

    pub fn fail(
        &mut self,
        outcome: RowOutcome,
        code: &str,
        message: impl Into<String>,
        field: Option<&str>,
    ) {
        // A rejection outranks a request for review.
        if self.outcome != RowOutcome::Rejected {
            self.outcome = outcome;
        }
        self.reasons.push(RowReason {
            code: code.into(),
            message: message.into(),
            field: field.map(String::from),
        });
    }
}

/// "Dec 1, 2026"; the text itself if it is not a stored date.
pub fn dated(date: &str) -> String {
    parse_iso(date).map_or_else(|_| date.to_string(), |d| d.strftime("%b %-d, %Y").to_string())
}

pub fn micro_text(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let (whole, frac) = (value.unsigned_abs() / 1_000_000, value.unsigned_abs() % 1_000_000);
    let frac = format!("{frac:06}");
    let frac = frac.trim_end_matches('0');
    if frac.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole}.{frac}") }
}

// ---- format inference ----

#[derive(Debug, Default, Clone)]
pub struct Evidence {
    day_first: bool,
    month_first: bool,
    comma_decimal: bool,
    dot_decimal: bool,
    /// An example date that could be read both ways.
    pub ambiguous_example: Option<String>,
}

/// The three parts of a numeric date whose year is last, such as `03/04/2026`.
fn year_last_parts(text: &str) -> Option<(u32, u32)> {
    let day = text.trim().split([' ', 'T']).next()?;
    let parts: Vec<&str> = day.split(['/', '-', '.']).collect();
    if parts.len() != 3 || parts[0].len() > 2 || !(parts[2].len() == 2 || parts[2].len() == 4) {
        return None;
    }
    Some((parts[0].parse().ok()?, parts[1].parse().ok()?))
}

impl Evidence {
    pub fn see_date(&mut self, text: &str) {
        if let Some((a, b)) = year_last_parts(text) {
            if a > 12 && b <= 12 {
                self.day_first = true;
            } else if b > 12 && a <= 12 {
                self.month_first = true;
            } else if a != b && a <= 12 && b <= 12 && self.ambiguous_example.is_none() {
                self.ambiguous_example = Some(text.trim().to_string());
            }
        }
    }

    pub fn see_number(&mut self, text: &str) {
        let digits: String =
            text.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
        let digits = digits.trim_matches(['.', ',']);
        let (dot, comma) = (digits.rfind('.'), digits.rfind(','));
        let decimals = |at: usize| digits.len() - at - 1;
        match (dot, comma) {
            (Some(d), Some(c)) if d > c => self.dot_decimal = true,
            (Some(_), Some(_)) => self.comma_decimal = true,
            (Some(d), None) if digits.matches('.').count() > 1 => {
                let _ = d;
                self.comma_decimal = true;
            }
            (None, Some(_)) if digits.matches(',').count() > 1 => self.dot_decimal = true,
            (Some(d), None) if decimals(d) != 3 => self.dot_decimal = true,
            (None, Some(c)) if decimals(c) != 3 => self.comma_decimal = true,
            _ => {}
        }
    }

    pub fn date_order(&self) -> Option<DateOrder> {
        match (self.day_first, self.month_first) {
            (true, false) => Some(DateOrder::Dmy),
            (false, true) => Some(DateOrder::Mdy),
            _ => None,
        }
    }

    pub fn number_style(&self) -> NumberStyle {
        match (self.comma_decimal, self.dot_decimal) {
            (true, false) => NumberStyle::CommaDecimal,
            (false, true) => NumberStyle::DotDecimal,
            _ => NumberStyle::Auto,
        }
    }
}

// ---- value parsing ----

fn month_number(word: &str) -> Option<i8> {
    const NAMES: [&str; 12] =
        ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let w = word.to_ascii_lowercase();
    let head = w.get(..3)?;
    if !w.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    NAMES.iter().position(|n| *n == head).map(|i| i as i8 + 1)
}

fn named_month_date(text: &str) -> Option<Date> {
    let parts: Vec<&str> = text.split([' ', ',', '-', '.']).filter(|p| !p.is_empty()).collect();
    let first = parts.first()?;
    let (m, d, y) = match month_number(first) {
        Some(m) => (m, *parts.get(1)?, *parts.get(2)?),
        None => (month_number(parts.get(1)?)?, *first, *parts.get(2)?),
    };
    let day: i8 = d.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok()?;
    let mut year: i16 = y.parse().ok()?;
    if (0..100).contains(&year) {
        year += 2000;
    }
    Date::new(year, m, day).ok()
}

#[derive(Debug)]
pub enum DateProblem {
    Invalid,
    /// Could be read two ways and the file does not settle it.
    Ambiguous(String),
}

/// `HH:MM[:SS]` with an optional AM or PM.
pub fn parse_time(text: &str) -> Option<String> {
    let t = text.trim().to_ascii_uppercase();
    let (body, pm) = if let Some(b) = t.strip_suffix("PM") {
        (b.trim(), Some(true))
    } else if let Some(b) = t.strip_suffix("AM") {
        (b.trim(), Some(false))
    } else {
        (t.as_str(), None)
    };
    let mut parts = body.split(':');
    let mut h: u8 = parts.next()?.parse().ok()?;
    let m: u8 = parts.next()?.parse().ok()?;
    let s: u8 = parts.next().map_or(Some(0), |p| p.split('.').next()?.parse().ok())?;
    match pm {
        Some(true) if h < 12 => h += 12,
        Some(false) if h == 12 => h = 0,
        _ => {}
    }
    (h < 24 && m < 60 && s < 61).then(|| format!("{h:02}:{m:02}:{s:02}"))
}

/// Parse a date or timestamp. A UTC time of day is moved into the business zone; a bare date or
/// an exact UTC midnight (a calendar date) is left as written.
pub fn parse_date(
    text: &str,
    order: Option<DateOrder>,
    utc: bool,
    zone: &TimeZone,
) -> Result<(String, Option<String>), DateProblem> {
    let t = text.trim();
    // A full timestamp with an offset.
    if t.len() > 10
        && (t.ends_with('Z') || t.get(10..).is_some_and(|r| r.contains('+')))
        && let Ok(ts) = t.replace(' ', "T").parse::<jiff::Timestamp>()
    {
        let local = ts.to_zoned_datetime(zone.clone());
        return Ok((
            local.date().to_string(),
            Some(local.strftime("%Y-%m-%dT%H:%M:%S").to_string()),
        ));
    }
    let (day_part, time_part) = match t.find(['T', ' ']) {
        Some(i) if t[..i].contains(['-', '/', '.']) => (&t[..i], Some(t[i + 1..].trim())),
        _ => (t, None),
    };
    let day = if day_part.len() >= 8
        && day_part.get(..4).is_some_and(|y| y.chars().all(|c| c.is_ascii_digit()))
        && day_part.contains(['-', '/', '.'])
    {
        parse_numeric(day_part, DateOrder::Ymd).map_err(|_| DateProblem::Invalid)?
    } else if day_part.len() == 8
        && day_part.chars().all(|c| c.is_ascii_digit())
        && day_part.starts_with("20")
    {
        let n = |a: usize, b: usize| day_part[a..b].parse::<i16>().unwrap_or(0);
        Date::new(n(0, 4), n(4, 6) as i8, n(6, 8) as i8).map_err(|_| DateProblem::Invalid)?
    } else if day_part.chars().any(|c| c.is_alphabetic()) || !day_part.contains(['-', '/', '.']) {
        let d = named_month_date(t).ok_or(DateProblem::Invalid)?;
        return Ok((d.to_string(), None));
    } else {
        let (a, b) = year_last_parts(day_part).ok_or(DateProblem::Invalid)?;
        let order = match order {
            Some(DateOrder::Ymd) | None if a == b => DateOrder::Mdy,
            Some(DateOrder::Ymd) | None if a > 12 => DateOrder::Dmy,
            Some(DateOrder::Ymd) | None if b > 12 => DateOrder::Mdy,
            Some(DateOrder::Ymd) | None => {
                let both = parse_numeric(day_part, DateOrder::Mdy)
                    .ok()
                    .zip(parse_numeric(day_part, DateOrder::Dmy).ok());
                return match both {
                    Some((us, eu)) => Err(DateProblem::Ambiguous(format!(
                        "\"{day_part}\" could be {} or {}. Choose whether the month or the day comes first.",
                        us.strftime("%-d %B %Y"),
                        eu.strftime("%-d %B %Y")
                    ))),
                    None => Err(DateProblem::Invalid),
                };
            }
            Some(o) => o,
        };
        parse_numeric(day_part, order).map_err(|_| DateProblem::Invalid)?
    };
    let Some(time) = time_part.and_then(parse_time) else { return Ok((day.to_string(), None)) };
    if utc && time != "00:00:00" {
        let parsed: Option<jiff::civil::DateTime> = format!("{day}T{time}").parse().ok();
        if let Some(local) = parsed
            .and_then(|dt| dt.to_zoned_datetime(TimeZone::UTC).ok())
            .map(|z| z.with_time_zone(zone.clone()))
        {
            return Ok((
                local.date().to_string(),
                Some(local.strftime("%Y-%m-%dT%H:%M:%S").to_string()),
            ));
        }
    }
    Ok((day.to_string(), Some(format!("{day}T{time}"))))
}

/// A decimal in millionths: quantities and sub-cent unit prices.
pub fn parse_micro(text: &str, style: NumberStyle) -> Result<i64, MoneyError> {
    let cleaned: String = text.chars().filter(|c| !matches!(c, '$' | '€' | '£' | ' ')).collect();
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, cleaned.as_str()),
    };
    let decimal = match style {
        NumberStyle::DotDecimal => '.',
        NumberStyle::CommaDecimal => ',',
        NumberStyle::Auto => match (body.rfind('.'), body.rfind(',')) {
            (Some(d), Some(c)) if c > d => ',',
            (None, Some(c))
                if body.len() - c - 1 == 3
                    && body.matches(',').count() == 1
                    && !body.starts_with("0,") =>
            {
                return Err(MoneyError::Ambiguous(text.into()));
            }
            (None, Some(_)) if body.matches(',').count() == 1 => ',',
            _ => '.',
        },
    };
    let grouping = if decimal == '.' { ',' } else { '.' };
    let body = body.replace(grouping, "");
    let (int, frac) = body.split_once(decimal).unwrap_or((&body, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (int.is_empty() && frac.is_empty()) || !digits(int) || !digits(frac) {
        return Err(MoneyError::Invalid(text.into()));
    }
    let frac = frac.trim_end_matches('0');
    if frac.len() > 6 {
        return Err(MoneyError::TooPrecise(text.into()));
    }
    let whole: i64 =
        if int.is_empty() { 0 } else { int.parse().map_err(|_| MoneyError::Overflow)? };
    let part: i64 = format!("{frac:0<6}").parse().map_err(|_| MoneyError::Overflow)?;
    let value = whole
        .checked_mul(1_000_000)
        .and_then(|v| v.checked_add(part))
        .ok_or(MoneyError::Overflow)?;
    Ok(if negative { -value } else { value })
}

// ---- row ----

pub struct Normalizer {
    pub kind: SourceKind,
    /// Field definition and the column index it reads.
    columns: Vec<(&'static TargetField, usize)>,
    pub currency: String,
    pub order: Option<DateOrder>,
    pub style: NumberStyle,
    zone: TimeZone,
    width: usize,
}

impl Normalizer {
    pub fn new(
        kind: SourceKind,
        header: &[String],
        mapping: &[ColumnAssignment],
        options: &ParseOptions,
        currency: &str,
        zone: TimeZone,
    ) -> ApiResult<Self> {
        let mut columns = Vec::new();
        for assignment in mapping {
            let Some(column) = &assignment.column else { continue };
            let Some(def) = fields(kind).iter().find(|f| f.name == assignment.field) else {
                return Err(ApiError::invalid(format!(
                    "\"{}\" is not a field of this file type",
                    assignment.field
                )));
            };
            let Some(index) = header.iter().position(|h| h == column) else {
                return Err(ApiError::invalid(format!(
                    "the file has no column called \"{column}\""
                )));
            };
            columns.push((def, index));
        }
        Ok(Self {
            kind,
            columns,
            currency: currency.to_string(),
            order: options.date_order,
            style: options.number_style.unwrap_or_default(),
            zone,
            width: header.len(),
        })
    }

    pub fn has(&self, field: &str) -> bool {
        self.columns.iter().any(|(f, _)| f.name == field)
    }

    /// Required fields with no column. A file missing one cannot be imported.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut missing: Vec<&str> = fields(self.kind)
            .iter()
            .filter(|f| f.required && !self.has(f.name))
            .map(|f| f.label)
            .collect();
        if matches!(self.kind, SourceKind::BankCsv | SourceKind::CardCsv)
            && !["amount", "debit", "credit"].iter().any(|f| self.has(f))
        {
            missing.push("Amount (or Money in and Money out)");
        }
        missing
    }

    /// First pass: collect evidence about date order and number style.
    pub fn observe(&self, row: &RawRow, evidence: &mut Evidence) {
        for &(def, i) in &self.columns {
            let Some(cell) = row.cells.get(i).filter(|c| !c.is_empty()) else { continue };
            match def.ty {
                FieldType::Date => evidence.see_date(cell),
                FieldType::Money | FieldType::Micro => evidence.see_number(cell),
                FieldType::Text => {}
            }
        }
    }

    pub fn settle(&mut self, evidence: &Evidence) {
        if self.order.is_none_or(|o| o == DateOrder::Ymd) {
            self.order = evidence.date_order();
        }
        if self.style == NumberStyle::Auto {
            self.style = evidence.number_style();
        }
    }

    /// Lines that repeat totals at the foot of an export.
    fn is_summary(&self, row: &RawRow) -> bool {
        let first =
            row.cells.iter().find(|c| !c.is_empty()).map(|c| c.to_lowercase()).unwrap_or_default();
        let labelled = [
            "total",
            "totals",
            "grand total",
            "beginning balance",
            "ending balance",
            "opening balance",
            "closing balance",
        ]
        .iter()
        .any(|w| first.trim_end_matches(':') == *w);
        let has_date =
            self.columns.iter().filter(|(f, _)| f.ty == FieldType::Date).any(|&(_, i)| {
                row.cells.get(i).is_some_and(|c| c.chars().any(|x| x.is_ascii_digit()))
            });
        labelled && !has_date
    }

    /// What was read from a row, in the order of the file's columns, written for reading.
    /// The cells themselves travel beside this, untouched.
    pub fn shown(&self, parsed: &Parsed) -> Vec<FieldValue> {
        let mut columns = self.columns.clone();
        columns.sort_by_key(|&(_, i)| i);
        columns
            .iter()
            .filter_map(|(def, _)| {
                let value = match parsed.values.get(def.name)? {
                    Val::Text(s) => s.clone(),
                    Val::Money(m) => Money::new(*m, &self.currency).to_string(),
                    Val::Date { date, .. } => dated(date),
                    Val::Micro(q) => micro_text(*q),
                };
                Some(FieldValue { field: def.name.to_string(), value })
            })
            .collect()
    }

    pub fn parse(&self, row: &RawRow) -> Parsed {
        let mut p =
            Parsed { values: BTreeMap::new(), outcome: RowOutcome::Accepted, reasons: Vec::new() };
        if self.is_summary(row) {
            p.fail(
                RowOutcome::Skipped,
                "summary_line",
                "A total or balance line, not a transaction.",
                None,
            );
            return p;
        }
        if row.cells.len() != self.width
            && (row.cells.len() < self.width
                || row.cells[self.width..].iter().any(|c| !c.is_empty()))
        {
            p.fail(
                RowOutcome::Rejected,
                "column_count",
                format!("This line has {} values but the header has {} columns. Check for a stray separator or quote.", row.cells.len(), self.width),
                None,
            );
            return p;
        }
        for &(def, i) in &self.columns {
            let cell = row.cells.get(i).map_or("", |c| c.trim());
            if cell.is_empty()
                || (def.ty != FieldType::Text && matches!(cell, "-" | "--" | "n/a" | "N/A"))
            {
                continue;
            }
            match def.ty {
                FieldType::Text => {
                    p.values.insert(def.name, Val::Text(cell.to_string()));
                }
                FieldType::Money => match Money::parse(cell, &self.currency, self.style) {
                    Ok(m) => {
                        p.values.insert(def.name, Val::Money(m.minor));
                    }
                    Err(e) => number_problem(&mut p, def, e),
                },
                FieldType::Micro => match parse_micro(cell, self.style) {
                    Ok(v) => {
                        p.values.insert(def.name, Val::Micro(v));
                    }
                    Err(e) => number_problem(&mut p, def, e),
                },
                FieldType::Date => {
                    let utc = matches!(
                        self.kind,
                        SourceKind::StripeBalance
                            | SourceKind::StripePayments
                            | SourceKind::StripeRefunds
                            | SourceKind::StripeDisputes
                            | SourceKind::StripePayouts
                    );
                    // Arrival and availability are calendar dates, never shifted.
                    let utc = utc && matches!(def.name, "created");
                    match parse_date(cell, self.order, utc, &self.zone) {
                        Ok((date, at)) if plausible(&date) => {
                            p.values.insert(def.name, Val::Date { date, at });
                        }
                        Ok(_) | Err(DateProblem::Invalid) => p.fail(
                            RowOutcome::Rejected,
                            "bad_date",
                            format!("{}: \"{cell}\" is not a date.", def.label),
                            Some(def.name),
                        ),
                        Err(DateProblem::Ambiguous(m)) => {
                            p.fail(RowOutcome::NeedsReview, "ambiguous_date", m, Some(def.name));
                        }
                    }
                }
            }
        }
        for def in fields(self.kind) {
            let failed = p.reasons.iter().any(|r| r.field.as_deref() == Some(def.name));
            if def.required && !p.values.contains_key(def.name) && !failed {
                p.fail(
                    RowOutcome::Rejected,
                    "missing_value",
                    format!("{} is empty.", def.label),
                    Some(def.name),
                );
            }
        }
        p
    }
}

fn plausible(iso: &str) -> bool {
    iso.parse::<Date>().is_ok_and(|d| d >= date(1990, 1, 1) && d <= date(2100, 12, 31))
}

fn number_problem(p: &mut Parsed, def: &TargetField, e: MoneyError) {
    let outcome = if matches!(e, MoneyError::Ambiguous(_)) {
        RowOutcome::NeedsReview
    } else {
        RowOutcome::Rejected
    };
    let code = if outcome == RowOutcome::NeedsReview { "ambiguous_number" } else { "bad_number" };
    p.fail(outcome, code, format!("{}: {e}.", def.label), Some(def.name));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro() {
        assert_eq!(parse_micro("0.6477", NumberStyle::Auto), Ok(647_700));
        assert_eq!(parse_micro("50", NumberStyle::Auto), Ok(50_000_000));
        assert_eq!(parse_micro("1.234,5", NumberStyle::Auto), Ok(1_234_500_000));
        assert!(parse_micro("1,234", NumberStyle::Auto).is_err());
        assert_eq!(micro_text(-1_500_000), "-1.5");
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("9:05 PM").as_deref(), Some("21:05:00"));
        assert_eq!(parse_time("12:00:01 AM").as_deref(), Some("00:00:01"));
        assert_eq!(parse_time("25:00"), None);
    }
}
