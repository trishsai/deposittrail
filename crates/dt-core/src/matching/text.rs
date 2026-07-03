//! Bank-text normalisation, the US banking calendar and bounded subset sums.

use jiff::ToSpan;
use jiff::civil::{Date, Weekday, date};

/// Lower case, punctuation to spaces, single-spaced, padded with one space on each side so a
/// phrase can be found on word boundaries with `contains`.
pub fn normalize(text: &str) -> String {
    let mut out = String::from(" ");
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

pub fn words(normalized: &str) -> impl Iterator<Item = &str> {
    normalized.split(' ').filter(|w| !w.is_empty())
}

/// Words that never identify a company on their own.
const LEGAL: &[&str] = &["inc", "llc", "ltd", "co", "corp", "company", "the", "and", "of"];
const GENERIC: &[&str] = &[
    "hotel",
    "cafe",
    "market",
    "group",
    "grocery",
    "events",
    "shop",
    "bakery",
    "restaurant",
    "club",
    "services",
    "service",
    "foods",
    "supply",
    "store",
    "house",
    "kitchen",
    "coffee",
    "catering",
    "transfer",
    "deposit",
    "payment",
    "paid",
    "check",
];

/// Every word of a name that must appear for the text to name it in full.
pub fn full_words(name: &str) -> Vec<String> {
    words(&normalize(name)).filter(|w| !LEGAL.contains(w)).map(str::to_string).collect()
}

/// Words distinctive enough that one of them hints at the name.
pub fn hint_words(name: &str) -> Vec<String> {
    full_words(name)
        .into_iter()
        .filter(|w| w.len() >= 4 && !GENERIC.contains(&w.as_str()))
        .collect()
}

/// The part of a bank description that stays the same between payments by one payer: words
/// without digits, minus banking filler. Empty when nothing distinctive is left.
pub fn payer_text(description: &str) -> String {
    const FILLER: &[&str] = &[
        "ach", "transfer", "deposit", "payment", "credit", "debit", "pmt", "xfer", "wire",
        "online", "mobile", "from", "to", "ref", "id",
    ];
    let norm = normalize(description);
    words(&norm)
        .filter(|w| !w.chars().any(|c| c.is_ascii_digit()) && !FILLER.contains(w))
        .collect::<Vec<_>>()
        .join(" ")
}

fn nth_weekday(year: i16, month: i8, weekday: Weekday, nth: i8) -> Option<Date> {
    date(year, month, 1).nth_weekday_of_month(nth, weekday).ok()
}

/// US Federal Reserve holidays. A holiday on Sunday is observed on Monday.
fn is_bank_holiday(d: Date) -> bool {
    let year = d.year();
    let fixed = [(1, 1), (6, 19), (7, 4), (11, 11), (12, 25)];
    let observed = fixed.iter().any(|&(m, day)| {
        let h = date(year, m, day);
        d == h && h.weekday() != Weekday::Sunday
            || h.weekday() == Weekday::Sunday && h.checked_add(1.day()).ok() == Some(d)
    });
    observed
        || [
            nth_weekday(year, 1, Weekday::Monday, 3),
            nth_weekday(year, 2, Weekday::Monday, 3),
            nth_weekday(year, 5, Weekday::Monday, -1),
            nth_weekday(year, 9, Weekday::Monday, 1),
            nth_weekday(year, 10, Weekday::Monday, 2),
            nth_weekday(year, 11, Weekday::Thursday, 4),
        ]
        .contains(&Some(d))
}

pub fn is_business_day(d: Date) -> bool {
    !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday) && !is_bank_holiday(d)
}

fn step(d: Date, days: i64) -> Date {
    d.checked_add(days.days()).unwrap_or(d)
}

/// Move `n` business days forward (or back, when negative).
pub fn add_business_days(mut d: Date, n: i64) -> Date {
    let dir = n.signum();
    let mut left = n.abs();
    while left > 0 {
        let next = step(d, dir);
        if next == d {
            break;
        }
        d = next;
        if is_business_day(d) {
            left -= 1;
        }
    }
    d
}

/// Business days after `from` up to and including `to`; zero when `to` is not later.
pub fn business_days_after(from: Date, to: Date) -> i64 {
    let mut d = from;
    let mut n = 0;
    while d < to {
        d = step(d, 1);
        if is_business_day(d) {
            n += 1;
        }
    }
    n
}

