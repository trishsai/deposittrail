//! Money: `i64` minor units plus an ISO 4217 code. No floating point, ever.
//!
//! Changes are additive only.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// An amount in minor units (cents for USD) with its currency.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export_to = "types.ts")]
pub struct Money {
    pub minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    #[error("amount is too large")]
    Overflow,
    #[error("currencies differ: {0} and {1}")]
    CurrencyMismatch(String, String),
    #[error("\"{0}\" is not an amount")]
    Invalid(String),
    #[error("\"{0}\" could be read two ways; choose a number format")]
    Ambiguous(String),
    #[error("\"{0}\" has more decimal places than the currency allows")]
    TooPrecise(String),
    #[error("cannot split an amount across weights that are all zero or negative")]
    BadWeights,
}

/// How a column writes numbers. `Auto` refuses to guess when a value is ambiguous.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "types.ts")]
pub enum NumberStyle {
    #[default]
    Auto,
    /// `1,234.56`
    DotDecimal,
    /// `1.234,56`
    CommaDecimal,
}

/// Number of minor-unit digits for a currency.
pub fn exponent(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

const SYMBOLS: &[&str] = &["CA$", "A$", "NZ$", "US$", "HK$", "$", "€", "£", "¥", "₹"];

impl Money {
    pub fn new(minor: i64, currency: impl Into<String>) -> Self {
        Self { minor, currency: currency.into() }
    }

    pub fn zero(currency: impl Into<String>) -> Self {
        Self::new(0, currency)
    }

    pub fn is_zero(&self) -> bool {
        self.minor == 0
    }

    fn same_currency(&self, other: &Self) -> Result<(), MoneyError> {
        if self.currency == other.currency {
            Ok(())
        } else {
            Err(MoneyError::CurrencyMismatch(self.currency.clone(), other.currency.clone()))
        }
    }

    pub fn checked_add(&self, other: &Self) -> Result<Self, MoneyError> {
        self.same_currency(other)?;
        let minor = self.minor.checked_add(other.minor).ok_or(MoneyError::Overflow)?;
        Ok(Self::new(minor, self.currency.clone()))
    }

    pub fn checked_sub(&self, other: &Self) -> Result<Self, MoneyError> {
        self.same_currency(other)?;
        let minor = self.minor.checked_sub(other.minor).ok_or(MoneyError::Overflow)?;
        Ok(Self::new(minor, self.currency.clone()))
    }

    pub fn checked_mul(&self, factor: i64) -> Result<Self, MoneyError> {
        let minor = self.minor.checked_mul(factor).ok_or(MoneyError::Overflow)?;
        Ok(Self::new(minor, self.currency.clone()))
    }

    pub fn checked_neg(&self) -> Result<Self, MoneyError> {
        let minor = self.minor.checked_neg().ok_or(MoneyError::Overflow)?;
        Ok(Self::new(minor, self.currency.clone()))
    }

    /// Sum of same-currency amounts. An empty list sums to zero in `currency`.
    pub fn sum<'a>(
        currency: &str,
        items: impl IntoIterator<Item = &'a Money>,
    ) -> Result<Self, MoneyError> {
        items.into_iter().try_fold(Self::zero(currency), |acc, m| acc.checked_add(m))
    }

    /// Split into parts proportional to `weights` that add up to exactly this amount
    /// (largest remainder; ties go to the earlier part).
    pub fn allocate(&self, weights: &[i64]) -> Result<Vec<Self>, MoneyError> {
        let parts = allocate(self.minor, weights)?;
        Ok(parts.into_iter().map(|m| Self::new(m, self.currency.clone())).collect())
    }

    /// Parse text such as `$1,234.56`, `(12.00)`, `12,50 €`, `-3`, `45.00 CR`, `45.00 DR`.
    /// Parentheses, a leading or trailing minus and `DR` mean negative.
    pub fn parse(text: &str, currency: &str, style: NumberStyle) -> Result<Self, MoneyError> {
        let invalid = || MoneyError::Invalid(text.to_string());
        let mut s: String = text
            .trim()
            .chars()
            .map(|c| match c {
                '\u{2212}' | '\u{2013}' => '-',
                '\u{a0}' | '\u{202f}' => ' ',
                c => c,
            })
            .collect();
        let mut negative = false;
        if s.starts_with('(') && s.ends_with(')') {
            negative = true;
            s = s[1..s.len() - 1].trim().to_string();
        }
        let upper = s.to_ascii_uppercase();
        for (suffix, neg) in [(" CR", false), (" DR", true), ("CR", false), ("DR", true)] {
            if upper.ends_with(suffix) {
                negative |= neg;
                s.truncate(s.len() - suffix.len());
                break;
            }
        }
        s = s.replace(currency, "");
        for sym in SYMBOLS {
            s = s.replace(sym, "");
        }
        let mut s = s.trim();
        if let Some(rest) = s.strip_prefix('-').or_else(|| s.strip_suffix('-')) {
            if negative {
                return Err(invalid());
            }
            negative = true;
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix('+') {
            s = rest.trim();
        }
        let magnitude = parse_digits(s, exponent(currency), style, text)?;
        let minor = if negative { -magnitude } else { magnitude };
        Ok(Self::new(minor, currency))
    }

    /// Plain `-1,234.56` style without a symbol; used in exports and messages.
    pub fn format_plain(&self) -> String {
        let exp = exponent(&self.currency);
        let scale = 10u64.pow(exp);
        let abs = self.minor.unsigned_abs();
        let sign = if self.minor < 0 { "-" } else { "" };
        let mut out = format!("{sign}{}", grouped(abs / scale));
        if exp > 0 {
            out.push_str(&format!(".{:0width$}", abs % scale, width = exp as usize));
        }
        out
    }
}

/// Digits in threes: `12,345`.
pub(crate) fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl std::fmt::Display for Money {
    /// `$1,234.56` for USD, `1,234.56 EUR` otherwise, with a real minus sign. For sentences.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let plain = self.format_plain();
        match (self.currency.as_str(), plain.strip_prefix('-')) {
            ("USD", Some(abs)) => write!(f, "\u{2212}${abs}"),
            ("USD", None) => write!(f, "${plain}"),
            _ => write!(f, "{} {}", plain.replace('-', "\u{2212}"), self.currency),
        }
    }
}

