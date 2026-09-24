//! The days, amounts, delays and percentages in a question. Where a reading would be a
//! guess, the answer is that it could not be read.

use jiff::civil::{Date, Weekday};

use crate::dates::{add_days, week_start};
use crate::money::{Money, NumberStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said<T> {
    Nothing,
    Is(T),
    /// Something was meant and it cannot be read with certainty.
    Unclear,
}

/// Words split on spaces, lower case, without the punctuation around them.
fn tokens(question: &str) -> Vec<String> {
    question
        .to_lowercase()
        .replace('’', "'")
        .split_whitespace()
        .map(|w| {
            w.trim_matches(['?', '!', ',', ';', ':', '(', ')', '"', '\''])
                .trim_end_matches('.')
                .trim_end_matches("'s")
                .to_string()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn number(word: &str) -> Option<i64> {
    const WORDS: [&str; 12] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()) {
        return word.parse().ok();
    }
    match word {
        "a" | "an" => Some(1),
        _ => WORDS.iter().position(|w| *w == word).and_then(|i| i64::try_from(i + 1).ok()),
    }
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" | "mon" => Weekday::Monday,
        "tuesday" | "tue" | "tues" => Weekday::Tuesday,
        "wednesday" => Weekday::Wednesday,
        "thursday" | "thu" | "thur" | "thurs" => Weekday::Thursday,
        "friday" | "fri" | "firday" | "friady" => Weekday::Friday,
        "saturday" => Weekday::Saturday,
        "sunday" => Weekday::Sunday,
        _ => return None,
    })
}

fn month(word: &str) -> Option<i8> {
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
    let i = MONTHS.iter().position(|m| {
        *m == word
            || (word.len() == 3 && m.starts_with(word))
            || (word == "sept" && *m == "september")
    })?;
    i8::try_from(i + 1).ok()
}

/// A month named in the question. "May" on its own is more often the verb.
pub fn month_named(question: &str) -> Option<i8> {
    let t = tokens(question);
    let found = |i: usize| month(&t[i]).filter(|m| *m != 5 || i > 0 && t[i - 1] == "in");
    (0..t.len()).find_map(found)
}

/// `22`, `22nd`.
fn day_of_month(word: &str) -> Option<i8> {
    let digits = ["st", "nd", "rd", "th"].iter().find_map(|s| word.strip_suffix(s)).unwrap_or(word);
    if digits.is_empty() || digits.len() > 2 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|d| (1..=31).contains(d))
}