/// A payout expected before this date is at least `late` (one or more) business days late on
/// `today`.
pub fn late_cutoff(today: Date, late: i64) -> Date {
    let mut d = today;
    while !is_business_day(d) {
        d = step(d, -1);
    }
    add_business_days(d, -(late - 1))
}

pub const MAX_ITEMS: usize = 40;
pub const MAX_PARTS: usize = 6;
pub const MAX_SOLUTIONS: usize = 6;
const NODE_BUDGET: u32 = 60_000;

pub struct Subsets {
    /// Index sets, each of at least two items, that sum exactly to the target.
    pub found: Vec<Vec<usize>>,
    /// False when a cap stopped the search: there may be other combinations.
    pub complete: bool,
}

/// Combinations of 2 to [`MAX_PARTS`] positive values that sum to `target`, searching at most
/// [`MAX_ITEMS`] values (the first ones given) and a fixed number of steps.
pub fn subsets(values: &[i64], target: i64) -> Subsets {
    let mut order: Vec<usize> =
        (0..values.len().min(MAX_ITEMS)).filter(|&i| values[i] > 0 && values[i] < target).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(values[i]), i));
    let mut suffix = vec![0i64; order.len() + 1];
    for i in (0..order.len()).rev() {
        suffix[i] = suffix[i + 1].saturating_add(values[order[i]]);
    }
    let mut search = Search {
        values,
        order,
        suffix,
        picked: Vec::new(),
        out: Subsets { found: Vec::new(), complete: values.len() <= MAX_ITEMS },
        nodes: 0,
    };
    search.run(0, target);
    search.out
}

struct Search<'a> {
    values: &'a [i64],
    order: Vec<usize>,
    suffix: Vec<i64>,
    picked: Vec<usize>,
    out: Subsets,
    nodes: u32,
}

impl Search<'_> {
    fn run(&mut self, from: usize, left: i64) {
        for i in from..self.order.len() {
            if self.suffix[i] < left || self.out.found.len() >= MAX_SOLUTIONS {
                if self.out.found.len() >= MAX_SOLUTIONS {
                    self.out.complete = false;
                }
                return;
            }
            self.nodes += 1;
            if self.nodes > NODE_BUDGET {
                self.out.complete = false;
                return;
            }
            let index = self.order[i];
            let value = self.values[index];
            if value > left {
                continue;
            }
            self.picked.push(index);
            if value == left {
                if self.picked.len() >= 2 {
                    let mut found = self.picked.clone();
                    found.sort_unstable();
                    self.out.found.push(found);
                }
            } else if self.picked.len() < MAX_PARTS {
                self.run(i + 1, left - value);
            }
            self.picked.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banking_calendar() {
        // Saturday batch sent Sunday: Monday is business day one.
        assert_eq!(add_business_days(date(2026, 12, 13), 1), date(2026, 12, 14));
        // Thanksgiving 2026 is 26 November; Veterans Day is 11 November.
        assert!(!is_business_day(date(2026, 11, 26)));
        assert!(!is_business_day(date(2026, 11, 11)));
        // 4 July 2027 is a Sunday, so Monday the 5th is the holiday.
        assert!(!is_business_day(date(2027, 7, 5)));
        assert_eq!(business_days_after(date(2026, 12, 14), date(2026, 12, 17)), 3);
        assert_eq!(late_cutoff(date(2026, 12, 17), 1), date(2026, 12, 17));
        assert_eq!(late_cutoff(date(2026, 12, 17), 3), date(2026, 12, 15));
    }

    #[test]
    fn subsets_find_every_combination_or_say_so() {
        let s = subsets(&[124_000, 390_000, 86_550, 131_225, 685_000], 341_775);
        assert_eq!(s.found, vec![vec![0, 2, 3]]);
        assert!(s.complete);
        let many = subsets(&[100; 30], 300);
        assert_eq!(many.found.len(), MAX_SOLUTIONS);
        assert!(!many.complete);
        assert!(subsets(&[5, 5], 3).found.is_empty());
        assert!(!subsets(&[1; MAX_ITEMS + 1], 1_000).complete);
    }
}
