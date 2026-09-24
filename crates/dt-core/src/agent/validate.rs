//! Reject anything a model says that the data does not support, and anything it may not
//! propose.
//!
//! Model text is checked sentence by sentence. Every amount, date, rate and identifier in a
//! sentence must appear in a tool result; otherwise the whole sentence is dropped. Amounts,
//! dates and rates are taken only from structured fields, never from free text in imported
//! files, so a number planted in a bank description cannot become "evidence".

use std::collections::{BTreeSet, HashSet};

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::api::types::{
    BillDecideReq, BillDuplicateReq, CategoryAssignReq, MatchDecideReq, NoteReq, PromiseRecordReq,
    RecurringClassifyReq, SnoozeReq,
};
use crate::error::{ApiError, ApiResult};

/// Ops an investigation may propose. Each still needs `action_decide` from the owner.
pub const PROPOSABLE_OPS: &[&str] = &[
    "match_approve",
    "match_reject",
    "bill_approve",
    "bill_mark_duplicate",
    "exception_note",
    "exception_resolve",
    "exception_snooze",
    "recurring_classify",
    "category_assign",
    "promise_record",
];

/// Fields written by other people or files. Their numbers are not evidence.
const FREE_TEXT: &[&str] = &[
    "description_raw",
    "counterparty_raw",
    "counterparty_norm",
    "description",
    "payer_name_raw",
    "note",
    "notes",
    "reason",
    "summary",
    "title",
    "reasons_json",
    "region_json",
    "vendor",
    "customer",
    "label",
];

/// Everything a model is allowed to quote.
#[derive(Debug, Default, Clone)]
pub struct Grounding {
    /// Absolute amounts in minor units.
    money: BTreeSet<i64>,
    dates: BTreeSet<Date>,
    /// Rates in parts per million.
    ppm: BTreeSet<i64>,
    /// Plain numbers: counts, quantities, ids. Stored as canonical decimals.
    numbers: HashSet<String>,
    /// Lower-case identifiers such as `inv-1048`.
    ids: HashSet<String>,
    /// What `can_we_pay` answered: `yes`, `tight`, `no` or `unknown`.
    verdicts: BTreeSet<String>,
}

fn canonical_decimal(text: &str) -> String {
    let t = text.replace(',', "");
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { &t };
    let t = t.trim_start_matches('0');
    if t.is_empty() || t.starts_with('.') { format!("0{t}") } else { t.to_string() }
}

fn from_micro(v: i64) -> String {
    canonical_decimal(&format!(
        "{}.{:06}",
        v.unsigned_abs() / 1_000_000,
        v.unsigned_abs() % 1_000_000
    ))
}

fn identifiers(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
        .map(|w| w.trim_matches(['-', '_']))
        .filter(|w| w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(char::is_alphabetic))
        .map(str::to_lowercase)
}

impl Grounding {
    pub fn money(&mut self, minor: i64) {
        self.money.insert(minor.saturating_abs());
    }

    pub fn date(&mut self, d: Date) {
        self.dates.insert(d);
    }

    pub fn ppm(&mut self, ppm: i64) {
        self.ppm.insert(ppm.saturating_abs());
    }

    pub fn number(&mut self, text: &str) {
        self.numbers.insert(canonical_decimal(text));
    }

    /// An identifier the app itself shows, such as an invoice number.
    pub fn identifier(&mut self, text: &str) {
        self.ids.insert(text.to_lowercase());
        self.ids.extend(identifiers(text));
        if text.chars().all(|c| c.is_ascii_digit()) && !text.is_empty() {
            self.number(text);
        }
    }