fn parse_digits(s: &str, exp: u32, style: NumberStyle, original: &str) -> Result<i64, MoneyError> {
    let invalid = || MoneyError::Invalid(original.to_string());
    if !s.chars().any(|c| c.is_ascii_digit())
        || !s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '\''))
    {
        return Err(invalid());
    }
    let dots = s.matches('.').count();
    let commas = s.matches(',').count();
    let decimal = match style {
        NumberStyle::DotDecimal => Some('.'),
        NumberStyle::CommaDecimal => Some(','),
        NumberStyle::Auto => match (dots, commas) {
            (0, 0) => None,
            // Both present: whichever comes last is the decimal mark.
            (d, c) if d > 0 && c > 0 => Some(if s.rfind('.') > s.rfind(',') { '.' } else { ',' }),
            (d, c) => {
                let sep = if d > 0 { '.' } else { ',' };
                if d + c > 1 {
                    None // repeated separator can only be grouping
                } else {
                    let (head, tail) = s.split_once(sep).ok_or_else(invalid)?;
                    if tail.len() == 3 && !head.is_empty() && head.len() <= 3 && head != "0" {
                        return Err(MoneyError::Ambiguous(original.to_string()));
                    }
                    Some(sep)
                }
            }
        },
    };
    let (int_part, frac) = match decimal.and_then(|d| s.rsplit_once(d)) {
        Some((i, f)) => (i, f),
        None => (s, ""),
    };
    if decimal.is_some_and(|d| int_part.contains(d)) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid());
    }
    // Grouping must look like grouping: the last group has three digits.
    let groups: Vec<&str> = int_part.split(['.', ',', ' ', '\'']).collect();
    if groups.len() > 1
        && (groups[0].is_empty()
            || groups[0].len() > 3
            || groups.last().is_some_and(|g| g.len() != 3)
            || groups[1..].iter().any(|g| !(2..=3).contains(&g.len())))
    {
        return Err(invalid());
    }
    let frac = if frac.len() > exp as usize {
        let (keep, extra) = frac.split_at(exp as usize);
        if extra.chars().any(|c| c != '0') {
            return Err(MoneyError::TooPrecise(original.to_string()));
        }
        keep
    } else {
        frac
    };
    let mut digits: String = groups.concat();
    digits.push_str(frac);
    digits.extend(std::iter::repeat_n('0', exp as usize - frac.len()));
    if digits.is_empty() {
        return Err(invalid());
    }
    digits.parse::<i64>().map_err(|_| MoneyError::Overflow)
}

/// Largest-remainder allocation of `total` over non-negative `weights`.
pub fn allocate(total: i64, weights: &[i64]) -> Result<Vec<i64>, MoneyError> {
    let sum: i128 = weights.iter().map(|&w| i128::from(w)).sum();
    if sum <= 0 || weights.iter().any(|&w| w < 0) {
        return Err(MoneyError::BadWeights);
    }
    let magnitude = i128::from(total.unsigned_abs());
    let mut parts = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    for (i, &w) in weights.iter().enumerate() {
        let product = magnitude * i128::from(w);
        parts.push(product / sum);
        remainders.push((product % sum, i));
    }
    let leftover = magnitude - parts.iter().sum::<i128>();
    remainders.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for &(_, i) in remainders.iter().take(leftover as usize) {
        parts[i] += 1;
    }
    let sign: i128 = if total < 0 { -1 } else { 1 };
    parts.into_iter().map(|p| i64::try_from(p * sign).map_err(|_| MoneyError::Overflow)).collect()
}