/// The words of the question that name a day, and the day. A weekday is the next one after
/// today; a day of a month without a year is the next one from today.
pub fn day(question: &str, as_of: Date) -> (Said<Date>, Vec<usize>) {
    let t = tokens(question);
    let at = |i: usize| t.get(i).map_or("", String::as_str);
    let ahead = |n: i64| add_days(as_of, n).map_or(Said::Unclear, Said::Is);
    // The next time a month and day come round; a written year is kept as written.
    let month_day = |m: i8, d: i8, year: Option<i16>| -> Said<Date> {
        let made = |y: i16| Date::new(y, m, d).ok();
        let found = match year {
            Some(y) => made(y),
            None => made(as_of.year()).filter(|x| *x >= as_of).or_else(|| made(as_of.year() + 1)),
        };
        found.map_or(Said::Unclear, Said::Is)
    };
    let year_at = |i: usize| {
        let w = at(i);
        (w.len() == 4 && w.starts_with("20")).then(|| w.parse::<i16>().ok()).flatten()
    };
    for i in 0..t.len() {
        let w = at(i);
        if w == "today" || w == "tonight" {
            return (Said::Is(as_of), vec![i]);
        }
        if w == "tomorrow" || w == "tmrw" || w == "tomorow" || w == "tommorow" {
            let after = i >= 1 && at(i - 1) == "after";
            return (ahead(if after { 2 } else { 1 }), vec![i]);
        }
        if w == "next" && at(i + 1) == "week" {
            let monday = add_days(week_start(as_of), 7).map_or(Said::Unclear, Said::Is);
            return (monday, vec![i, i + 1]);
        }
        if let Some(wanted) = weekday(w) {
            let gap = i64::from(wanted.to_monday_zero_offset())
                - i64::from(as_of.weekday().to_monday_zero_offset());
            let gap = (gap + 6).rem_euclid(7) + 1;
            return (ahead(gap), vec![i]);
        }
        if w.len() == 10
            && let Ok(d) = w.parse::<Date>()
        {
            return (Said::Is(d), vec![i]);
        }
        let parts: Vec<&str> = w.split('/').collect();
        if (2..=3).contains(&parts.len()) && parts.iter().all(|p| number(p).is_some()) {
            let n: Vec<i64> = parts.iter().filter_map(|p| number(p)).collect();
            let year = n.get(2).map(|y| if *y < 100 { y + 2000 } else { *y });
            let said = match (i8::try_from(n[0]), i8::try_from(n[1])) {
                (Ok(m), Ok(d)) => month_day(m, d, year.and_then(|y| i16::try_from(y).ok())),
                _ => Said::Unclear,
            };
            return (said, vec![i]);
        }
        if let Some(m) = month(w) {
            if let Some(d) = day_of_month(at(i + 1)) {
                let year = year_at(i + 2);
                let mut used = vec![i, i + 1];
                used.extend(year.map(|_| i + 2));
                return (month_day(m, d, year), used);
            }
            let back = if i >= 2 && at(i - 1) == "of" { 2 } else { 1 };
            if let Some(j) = i.checked_sub(back)
                && let Some(d) = day_of_month(at(j))
            {
                let year = year_at(i + 1);
                let mut used = vec![j, i];
                used.extend(year.map(|_| i + 1));
                return (month_day(m, d, year), used);
            }
        }
        if w == "the"
            && let Some(d) = day_of_month(at(i + 1))
            && at(i + 1).ends_with(['t', 'd', 'h'])
            && month(at(i + 2)).is_none()
            && at(i + 2) != "of"
        {
            let this = Date::new(as_of.year(), as_of.month(), d).ok().filter(|x| *x >= as_of);
            let next = || {
                let first = as_of.last_of_month().tomorrow().ok()?;
                Date::new(first.year(), first.month(), d).ok()
            };
            return (this.or_else(next).map_or(Said::Unclear, Said::Is), vec![i, i + 1]);
        }
        if w == "in"
            && let Some(n) = number(at(i + 1))
            && let Some(size) = unit_days(at(i + 2))
        {
            return (ahead(n.saturating_mul(size).min(10_000)), vec![i, i + 1, i + 2]);
        }
    }
    let vague = t
        .iter()
        .any(|w| matches!(w.as_str(), "month" | "weekend" | "year" | "quarter" | "soon" | "later"));
    (if vague { Said::Unclear } else { Said::Nothing }, Vec::new())
}

fn unit_days(word: &str) -> Option<i64> {
    match word {
        "day" | "days" => Some(1),
        "week" | "weeks" | "wk" | "wks" => Some(7),
        "fortnight" | "fortnights" => Some(14),
        "month" | "months" => Some(30),
        _ => None,
    }
}

/// How long a delay is, in days: "two weeks", "10 days", "a month", "a couple of weeks".
pub fn delay(question: &str) -> Option<i64> {
    let t = tokens(&question.replace('-', " "));
    for (i, w) in t.iter().enumerate() {
        let Some(size) = unit_days(w) else { continue };
        let before = |n: usize| i.checked_sub(n).map_or("", |j| t[j].as_str());
        let count = if before(1) == "of" && before(2) == "couple" || before(1) == "couple" {
            Some(2)
        } else {
            number(before(1))
        };
        match count {
            Some(n) => return Some(n.saturating_mul(size).min(10_000)),
            None if size == 14 => return Some(size),
            None => {}
        }
    }
    None
}

fn all_digits(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        && text.starts_with(|c: char| c.is_ascii_digit())
}

