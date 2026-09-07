//! Calendar helpers. Dates cross the API as `YYYY-MM-DD` strings.
//!
//! Analysis code takes `as_of` as a parameter and never reads the clock.

use jiff::civil::{Date, date};
use jiff::{Timestamp, ToSpan, tz::TimeZone};

use crate::error::{ApiError, ApiResult};

/// `YYYY-MM-DD`.
pub type IsoDate = String;

/// Field order of a numeric date column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "types.ts")]
pub enum DateOrder {
    Mdy,
    Dmy,
    Ymd,
}

pub fn parse_iso(text: &str) -> ApiResult<Date> {
    text.parse::<Date>()
        .map_err(|_| ApiError::invalid(format!("\"{text}\" is not a date (use YYYY-MM-DD)")))
}

pub fn iso(d: Date) -> IsoDate {
    d.to_string()
}

pub fn add_days(d: Date, days: i64) -> ApiResult<Date> {
    d.checked_add(days.days()).map_err(|_| ApiError::invalid("date is out of range"))
}

pub fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map(|s| i64::from(s.get_days())).unwrap_or(0)
}

/// First and last day of the month containing `d`.
/// "Tuesday, December 22", with the year only when it is not `today`'s. For sentences.
pub fn spoken(d: Date, today: Date) -> String {
    let year = if d.year() == today.year() { String::new() } else { format!(", {}", d.year()) };
    format!("{}{year}", d.strftime("%A, %B %-d"))
}

/// "Dec 22", with the year only when it is not `today`'s. For titles and short lines.
pub fn short(d: Date, today: Date) -> String {
    let year = if d.year() == today.year() { String::new() } else { format!(", {}", d.year()) };
    format!("{}{year}", d.strftime("%b %-d"))
}

/// [`spoken`] for a stored date; the text itself if it is not one.
pub fn spoken_iso(date: &str, today: Date) -> String {
    parse_iso(date).map_or_else(|_| date.to_string(), |d| spoken(d, today))
}

/// [`short`] for a stored date; the text itself if it is not one.
pub fn short_iso(date: &str, today: Date) -> String {
    parse_iso(date).map_or_else(|_| date.to_string(), |d| short(d, today))
}

/// A range in words: "December 2026" for a whole month, "Dec 1 to Dec 17, 2026" otherwise.
pub fn span(start: Date, end: Date) -> String {
    let full = |d: Date| d.strftime("%b %-d, %Y").to_string();
    if start.year() <= 1900 && end.year() >= 9999 {
        "All time".into()
    } else if (start, end) == month_bounds(start) {
        start.strftime("%B %Y").to_string()
    } else if start == end {
        full(start)
    } else if start.year() == end.year() {
        format!("{} to {}", start.strftime("%b %-d"), full(end))
    } else {
        format!("{} to {}", full(start), full(end))
    }
}

/// "1 invoice", "3 invoices".
pub fn counted(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn month_bounds(d: Date) -> (Date, Date) {
    (d.first_of_month(), d.last_of_month())
}

/// Monday of the week containing `d`.
pub fn week_start(d: Date) -> Date {
    let back = i64::from(d.weekday().to_monday_zero_offset());
    add_days(d, -back).unwrap_or(d)
}

pub fn time_zone(name: &str) -> ApiResult<TimeZone> {
    TimeZone::get(name).map_err(|_| ApiError::invalid(format!("unknown time zone \"{name}\"")))
}

/// Today in a business time zone. Only `business::as_of` should need this.
pub fn today_in(zone: &str) -> ApiResult<Date> {
    Ok(Timestamp::now().to_zoned_datetime(time_zone(zone)?).date())
}

/// Current instant as RFC 3339 UTC, for record bookkeeping (not for analysis).
pub fn now_utc() -> String {
    Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Parse `1/31/2026`, `31.01.2026`, `2026-01-31` and similar using a known field order.
/// Two-digit years mean 20xx. A time part after a space or `T` is ignored.
pub fn parse_numeric(text: &str, order: DateOrder) -> ApiResult<Date> {
    let bad = || ApiError::invalid(format!("\"{text}\" is not a date"));
    let day_part = text.trim().split([' ', 'T']).next().unwrap_or_default();
    let parts: Vec<i16> = day_part
        .split(['/', '-', '.'])
        .map(|p| p.parse::<i16>().map_err(|_| bad()))
        .collect::<ApiResult<_>>()?;
    let [a, b, c] = parts[..] else { return Err(bad()) };
    let (mut y, m, d) = match order {
        DateOrder::Ymd => (a, b, c),
        DateOrder::Mdy => (c, a, b),
        DateOrder::Dmy => (c, b, a),
    };
    if (0..100).contains(&y) {
        y += 2000;
    }
    let (m, d) = (i8::try_from(m).map_err(|_| bad())?, i8::try_from(d).map_err(|_| bad())?);
    if !(1..=12).contains(&m) || d < 1 || d > date(y, m.max(1), 1).days_in_month() {
        return Err(bad());
    }
    Ok(date(y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_orders() {
        let want = date(2026, 1, 31);
        assert_eq!(parse_numeric("1/31/26", DateOrder::Mdy).ok(), Some(want));
        assert_eq!(parse_numeric("31.01.2026", DateOrder::Dmy).ok(), Some(want));
        assert_eq!(parse_numeric("2026-01-31T10:00:00", DateOrder::Ymd).ok(), Some(want));
        assert!(parse_numeric("2/30/2026", DateOrder::Mdy).is_err());
        assert!(parse_numeric("13/1/2026", DateOrder::Mdy).is_err());
    }

    #[test]
    fn weeks() {
        assert_eq!(week_start(date(2026, 12, 17)), date(2026, 12, 14));
        assert_eq!(days_between(date(2026, 12, 17), date(2026, 12, 24)), 7);
    }
}
