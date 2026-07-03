//! Randomised checks of number and date reading. The text is built from known parts, so the
//! expected value never comes from the code under test.

use dt_core::api::types::DateOrder;
use dt_core::ingest::normalize::{parse_date, parse_micro};
use dt_core::money::{Money, NumberStyle};
use jiff::tz::TimeZone;

/// xorshift64, so a failure reproduces.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn grouped(n: u64, separator: &str) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(separator);
        }
        out.push(c);
    }
    out
}

#[test]
fn money_in_both_styles_with_every_negative_form() {
    let mut rng = Rng(0x5eed);
    for _ in 0..5000 {
        let magnitude = rng.below(12);
        let whole = rng.below(10_u64.pow(magnitude as u32 / 2 + 1));
        let cents = rng.below(100);
        let minor = (whole * 100 + cents) as i64;
        for (style, group, point) in
            [(NumberStyle::DotDecimal, ",", "."), (NumberStyle::CommaDecimal, ".", ",")]
        {
            let body = format!("{}{point}{cents:02}", grouped(whole, group));
            for (text, sign) in [
                (body.clone(), 1),
                (format!("${body}"), 1),
                (format!("-{body}"), -1),
                (format!("{body}-"), -1),
                (format!("({body})"), -1),
            ] {
                let read =
                    Money::parse(&text, "USD", style).unwrap_or_else(|e| panic!("{text}: {e}"));
                assert_eq!(read.minor, minor * sign, "{text}");
                // Two decimal places settle the style, so no hint is needed.
                let guessed = Money::parse(&text, "USD", NumberStyle::Auto)
                    .unwrap_or_else(|e| panic!("{text}: {e}"));
                assert_eq!(guessed.minor, minor * sign, "auto {text}");
            }
        }
    }
}

#[test]
fn quantities_in_millionths() {
    let mut rng = Rng(7);
    for _ in 0..5000 {
        let whole = rng.below(1_000_000);
        let places = rng.below(6) as u32 + 1;
        let fraction = rng.below(10_u64.pow(places));
        let expected = (whole * 1_000_000 + fraction * 10_u64.pow(6 - places)) as i64;
        let text = format!("{whole}.{fraction:0width$}", width = places as usize);
        assert_eq!(parse_micro(&text, NumberStyle::DotDecimal).unwrap(), expected, "{text}");
    }
}

#[test]
fn dates_in_each_order_and_ambiguity() {
    let mut rng = Rng(99);
    let utc = TimeZone::UTC;
    for _ in 0..5000 {
        let (y, m, d) = (2000 + rng.below(60), 1 + rng.below(12), 1 + rng.below(28));
        let expected = format!("{y:04}-{m:02}-{d:02}");
        assert_eq!(parse_date(&expected, None, false, &utc).unwrap().0, expected);
        assert_eq!(
            parse_date(&format!("{m}/{d}/{y}"), Some(DateOrder::Mdy), false, &utc).unwrap().0,
            expected
        );
        assert_eq!(
            parse_date(&format!("{d:02}.{m:02}.{y}"), Some(DateOrder::Dmy), false, &utc).unwrap().0,
            expected
        );
        // Without an order: certain only if one reading is impossible or both agree.
        let guessed = parse_date(&format!("{d}/{m}/{y}"), None, false, &utc);
        if d > 12 || d == m {
            assert_eq!(guessed.unwrap().0, expected);
        } else {
            assert!(guessed.is_err(), "{d}/{m}/{y}");
        }
    }
}

#[test]
fn month_ends_and_impossible_days() {
    let utc = TimeZone::UTC;
    for good in ["2028-02-29", "2026-04-30", "2026-12-31"] {
        assert_eq!(parse_date(good, None, false, &utc).unwrap().0, good);
    }
    for bad in ["2026-02-29", "2026-04-31", "2026-13-01", "31/31/2026", "", "soon"] {
        assert!(parse_date(bad, None, false, &utc).is_err(), "{bad}");
    }
    for bad in ["", "abc", "1.2.3,4.5"] {
        assert!(Money::parse(bad, "USD", NumberStyle::Auto).is_err(), "{bad}");
    }
}