/// A change in percent as parts per million, negative when the question says it falls.
pub fn percent(question: &str) -> Said<i64> {
    let t = tokens(question);
    let falls = t.iter().any(|w| {
        matches!(
            w.as_str(),
            "drop"
                | "drops"
                | "dropped"
                | "fall"
                | "falls"
                | "fell"
                | "down"
                | "decrease"
                | "decreases"
                | "cut"
                | "cuts"
                | "lower"
                | "less"
                | "cheaper"
        )
    });
    for (i, w) in t.iter().enumerate() {
        let next = t.get(i + 1).map_or("", String::as_str);
        let figure = match w.strip_suffix('%') {
            Some(f) => f,
            None if matches!(next, "percent" | "pct" | "%" | "per") => w.as_str(),
            None => continue,
        };
        let (negative, figure) = match figure.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, figure.trim_start_matches('+')),
        };
        let (whole, frac) = figure.split_once('.').unwrap_or((figure, ""));
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
        if whole.is_empty() || whole.len() > 5 || frac.len() > 4 || !digits(whole) || !digits(frac)
        {
            return Said::Unclear;
        }
        let ppm = format!("{whole}{frac:0<4}").parse::<i64>();
        return ppm.map_or(Said::Unclear, |p| Said::Is(if negative || falls { -p } else { p }));
    }
    let in_words = t.iter().any(|w| matches!(w.as_str(), "percent" | "pct" | "half" | "double"));
    if in_words { Said::Unclear } else { Said::Nothing }
}

/// An amount of money written in figures. Words ("five hundred"), short forms ("2k") and a
/// number that could be something else are [`Said::Unclear`].
pub fn amount(question: &str, currency: &str) -> Said<i64> {
    let t = tokens(question);
    // Days are not amounts.
    let used = day(question, jiff::civil::date(2026, 6, 1)).1;
    let mut loose = false;
    for (i, w) in t.iter().enumerate() {
        let next = t.get(i + 1).map_or("", String::as_str);
        let before = i.checked_sub(1).map_or("", |j| t[j].as_str());
        let bare = w.trim_start_matches(['$', '€', '£']).trim_end_matches(['$', '€', '£']);
        let marked = bare.len() < w.len();
        let money_word =
            matches!(next, "dollars" | "dollar" | "bucks" | "usd" | "euros" | "pounds");
        if matches!(
            w.as_str(),
            "hundred" | "thousand" | "million" | "grand" | "hundreds" | "thousands"
        ) || bare.strip_suffix(['k', 'm']).is_some_and(all_digits)
            || (money_word && number(w).is_some() && !all_digits(w))
        {
            return Said::Unclear;
        }
        if !all_digits(bare) {
            if marked {
                return Said::Unclear;
            }
            continue;
        }
        if used.contains(&i) || unit_days(next).is_some() || matches!(next, "percent" | "pct") {
            continue;
        }
        let asked =
            money_word || matches!(before, "pay" | "paying" | "spend" | "afford" | "usd" | "of");
        if marked || asked {
            let parsed = Money::parse(bare, currency, NumberStyle::DotDecimal);
            return match parsed {
                Ok(m) if m.minor > 0 && !matches!(next, "hundred" | "thousand" | "grand" | "k") => {
                    Said::Is(m.minor)
                }
                _ => Said::Unclear,
            };
        }
        // A bill or invoice number is not an amount.
        if !matches!(before, "bill" | "invoice" | "number" | "#") {
            loose = true;
        }
    }
    if loose { Said::Unclear } else { Said::Nothing }
}

