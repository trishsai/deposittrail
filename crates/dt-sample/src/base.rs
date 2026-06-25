//! Dates, money text, CSV text and the random number stream. No outside crates, so the bytes
//! only change when this crate changes.

/// Days since 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(pub i32);

impl Day {
    pub fn new(y: i32, m: u32, d: u32) -> Day {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m as i32 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d as i32 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Day(era * 146_097 + doe - 719_468)
    }
    pub fn ymd(self) -> (i32, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (if m <= 2 { y + 1 } else { y }, m, d)
    }
    pub fn plus(self, n: i32) -> Day {
        Day(self.0 + n)
    }
    /// 0 = Monday.
    pub fn weekday(self) -> u32 {
        (self.0 + 3).rem_euclid(7) as u32
    }
    pub fn iso(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }
    pub fn us(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{m:02}/{d:02}/{y:04}")
    }
    pub fn dmy(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{d:02}/{m:02}/{y:04}")
    }
    pub fn month(self) -> String {
        self.iso()[..7].to_string()
    }
    pub fn long(self) -> String {
        const M: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let (y, m, d) = self.ymd();
        format!("{} {d}, {y}", M[m as usize - 1])
    }
    /// United States bank holidays in the covered range.
    pub fn is_bank_day(self) -> bool {
        const HOLIDAYS: [(i32, u32, u32); 14] = [
            (2025, 12, 25),
            (2026, 1, 1),
            (2026, 1, 19),
            (2026, 2, 16),
            (2026, 5, 25),
            (2026, 6, 19),
            (2026, 7, 3),
            (2026, 9, 7),
            (2026, 10, 12),
            (2026, 11, 11),
            (2026, 11, 26),
            (2026, 12, 25),
            (2027, 1, 1),
            (2027, 1, 18),
        ];
        self.weekday() < 5 && !HOLIDAYS.iter().any(|&(y, m, d)| Day::new(y, m, d) == self)
    }
    /// This day if banks are open, otherwise the next one that is.
    pub fn on_or_next_bank_day(self) -> Day {
        let mut d = self;
        while !d.is_bank_day() {
            d = d.plus(1);
        }
        d
    }
    pub fn next_bank_day(self) -> Day {
        self.plus(1).on_or_next_bank_day()
    }
}

pub fn d(m: u32, day: u32) -> Day {
    Day::new(2026, m, day)
}

/// SplitMix64. Each part of the simulation has its own stream.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u32, stream: &str) -> Rng {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in stream.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        Rng(h ^ (u64::from(seed) << 17))
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Inclusive.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() % items.len() as u64) as usize]
    }
}

/// `amount × ppm`, rounded half away from zero.
pub fn share(amount: i64, ppm: i64) -> i64 {
    let n = i128::from(amount) * i128::from(ppm);
    let half = if n < 0 { -500_000 } else { 500_000 };
    ((n + half) / 1_000_000) as i64
}

/// `-1234.56`.
pub fn dec(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let a = cents.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

fn grouped(cents: i64, group: char, point: char) -> String {
    let a = cents.unsigned_abs();
    let digits = (a / 100).to_string();
    let mut whole = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            whole.push(group);
        }
        whole.push(c);
    }
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{whole}{point}{:02}", a % 100)
}

/// `-$1,234.56`, as Square and printed documents write it.
pub fn usd(cents: i64) -> String {
    let s = grouped(cents, ',', '.');
    match s.strip_prefix('-') {
        Some(rest) => format!("-${rest}"),
        None => format!("${s}"),
    }
}

/// `1,234.56`.
pub fn thousands(cents: i64) -> String {
    grouped(cents, ',', '.')
}

/// `-1.234,56`.
pub fn european(cents: i64) -> String {
    grouped(cents, '.', ',')
}

fn field(out: &mut String, value: &str, sep: char) {
    if value.contains([sep, '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&value.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(value);
    }
}

/// CSV with CRLF line ends, as exports from banks and processors usually have.
pub struct Csv {
    pub text: String,
    sep: char,
}

impl Csv {
    pub fn new(header: &[&str]) -> Csv {
        Csv::with_sep(header, ',')
    }
    pub fn with_sep(header: &[&str], sep: char) -> Csv {
        let mut c = Csv { text: String::new(), sep };
        c.row(header);
        c
    }
    pub fn row<S: AsRef<str>>(&mut self, cells: &[S]) {
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                self.text.push(self.sep);
            }
            field(&mut self.text, cell.as_ref(), self.sep);
        }
        self.text.push_str("\r\n");
    }
}

/// Only the characters the savings export uses.
pub fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '–' => 0x96,
            '€' => 0x80,
            c if (c as u32) < 256 => c as u8,
            _ => b'?',
        })
        .collect()
}