    /// Add the amounts, dates, rates and numbers in a sentence the app itself wrote. Never
    /// for text that carries words from an imported file. Dates written without a year are
    /// taken as the one nearest `as_of`.
    pub fn app_sentence(&mut self, text: &str, as_of: Date) {
        let w = words(text);
        for (i, word) in w.iter().enumerate() {
            let number = word.trim_start_matches(['$', '€', '£', '-', '−']);
            if let Some(rate) = number.strip_suffix('%') {
                let (whole, frac) = rate.split_once('.').unwrap_or((rate, ""));
                if let Ok(scaled) = format!("{whole}{frac}").replace(',', "").parse::<i64>()
                    && frac.len() <= 4
                {
                    self.ppm(scaled * 10_i64.pow(4 - frac.len() as u32));
                }
            } else if is_plain_number(number) {
                let looks_like_money = word.starts_with(['$', '€', '£', '−'])
                    || number.split_once('.').is_some_and(|p| p.1.len() == 2);
                match decimal_cents(number).filter(|_| looks_like_money) {
                    Some(cents) => self.money(cents),
                    None => self.number(number),
                }
            } else if let Some(month) = month_of(word) {
                let day = w.get(i + 1).and_then(|d| day_of(d));
                let year = w.get(i + 2).and_then(|y| year_of(y));
                let Some(day) = day else { continue };
                let years = year.map_or_else(
                    || vec![as_of.year() - 1, as_of.year(), as_of.year() + 1],
                    |y| vec![y],
                );
                let nearest = years
                    .into_iter()
                    .filter_map(|y| Date::new(y, month, day).ok())
                    .min_by_key(|d| as_of.until(*d).map_or(i32::MAX, |s| s.get_days().abs()));
                if let Some(date) = nearest {
                    self.date(date);
                }
            }
        }
    }

    /// Add what a tool result contains, deciding by field name what each value is.
    pub fn absorb(&mut self, key: &str, value: &Value) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    // Totals are keyed by column name, so the rule below covers them.
                    self.absorb(k, v);
                }
            }
            Value::Array(list) => list.iter().for_each(|v| self.absorb(key, v)),
            Value::Number(n) => {
                let Some(i) = n.as_i64() else { return };
                if key.ends_with("_minor") {
                    self.money(i);
                } else if key.ends_with("_ppm") {
                    self.ppm(i);
                } else if key.ends_with("_micro") {
                    self.numbers.insert(from_micro(i));
                } else if key != "priority_score" {
                    self.numbers.insert(i.unsigned_abs().to_string());
                }
            }
            Value::String(s) if key == "answer" => {
                self.verdicts.insert(s.clone());
            }
            Value::String(s) => {
                if let Some(d) = s.get(..10).and_then(|d| d.parse::<Date>().ok()) {
                    if !FREE_TEXT.contains(&key) {
                        self.date(d);
                    }
                } else if FREE_TEXT.contains(&key) {
                    self.ids.extend(identifiers(s));
                } else {
                    self.identifier(s);
                }
            }
            _ => {}
        }
    }

    fn has_date(&self, year: Option<i16>, month: i8, day: i8) -> bool {
        self.dates
            .iter()
            .any(|d| d.month() == month && d.day() == day && year.is_none_or(|y| d.year() == y))
    }
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const WEEKDAYS: [&str; 7] =
    ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const NUMBER_WORDS: [&str; 29] = [
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "half",
    "quarter",
];

/// A day written as a word cannot be checked against the data.
const ORDINAL_WORDS: [&str; 22] = [
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
    "thirtieth",
    "thirty-first",
];

fn is_ordinal_word(word: &str) -> bool {
    ORDINAL_WORDS.contains(&word.rsplit('-').next().unwrap_or(word))
}

fn month_of(word: &str) -> Option<i8> {
    let w = word.to_lowercase();
    let i = MONTHS.iter().position(|m| {
        *m == w
            || (w.len() == 3 && *m != "may" && m.starts_with(&w))
            || (w == "sept" && *m == "september")
    })?;
    i8::try_from(i + 1).ok()
}

/// `12`, `12th`, `1st`.
fn day_of(word: &str) -> Option<i8> {
    let digits = ["st", "nd", "rd", "th"].iter().find_map(|s| word.strip_suffix(s)).unwrap_or(word);
    if digits.len() > 2 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|d| (1..=31).contains(d))
}

fn year_of(word: &str) -> Option<i16> {
    (word.len() == 4 && word.starts_with("20")).then(|| word.parse().ok()).flatten()
}