/// The record whose own number is written in the question: `CF-20931` or `CF 20931`.
pub fn numbered(question: &str, records: &[(i64, String)]) -> Vec<i64> {
    let plain = |s: &str| {
        s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
    };
    let t = tokens(question);
    let mut said: Vec<String> = t.iter().map(|w| plain(w)).collect();
    said.extend(t.windows(2).map(|w| plain(&format!("{}{}", w[0], w[1]))));
    // A number made of digits alone counts only when the question calls it a number.
    let called: Vec<String> = t
        .windows(2)
        .filter(|w| matches!(w[0].as_str(), "bill" | "invoice" | "number" | "#"))
        .map(|w| plain(&w[1]))
        .collect();
    records
        .iter()
        .filter(|(_, number)| {
            let n = plain(number);
            n.len() >= 3
                && n.chars().any(|c| c.is_ascii_digit())
                && if n.chars().all(|c| c.is_ascii_digit()) {
                    called.contains(&n) || t.contains(&format!("#{n}"))
                } else {
                    said.contains(&n)
                }
        })
        .map(|(id, _)| *id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const AS_OF: (i16, i8, i8) = (2026, 12, 17);

    fn on(q: &str) -> Said<Date> {
        day(q, date(AS_OF.0, AS_OF.1, AS_OF.2)).0
    }

    #[test]
    fn days() {
        // Dec 17, 2026 is a Thursday.
        assert_eq!(on("pay it friday?"), Said::Is(date(2026, 12, 18)));
        assert_eq!(on("on Monday"), Said::Is(date(2026, 12, 21)));
        assert_eq!(on("on Thursday"), Said::Is(date(2026, 12, 24)));
        assert_eq!(on("next week"), Said::Is(date(2026, 12, 21)));
        assert_eq!(on("tomorrow"), Said::Is(date(2026, 12, 18)));
        assert_eq!(on("on Jan 5"), Said::Is(date(2027, 1, 5)));
        assert_eq!(on("on 22nd of December?"), Said::Is(date(2026, 12, 22)));
        assert_eq!(on("on 12/30"), Said::Is(date(2026, 12, 30)));
        assert_eq!(on("on the 3rd"), Said::Is(date(2027, 1, 3)));
        assert_eq!(on("in 2 weeks"), Said::Is(date(2026, 12, 31)));
        assert_eq!(on("on Feb 30"), Said::Unclear);
        assert_eq!(on("sometime next month"), Said::Unclear);
        assert_eq!(on("can we pay them"), Said::Nothing);
    }

    #[test]
    fn amounts() {
        let of = |q: &str| amount(q, "USD");
        assert_eq!(of("can we pay $1,234.50 on Friday"), Said::Is(123_450));
        assert_eq!(of("can we pay 500 dollars"), Said::Is(50_000));
        assert_eq!(of("can we afford to spend 75 tomorrow"), Said::Is(7_500));
        assert_eq!(of("can we pay them on Dec 22"), Said::Nothing);
        assert_eq!(of("can we pay invoice 1048"), Said::Nothing);
        for q in [
            "can we pay five hundred dollars",
            "can we pay a couple grand",
            "can we pay $2k",
            "can we pay 3 thousand",
            "can we pay ten dollars",
            "can we pay cascade 500 friday",
            "can we pay $abc",
        ] {
            assert_eq!(of(q), Said::Unclear, "{q}");
        }
    }

    #[test]
    fn delays_and_percents() {
        assert_eq!(delay("pays two weeks late"), Some(14));
        assert_eq!(delay("10 days late"), Some(10));
        assert_eq!(delay("a month late"), Some(30));
        assert_eq!(delay("a couple of weeks late"), Some(14));
        assert_eq!(delay("a 2-week delay"), Some(14));
        assert_eq!(delay("pays late"), None);
        assert_eq!(percent("costs rise 15%?"), Said::Is(150_000));
        assert_eq!(percent("costs rise 2.5 percent"), Said::Is(25_000));
        assert_eq!(percent("costs fall 10%"), Said::Is(-100_000));
        assert_eq!(percent("costs rise fifteen percent"), Said::Unclear);
        assert_eq!(percent("costs rise"), Said::Nothing);
    }

    #[test]
    fn months() {
        assert_eq!(month_named("how much did we spend in November?"), Some(11));
        assert_eq!(month_named("what did we spend in may"), Some(5));
        assert_eq!(month_named("may we spend more on rent"), None);
        assert_eq!(month_named("how much did we spend"), None);
    }

    #[test]
    fn numbers() {
        let records = [(1, "CF-20931".to_string()), (2, "1048".to_string())];
        assert_eq!(numbered("has CF 20931 been paid", &records), [1]);
        assert_eq!(numbered("pay bill 1048", &records), [2]);
        assert_eq!(numbered("pay 1048", &records), [] as [i64; 0]);
    }
}