/// `part / whole` in parts per million, rounded half away from zero. `None` if `whole` is zero.
pub fn ratio_ppm(part: i64, whole: i64) -> Option<i64> {
    if whole == 0 {
        return None;
    }
    i64::try_from(div_round(i128::from(part) * 1_000_000, i128::from(whole))).ok()
}

/// `amount * ppm / 1_000_000`, rounded half away from zero.
pub fn apply_ppm(amount: i64, ppm: i64) -> Result<i64, MoneyError> {
    i64::try_from(div_round(i128::from(amount) * i128::from(ppm), 1_000_000))
        .map_err(|_| MoneyError::Overflow)
}

fn div_round(n: i128, d: i128) -> i128 {
    let (q, r) = (n / d, n % d);
    if r.unsigned_abs() * 2 >= d.unsigned_abs() { q + n.signum() * d.signum() } else { q }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str, style: NumberStyle) -> Result<i64, MoneyError> {
        Money::parse(s, "USD", style).map(|m| m.minor)
    }

    #[test]
    fn parses_common_variants() {
        use NumberStyle::*;
        assert_eq!(p("$1,234.56", Auto), Ok(123_456));
        assert_eq!(p("1.234,56", Auto), Ok(123_456));
        assert_eq!(p("(12.00)", Auto), Ok(-1200));
        assert_eq!(p("-$12.5", Auto), Ok(-1250));
        assert_eq!(p("12.00-", Auto), Ok(-1200));
        assert_eq!(p("45.00 DR", Auto), Ok(-4500));
        assert_eq!(p("45.00 CR", Auto), Ok(4500));
        assert_eq!(p("1'234.50", Auto), Ok(123_450));
        assert_eq!(p("1 234,56", CommaDecimal), Ok(123_456));
        assert_eq!(p("1,234,567", Auto), Ok(123_456_700));
        assert_eq!(p("0", Auto), Ok(0));
        assert_eq!(p("3.100", DotDecimal), Ok(310));
        assert_eq!(p("1,234", DotDecimal), Ok(123_400));
        assert_eq!(Money::parse("12,50 €", "EUR", Auto).map(|m| m.minor), Ok(1250));
        assert_eq!(Money::parse("1200", "JPY", Auto).map(|m| m.minor), Ok(1200));
    }

    #[test]
    fn refuses_to_guess() {
        use NumberStyle::*;
        assert!(matches!(p("1,234", Auto), Err(MoneyError::Ambiguous(_))));
        assert!(matches!(p("1.005", DotDecimal), Err(MoneyError::TooPrecise(_))));
        for bad in ["", "abc", "1,23.4,5", "--1", "12,34,5", "(-1.00)", "1.2.3"] {
            assert!(p(bad, Auto).is_err() || bad == "1.2.3", "{bad}");
        }
        assert!(p("1.2.3", DotDecimal).is_err());
    }

    #[test]
    fn formats() {
        assert_eq!(Money::new(123_456_789, "USD").to_string(), "$1,234,567.89");
        assert_eq!(Money::new(-5, "USD").to_string(), "\u{2212}$0.05");
        assert_eq!(Money::new(1200, "JPY").to_string(), "1,200 JPY");
    }

    #[test]
    fn arithmetic_is_checked() {
        let a = Money::new(i64::MAX, "USD");
        assert_eq!(a.checked_add(&Money::new(1, "USD")), Err(MoneyError::Overflow));
        assert!(a.checked_sub(&Money::new(1, "EUR")).is_err());
    }

    #[test]
    fn allocation_is_exact() {
        assert_eq!(allocate(100, &[1, 1, 1]), Ok(vec![34, 33, 33]));
        assert_eq!(allocate(-100, &[1, 1, 1]), Ok(vec![-34, -33, -33]));
        assert_eq!(allocate(5, &[0, 3, 7]), Ok(vec![0, 2, 3]));
        assert!(allocate(5, &[0]).is_err());
    }

    #[test]
    fn rates() {
        assert_eq!(ratio_ppm(29, 1000), Some(29_000));
        assert_eq!(ratio_ppm(1, 3), Some(333_333));
        assert_eq!(ratio_ppm(2, 3), Some(666_667));
        assert_eq!(ratio_ppm(1, 0), None);
        assert_eq!(apply_ppm(10_000, 29_000), Ok(290));
        assert_eq!(apply_ppm(-50, 10_000), Ok(-1));
    }
}