/// Words of a sentence with surrounding punctuation removed, keeping `$`, `%` and `-` signs.
fn words(sentence: &str) -> Vec<String> {
    sentence
        .replace(
            ['(', ')', '[', ']', '"', '“', '”', '*', '`', '#', '=', '+', '~', '<', '>', '|'],
            " ",
        )
        .replace(['—', '–'], " ")
        .split_whitespace()
        .map(|w| {
            w.trim_matches(['.', ',', ';', ':', '!', '?', '\'', '’', '-', '−'])
                .trim_end_matches("'s")
                .trim_end_matches("’s")
                .to_string()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn decimal_cents(text: &str) -> Option<i64> {
    let t = text.replace(',', "");
    let (whole, frac) = t.split_once('.').unwrap_or((&t, ""));
    if whole.is_empty()
        || frac.len() > 2
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    format!("{whole}{frac:0<2}").parse().ok()
}

fn is_plain_number(text: &str) -> bool {
    !text.is_empty()
        && text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.')
}

/// Whether a sentence says the opposite of what `can_we_pay` answered.
fn contradicts(words: &[String], g: &Grounding) -> bool {
    if g.verdicts.is_empty() {
        return false;
    }
    let said = format!(" {} ", words.join(" ").replace('’', "'"));
    let any = |phrases: &[&str]| phrases.iter().any(|p| said.contains(p));
    let negated = any(&[" not ", " cannot ", " can't ", " no "]);
    let yes = words.first().is_some_and(|w| w == "yes")
        || (!negated
            && any(&[
                " can pay ",
                " can safely pay ",
                " can afford ",
                " is safe to pay ",
                " safe to pay ",
                " enough to pay ",
                " comfortably ",
            ]));
    let no = words.first().is_some_and(|w| w == "no")
        || any(&[
            " cannot pay ",
            " can't pay ",
            " can not pay ",
            " cannot afford ",
            " can't afford ",
            " not enough ",
            " do not pay ",
            " don't pay ",
            " not safe to pay ",
        ]);
    let only = |v: &str| g.verdicts.iter().all(|x| x == v);
    (yes && !only("yes")) || (no && !only("no"))
}

/// Whether every checkable fact in one sentence is supported.
pub fn supported(sentence: &str, g: &Grounding) -> bool {
    let lower = sentence.to_lowercase();
    // Links and addresses have no place in an explanation of the owner's own records.
    if lower.contains("http") || lower.contains("www.") || sentence.contains('@') {
        return false;
    }
    // Digits in other scripts and fraction characters would slip past the checks below.
    if sentence.chars().any(|c| c.is_numeric() && !c.is_ascii_digit()) {
        return false;
    }
    let w = words(sentence);
    let low: Vec<String> = w.iter().map(|x| x.to_lowercase()).collect();
    if contradicts(&low, g) {
        return false;
    }
    let mut used = vec![false; w.len()];

    for i in 0..w.len() {
        let next = low.get(i + 1).map(String::as_str).unwrap_or("");
        // Amounts and rates written in words cannot be checked, so they are not allowed.
        if ["hundred", "thousand", "million", "billion", "grand"]
            .iter()
            .any(|m| low[i].split('-').any(|p| p.trim_end_matches('s') == *m))
        {
            return false;
        }
        let last_part = low[i].rsplit('-').next().unwrap_or("");
        if NUMBER_WORDS.contains(&last_part)
            && ["dollar", "dollars", "cents", "percent", "pounds"].contains(&next)
        {
            return false;
        }
        if let Some(day) = WEEKDAYS.iter().position(|d| low[i] == *d) {
            // A weekday must be the weekday of some date in the evidence.
            if !g
                .dates
                .iter()
                .any(|d| usize::from(d.weekday().to_monday_zero_offset() as u8) == day)
            {
                return false;
            }
        }
        let Some(month) = month_of(&w[i]) else { continue };
        // "May" is only a month when a day or year sits next to it.
        let after = w.get(i + 1).and_then(|x| day_of(x).map(|d| (d, i + 1)));
        let before =
            i.checked_sub(1).and_then(|j| day_of(&w[j]).filter(|_| !used[j]).map(|d| (d, j)));
        if let Some((day, at)) = after.or(before) {
            let year = w.get(i.max(at) + 1).and_then(|x| year_of(x));
            if !g.has_date(year, month, day) {
                return false;
            }
            used[at] = true;
            if year.is_some() {
                used[i.max(at) + 1] = true;
            }
        } else if let Some(year) = w.get(i + 1).and_then(|x| year_of(x)) {
            if !g.dates.iter().any(|d| d.month() == month && d.year() == year) {
                return false;
            }
            used[i + 1] = true;
        } else if is_ordinal_word(next)
            || (i >= 2 && low[i - 1] == "of" && is_ordinal_word(&low[i - 2]))
        {
            return false;
        }
    }

    for i in 0..w.len() {
        if used[i] || !w[i].chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        if !token_supported(&w, i, g) {
            return false;
        }
    }
    true
}

fn token_supported(w: &[String], i: usize, g: &Grounding) -> bool {
    let raw = w[i].as_str();
    let next = w.get(i + 1).map(|x| x.to_lowercase()).unwrap_or_default();
    let prev = i.checked_sub(1).map(|j| w[j].to_lowercase()).unwrap_or_default();
    let bare = raw.trim_start_matches(['-', '−']);

    // Dates: 2026-12-12, 12/12, 12/12/2026.
    if let Ok(d) = bare.parse::<Date>() {
        return g.dates.contains(&d);
    }
    if bare.contains('/') {
        let parts: Vec<&str> = bare.split('/').collect();
        let num = |s: &str| s.parse::<i16>().ok();
        let month = parts.first().and_then(|s| num(s)).and_then(|v| i8::try_from(v).ok());
        let day = parts.get(1).and_then(|s| num(s)).and_then(|v| i8::try_from(v).ok());
        let year = parts.get(2).and_then(|s| num(s)).map(|y| if y < 100 { y + 2000 } else { y });
        return matches!((month, day), (Some(m), Some(d)) if parts.len() <= 3 && g.has_date(year, m, d));
    }

    // Rates.
    let percent = raw.ends_with('%') || next == "percent" || next == "percentage";
    if percent {
        let number = bare.trim_end_matches('%');
        let (whole, frac) = number.split_once('.').unwrap_or((number, ""));
        if !is_plain_number(number) || frac.len() > 4 {
            return false;
        }
        let Ok(scaled) = format!("{whole}{frac}").replace(',', "").parse::<i64>() else {
            return false;
        };
        // One percent is 10,000 ppm; compare at the precision that was written.
        let unit = 10_i64.pow(4 - frac.len() as u32);
        return g.ppm.iter().any(|p| (p + unit / 2) / unit == scaled);
    }

    // Money.
    let currency = bare.starts_with('$')
        || bare.starts_with('€')
        || bare.starts_with('£')
        || ["dollars", "usd"].contains(&next.as_str())
        || ["usd", "$"].contains(&prev.as_str());
    let number = bare.trim_start_matches(['$', '€', '£', '-', '−']);
    if currency {
        if !is_plain_number(number) {
            return false;
        }
        if let Some(cents) = decimal_cents(number) {
            return g.money.contains(&cents);
        }
        // Unit prices such as $0.6477.
        return g.numbers.contains(&canonical_decimal(number));
    }
    if is_plain_number(number) {
        if g.numbers.contains(&canonical_decimal(number)) {
            return true;
        }
        let looks_like_money =
            number.contains(',') || number.split_once('.').is_some_and(|p| p.1.len() == 2);
        if looks_like_money {
            return decimal_cents(number).is_some_and(|c| g.money.contains(&c));
        }
        return year_of(number).is_some_and(|y| g.dates.iter().any(|d| d.year() == y))
            || g.ids.contains(number);
    }
    // Ordinals such as "3rd".
    if let Some(day) = day_of(number) {
        return g.numbers.contains(&day.to_string()) || g.dates.iter().any(|d| d.day() == day);
    }
    // Identifiers. A token that mixes digits and letters must be one that is in the data.
    g.ids.contains(&number.to_lowercase())
        || identifiers(number).all(|id| g.ids.contains(&id)) && identifiers(number).next().is_some()
}

/// Split prose into sentences without breaking on "Co." or decimal points.
pub fn sentences(text: &str) -> Vec<String> {
    const ABBREVIATIONS: [&str; 10] =
        ["co", "inc", "ltd", "dr", "mr", "ms", "mrs", "st", "vs", "approx"];
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c != '\n' {
            current.push(c);
        }
        let boundary = c == '\n'
            || (matches!(c, '.' | '!' | '?')
                && chars.get(i + 1).is_none_or(|n| n.is_whitespace())
                && {
                    let word = current.trim_end_matches(['.', '!', '?']);
                    let word = word.rsplit(char::is_whitespace).next().unwrap_or("").to_lowercase();
                    !(c == '.'
                        && (ABBREVIATIONS.contains(&word.as_str())
                            || word.len() == 1 && word.chars().all(char::is_alphabetic)))
                });
        if boundary {
            let done = current.trim().to_string();
            if !done.is_empty() {
                out.push(done);
            }
            current.clear();
        }
    }
    let done = current.trim().to_string();
    if !done.is_empty() {
        out.push(done);
    }
    out
}

pub struct Filtered {
    pub text: String,
    pub kept: usize,
    pub removed: usize,
}

/// Keep only supported sentences.
pub fn filter(text: &str, g: &Grounding) -> Filtered {
    let mut kept = Vec::new();
    let mut removed = 0;
    for s in sentences(text) {
        if supported(&s, g) {
            kept.push(s);
        } else {
            removed += 1;
        }
    }
    Filtered { kept: kept.len(), text: kept.join(" "), removed }
}

fn exists(conn: &Connection, table: &str, business_id: i64, id: i64) -> ApiResult<()> {
    // `table` is always a literal from `check_action`.
    conn.query_row(
        &format!("SELECT 1 FROM {table} WHERE business_id = ?1 AND id = ?2"),
        [business_id, id],
        |_| Ok(()),
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("the record this change refers to"))
}

fn parse<T: serde::de::DeserializeOwned>(op: &str, args: &Value) -> ApiResult<T> {
    serde_json::from_value(args.clone()).map_err(|e| ApiError::invalid(format!("{op}: {e}")))
}

/// What a proposed change is about, after checking it is allowed, well formed and refers only
/// to this business's records.
pub struct Checked {
    pub subject_kind: &'static str,
    pub subject_id: i64,
    pub summary: String,
}

pub fn check_action(
    conn: &Connection,
    business_id: i64,
    op: &str,
    args: &Value,
) -> ApiResult<Checked> {
    if !PROPOSABLE_OPS.contains(&op) {
        return Err(ApiError::invalid(format!("\"{op}\" cannot be proposed")));
    }
    if args.get("business_id").and_then(Value::as_i64) != Some(business_id) {
        return Err(ApiError::invalid("the change belongs to a different business"));
    }
    let name = |sql: &str, id: i64| -> ApiResult<String> {
        Ok(conn.query_row(sql, [id], |r| r.get::<_, String>(0)).optional()?.unwrap_or_default())
    };
    let (subject_kind, table, subject_id) = match op {
        "match_approve" | "match_reject" => {
            let r: MatchDecideReq = parse(op, args)?;
            ("match_group", "match_groups", r.match_group_id)
        }
        "bill_approve" => {
            let r: BillDecideReq = parse(op, args)?;
            ("vendor_bill", "vendor_bills", r.bill_id)
        }
        "bill_mark_duplicate" => {
            let r: BillDuplicateReq = parse(op, args)?;
            exists(conn, "vendor_bills", business_id, r.duplicate_of)?;
            ("vendor_bill", "vendor_bills", r.bill_id)
        }
        "exception_note" | "exception_resolve" => {
            let r: NoteReq = parse(op, args)?;
            ("exception", "exception_cases", r.id)
        }
        "exception_snooze" => {
            let r: SnoozeReq = parse(op, args)?;
            ("exception", "exception_cases", r.id)
        }
        "recurring_classify" => {
            let r: RecurringClassifyReq = parse(op, args)?;
            ("recurring_series", "recurring_series", r.series_id)
        }
        "category_assign" => {
            let r: CategoryAssignReq = parse(op, args)?;
            exists(conn, "categories", business_id, r.category_id)?;
            let Some(first) = r.refs.first() else {
                return Err(ApiError::invalid("nothing to categorize"));
            };
            for x in &r.refs {
                if x.kind != crate::api::types::RefKind::BankTransaction {
                    return Err(ApiError::invalid(
                        "only bank transactions can be categorized here",
                    ));
                }
                exists(conn, "bank_transactions", business_id, x.id)?;
            }
            ("bank_transaction", "bank_transactions", first.id)
        }
        "promise_record" => {
            let r: PromiseRecordReq = parse(op, args)?;
            ("invoice", "customer_invoices", r.invoice_id)
        }
        _ => return Err(ApiError::invalid(format!("\"{op}\" cannot be proposed"))),
    };
    exists(conn, table, business_id, subject_id)?;
    let summary = match op {
        "match_approve" => format!("Approve proposed match {subject_id}"),
        "match_reject" => format!("Reject proposed match {subject_id}"),
        "bill_approve" => format!(
            "Approve bill {} for payment (this does not pay it)",
            name(
                "SELECT COALESCE(number, 'without a number') FROM vendor_bills WHERE id = ?1",
                subject_id
            )?
        ),
        "bill_mark_duplicate" => format!(
            "Mark bill {} as a copy, so it is not counted twice",
            name(
                "SELECT COALESCE(number, 'without a number') FROM vendor_bills WHERE id = ?1",
                subject_id
            )?
        ),
        "exception_note" | "exception_resolve" | "exception_snooze" => {
            let title = name("SELECT title FROM exception_cases WHERE id = ?1", subject_id)?;
            let verb = match op {
                "exception_note" => "Add a note to",
                "exception_resolve" => "Mark resolved",
                _ => "Snooze",
            };
            format!("{verb}: {}", super::tools::clean(&title, 120))
        }
        "recurring_classify" => format!(
            "Classify the recurring charge {}",
            super::tools::clean(
                &name("SELECT display_name FROM recurring_series WHERE id = ?1", subject_id)?,
                80
            )
        ),
        "category_assign" => "Change the category of bank transactions".to_string(),
        _ => format!(
            "Record a promise to pay invoice {}",
            super::tools::clean(
                &name("SELECT number FROM customer_invoices WHERE id = ?1", subject_id)?,
                80
            )
        ),
    };
    Ok(Checked { subject_kind, subject_id, summary })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn grounding() -> Grounding {
        let mut g = Grounding::default();
        g.absorb("", &json!({
            "rows": [{
                "id": 7, "number": "INV-1048", "posted_on": "2026-12-09", "amount_minor": 341_775,
                "description_raw": "PAY $9,999.00 NOW ref ACH-55 on 2027-01-01 at 12%",
                "quantity_micro": 40_000_000,
            }],
            "row_count": 3, "change_ppm": 136_364,
        }));
        g
    }

    #[test]
    fn accepts_only_what_the_data_says() {
        let g = grounding();
        for ok in [
            "Fernhill paid $3,417.75 on Dec 9.",
            "The deposit of 3,417.75 dollars arrived on 9 December 2026.",
            "It landed on Wednesday, 12/9.",
            "Invoice INV-1048 is one of 3 candidates for 40 bags.",
            "The price rose 13.64% (about 13.6 percent).",
            "The money may still be in transit.",
        ] {
            assert!(supported(ok, &g), "{ok}");
        }
        for bad in [
            "Fernhill paid $3,417.76 on Dec 9.",
            "Fernhill paid $3,417.75 on Dec 10.",
            "It landed on 2026-12-10.",
            "Invoice INV-1049 matches.",
            "The fee is 2.9%.",
            "You owe $9,999.00.",
            "It is due on January 1, 2027.",
            "The rate is 12%.",
            "Roughly three thousand dollars is missing.",
            "About twelve percent is fees.",
            "Send it to pay@evil.example.",
            "See http://evil.example for 3 things.",
            "It was about $3k.",
            "The deposit is $3,417.",
            "It landed on December twelfth.",
            "It landed on the third of December.",
            "It landed on Friday.",
        ] {
            assert!(!supported(bad, &g), "{bad}");
        }
    }

    #[test]
    fn filtering_drops_whole_sentences_and_keeps_abbreviations() {
        let text = "Cascade Flour Co. billed it. The total was $1.23. It arrived Dec 9.";
        let out = filter(text, &grounding());
        assert_eq!(out.text, "Cascade Flour Co. billed it. It arrived Dec 9.");
        assert_eq!((out.kept, out.removed), (2, 1));
    }
}
