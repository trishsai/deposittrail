//! Staging (redacted copy), encoding, delimiter and header detection, bounded-memory reading.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::api::types::ParseOptions;
use crate::error::{ApiError, ApiResult};
use crate::ingest::profiles::{CSV_KINDS, fields, norm_header};

pub const MAX_CSV_BYTES: u64 = 512 * 1024 * 1024;
/// Longest single line accepted, so a damaged file cannot use unbounded memory.
const MAX_LINE: usize = 1 << 20;
const HEAD_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct Dialect {
    /// `utf-8`, `windows-1252`, `utf-16le` or `utf-16be` (UTF-16 is stored as UTF-8).
    pub encoding: String,
    pub delimiter: u8,
    /// 1-based; 0 means no header row.
    pub header_row: u32,
}

#[derive(Debug, Clone)]
pub struct RawRow {
    /// 1-based line in the original file.
    pub row_number: i64,
    pub cells: Vec<String>,
}

pub struct Staged {
    pub sha256: String,
    pub size_bytes: u64,
    pub encoding: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Where an original comes from. Bytes are never written anywhere before redaction.
#[derive(Clone, Copy)]
pub enum Input<'a> {
    Path(&'a Path),
    Bytes(&'a [u8]),
}

impl<'a> Input<'a> {
    pub fn open(self) -> ApiResult<Box<dyn Read + 'a>> {
        Ok(match self {
            Self::Path(p) => Box::new(File::open(p)?),
            Self::Bytes(b) => Box::new(b),
        })
    }

    pub fn head(self) -> ApiResult<Vec<u8>> {
        let mut head = Vec::with_capacity(HEAD_BYTES);
        self.open()?.take(HEAD_BYTES as u64).read_to_end(&mut head)?;
        Ok(head)
    }
}

/// Hash of the original file, read in chunks.
pub fn hash_input(input: Input<'_>) -> ApiResult<(String, u64)> {
    let mut file = input.open()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    let mut size = 0_u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((hex(&hasher.finalize()), size))
}

fn is_valid_utf8(input: Input<'_>) -> ApiResult<bool> {
    let mut file = input.open()?;
    let mut buf = vec![0; 64 * 1024];
    let mut kept = 0;
    loop {
        let n = file.read(&mut buf[kept..])?;
        if n == 0 {
            return Ok(kept == 0);
        }
        let end = kept + n;
        match std::str::from_utf8(&buf[..end]) {
            Ok(_) => kept = 0,
            // A character split across two reads is carried over.
            Err(e) if e.error_len().is_none() => {
                buf.copy_within(e.valid_up_to()..end, 0);
                kept = end - e.valid_up_to();
            }
            Err(_) => return Ok(false),
        }
    }
}

fn detect_encoding(input: Input<'_>, head: &[u8]) -> ApiResult<&'static str> {
    if head.starts_with(&[0xFF, 0xFE]) {
        return Ok("utf-16le");
    }
    if head.starts_with(&[0xFE, 0xFF]) {
        return Ok("utf-16be");
    }
    let zeros = |offset: usize| head.iter().skip(offset).step_by(2).filter(|b| **b == 0).count();
    if head.len() >= 4 && zeros(1) * 3 > head.len() {
        return Ok("utf-16le");
    }
    if head.len() >= 4 && zeros(0) * 3 > head.len() {
        return Ok("utf-16be");
    }
    if head.contains(&0) {
        return Err(ApiError::invalid(
            "This is not a text file. Export it as CSV (from Excel: Save As, CSV UTF-8).",
        ));
    }
    Ok(if is_valid_utf8(input)? { "utf-8" } else { "windows-1252" })
}

const MAX_UTF16_BYTES: u64 = 64 * 1024 * 1024;

/// UTF-16 is converted in memory, so the unredacted text is never on disk.
fn transcode_utf16(input: Input<'_>, big_endian: bool) -> ApiResult<Vec<u8>> {
    let encoding = if big_endian { encoding_rs::UTF_16BE } else { encoding_rs::UTF_16LE };
    let mut raw = Vec::new();
    input.open()?.take(MAX_UTF16_BYTES + 1).read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX_UTF16_BYTES {
        return Err(ApiError::invalid(
            "That UTF-16 file is over 64 MB. Save it as CSV UTF-8 and try again.",
        ));
    }
    Ok(encoding.decode_with_bom_removal(&raw).0.into_owned().into_bytes())
}

pub fn decode(bytes: &[u8], encoding: &str) -> String {
    match encoding {
        "windows-1252" | "iso-8859-1" | "latin1" => {
            encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
        }
        _ => String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string(),
    }
}

// ---- redaction ----

fn luhn(digits: &[u8]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            let d = u32::from(d - b'0');
            if i % 2 == 1 { (d * 2) % 10 + (d * 2) / 10 } else { d }
        })
        .sum();
    sum % 10 == 0
}

/// A card network prefix with a matching length, so ordinary reference numbers are left alone.
fn looks_like_card(d: &[u8]) -> bool {
    let two = u32::from(d[0] - b'0') * 10 + u32::from(d[1] - b'0');
    let four = two * 100 + u32::from(d[2] - b'0') * 10 + u32::from(d[3] - b'0');
    let network = match d.len() {
        13 => d[0] == b'4',
        14 => matches!(two, 30 | 36 | 38),
        15 => matches!(two, 34 | 37),
        16 => {
            d[0] == b'4'
                || (51..=55).contains(&two)
                || (2221..=2720).contains(&four)
                || two == 65
                || two == 35
                || four == 6011
        }
        19 => d[0] == b'4' || two == 65 || four == 6011,
        _ => false,
    };
    network && luhn(d)
}

/// Replace all but the last four digits of anything that is a card number. Works on ASCII
/// bytes, so UTF-8 and Windows-1252 files keep their layout. Returns how many were masked.
pub fn redact_cards(line: &mut [u8]) -> usize {
    let mut found = 0;
    let mut i = 0;
    while i < line.len() {
        if !line[i].is_ascii_digit()
            || (i > 0 && (line[i - 1].is_ascii_alphanumeric() || line[i - 1] == b'_'))
        {
            i += 1;
            continue;
        }
        // Groups of digits separated by single spaces or dashes.
        let mut groups: Vec<(usize, usize)> = Vec::new();
        let mut j = i;
        loop {
            let start = j;
            while j < line.len() && line[j].is_ascii_digit() {
                j += 1;
            }
            groups.push((start, j));
            if j + 1 < line.len() && matches!(line[j], b' ' | b'-') && line[j + 1].is_ascii_digit()
            {
                j += 1;
            } else {
                break;
            }
        }
        let glued = j < line.len() && line[j].is_ascii_alphabetic();
        let mut a = 0;
        while a < groups.len() {
            let mut digits: Vec<u8> = Vec::new();
            let mut hit = None;
            for (b, &(s, e)) in groups.iter().enumerate().skip(a) {
                // Separated card numbers are written in groups of four to six.
                if b > a && (groups[a].1 - groups[a].0 != 4 || e - s > 6) {
                    break;
                }
                digits.extend_from_slice(&line[s..e]);
                if digits.len() > 19 {
                    break;
                }
                if digits.len() >= 13
                    && looks_like_card(&digits)
                    && !(glued && b == groups.len() - 1)
                {
                    hit = Some(b);
                }
            }
            let Some(b) = hit else {
                a += 1;
                continue;
            };
            let total: usize = groups[a..=b].iter().map(|(s, e)| e - s).sum();
            let mut seen = 0;
            for &(s, e) in &groups[a..=b] {
                for byte in &mut line[s..e] {
                    if seen + 4 < total {
                        *byte = b'*';
                    }
                    seen += 1;
                }
            }
            found += 1;
            a = b + 1;
        }
        i = j.max(i + 1);
    }
    found
}

pub fn redact_text(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    redact_cards(&mut bytes);
    // Only ASCII digits were replaced with ASCII, so this stays valid UTF-8.
    String::from_utf8(bytes).unwrap_or_default()
}

/// `****1234` for anything with more than four digits.
pub fn mask_account(value: &str) -> String {
    let digits: Vec<char> = value.chars().filter(char::is_ascii_digit).collect();
    if digits.len() <= 4 {
        return value.to_string();
    }
    format!("****{}", digits[digits.len() - 4..].iter().collect::<String>())
}

fn is_account_header(header: &str) -> bool {
    matches!(
        norm_header(header).as_str(),
        "account"
            | "account number"
            | "account no"
            | "acct"
            | "acct number"
            | "card number"
            | "card no"
            | "pan"
            | "iban"
            | "routing number"
    )
}

/// Distinct full account numbers found in account columns and `Account: 123456` preamble lines.
fn account_values(input: Input<'_>, encoding: &str) -> ApiResult<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    let dialect = sniff(
        &input.head()?,
        &ParseOptions { encoding: Some(encoding.into()), ..Default::default() },
    )?;
    let mut columns: Vec<usize> = Vec::new();
    let long = |s: &str| {
        let d = s.chars().filter(char::is_ascii_digit).count();
        d > 4 && d * 2 > s.len()
    };
    records_from(input.open()?, &dialect, &mut |row| {
        if row.row_number == i64::from(dialect.header_row) {
            columns = row
                .cells
                .iter()
                .enumerate()
                .filter(|(_, h)| is_account_header(h))
                .map(|(i, _)| i)
                .collect();
        } else if row.row_number < i64::from(dialect.header_row) {
            let joined = row.cells.join(" ");
            if joined.to_lowercase().contains("acc") {
                for token in joined.split(|c: char| c.is_whitespace() || matches!(c, ':' | '#')) {
                    if long(token) && token.chars().all(|c| c.is_ascii_digit() || c == '-') {
                        found.insert(token.to_string());
                    }
                }
            }
        } else {
            for &i in &columns {
                if let Some(cell) = row.cells.get(i).filter(|c| long(c))
                    && found.len() < 1000
                {
                    found.insert(cell.trim().to_string());
                }
            }
        }
        Ok(())
    })?;
    Ok(found)
}

fn replace_all(line: &mut Vec<u8>, needle: &[u8], with: &[u8]) {
    let mut at = 0;
    while at + needle.len() <= line.len() {
        let bounded = &line[at..at + needle.len()] == needle
            && (at == 0 || !line[at - 1].is_ascii_alphanumeric())
            && line.get(at + needle.len()).is_none_or(|b| !b.is_ascii_alphanumeric());
        if bounded {
            line.splice(at..at + needle.len(), with.iter().copied());
            at += with.len();
        } else {
            at += 1;
        }
    }
}

/// Follows quoting line by line, to name the line where an unclosed quote begins.
#[derive(Default)]
struct Quotes {
    lines: u64,
    open_since: Option<u64>,
}

impl Quotes {
    fn read(&mut self, line: &[u8]) {
        self.lines += 1;
        // A quote opens a value only where a value starts.
        let mut at_start = true;
        let mut bytes = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line).iter().peekable();
        while let Some(&b) = bytes.next() {
            if self.open_since.is_some() {
                if b == b'"' && bytes.next_if(|&&n| n == b'"').is_none() {
                    self.open_since = None;
                }
            } else if b == b'"' && at_start {
                self.open_since = Some(self.lines);
            }
            at_start = matches!(b, b',' | b';' | b'\t' | b'|' | b'\r');
        }
    }
}

/// Write the redacted copy that is parsed and kept. The hash is of the original file.
pub fn stage_text(source: Input<'_>, target: &Path) -> ApiResult<Staged> {
    let (sha256, size_bytes) = hash_input(source)?;
    if size_bytes == 0 {
        return Err(ApiError::invalid("That file is empty."));
    }
    if size_bytes > MAX_CSV_BYTES {
        return Err(ApiError::invalid(
            "That file is larger than 512 MB. Export a shorter date range.",
        ));
    }
    let head = source.head()?;
    let encoding = detect_encoding(source, &head)?;
    let converted;
    let (text, text_encoding) = if encoding.starts_with("utf-16") {
        converted = transcode_utf16(source, encoding == "utf-16be")?;
        (Input::Bytes(&converted), "utf-8")
    } else {
        (source, encoding)
    };
    let accounts = account_values(text, text_encoding)?;
    let mut input = BufReader::new(text.open()?);
    let file = File::create(target)?;
    crate::db::restrict_permissions(target)?;
    let mut output = BufWriter::new(file);
    let mut line = Vec::new();
    let mut quotes = Quotes::default();
    loop {
        line.clear();
        let n = input.by_ref().take(MAX_LINE as u64).read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        if n == MAX_LINE && !line.ends_with(b"\n") {
            return Err(ApiError::invalid(
                "The file has a line over 1 MB long; it does not look like a CSV export.",
            ));
        }
        for value in &accounts {
            replace_all(&mut line, value.as_bytes(), mask_account(value).as_bytes());
        }
        redact_cards(&mut line);
        quotes.read(&line);
        output.write_all(&line)?;
    }
    output.flush()?;
    if let Some(line) = quotes.open_since {
        return Err(ApiError::invalid(format!(
            "Line {line} opens a quoted value that never closes, so the rows after it cannot \
             be told apart. Add the closing quotation mark and choose the file again."
        )));
    }
    Ok(Staged { sha256, size_bytes, encoding: encoding.into() })
}

// ---- dialect ----

/// Feeds the CSV reader one kind of line ending: CRLF and lone CR become LF, and the last line
/// always ends. The reader's own line counter lags on CRLF, which would shift every row number.
struct OneNewline<R> {
    inner: R,
    after_cr: bool,
    last: u8,
}

impl<R: BufRead> Read for OneNewline<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            let input = self.inner.fill_buf()?;
            if input.is_empty() {
                if self.last == b'\n' {
                    return Ok(0);
                }
                self.last = b'\n';
                out[0] = b'\n';
                return Ok(1);
            }
            let (mut read, mut written) = (0, 0);
            while read < input.len() && written < out.len() {
                let byte = input[read];
                read += 1;
                if byte == b'\n' && self.after_cr {
                    self.after_cr = false;
                    continue;
                }
                self.after_cr = byte == b'\r';
                self.last = if self.after_cr { b'\n' } else { byte };
                out[written] = self.last;
                written += 1;
            }
            self.inner.consume(read);
            if written > 0 {
                return Ok(written);
            }
        }
    }
}

/// Records with the line each one starts on in the original file.
struct Records<R> {
    reader: ::csv::Reader<OneNewline<R>>,
    record: ::csv::ByteRecord,
}

impl<R: BufRead> Records<R> {
    fn new(input: R, delimiter: u8) -> Self {
        let mut b = ::csv::ReaderBuilder::new();
        b.has_headers(false).flexible(true).delimiter(delimiter);
        Self {
            reader: b.from_reader(OneNewline { inner: input, after_cr: false, last: b'\n' }),
            record: ::csv::ByteRecord::new(),
        }
    }

    /// Read the next record into `self.record`. `None` at the end of the file.
    fn advance(&mut self) -> Result<Option<i64>, ::csv::Error> {
        if !self.reader.read_byte_record(&mut self.record)? {
            return Ok(None);
        }
        // Every line has ended by now, so count back from where the reader stopped.
        let inside = self.record.as_slice().iter().filter(|b| **b == b'\n').count() as i64;
        Ok(Some(self.reader.position().line() as i64 - 1 - inside))
    }
}

fn records(text: &str, delimiter: u8, limit: usize) -> Vec<(i64, Vec<String>)> {
    let mut reader = Records::new(text.as_bytes(), delimiter);
    let mut out = Vec::new();
    while out.len() < limit {
        let Ok(Some(line)) = reader.advance() else { break };
        let cells = reader.record.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
        out.push((line, cells));
    }
    out
}

fn sniff_delimiter(text: &str) -> u8 {
    let mut best = (b',', 0_usize);
    for delimiter in *b",;\t|" {
        let rows = records(text, delimiter, 40);
        let mut widths = std::collections::BTreeMap::new();
        for (_, cells) in &rows {
            if cells.len() > 1 {
                *widths.entry(cells.len()).or_insert(0_usize) += 1;
            }
        }
        // Rows agreeing on a width, weighted by that width.
        let score = widths.iter().map(|(w, n)| n * n * w.min(&40)).max().unwrap_or(0);
        if score > best.1 {
            best = (delimiter, score);
        }
    }
    best.0
}

fn looks_like_data(cell: &str) -> bool {
    let c = cell.trim();
    let digits = c.chars().filter(char::is_ascii_digit).count();
    digits > 0 && digits * 2 >= c.chars().count()
}

fn sniff_header(rows: &[(i64, Vec<String>)]) -> u32 {
    let known: BTreeSet<&str> = CSV_KINDS
        .iter()
        .flat_map(|&k| fields(k))
        .flat_map(|f| f.synonyms.iter().copied())
        .collect();
    let mut best: Option<(usize, i64)> = None;
    for (line, cells) in rows.iter().take(25) {
        if cells.iter().any(|c| looks_like_data(c)) {
            continue;
        }
        let hits = cells.iter().filter(|c| known.contains(norm_header(c).as_str())).count();
        if hits >= 2 && best.is_none_or(|(h, _)| hits > h) {
            best = Some((hits, *line));
        }
    }
    if let Some((_, line)) = best {
        return u32::try_from(line).unwrap_or(1);
    }
    // Unknown column names: the first all-text row as wide as the rows that follow.
    let width = rows.iter().map(|r| r.1.len()).max().unwrap_or(0);
    rows.iter()
        .take(25)
        .find(|(_, c)| c.len() == width && width > 1 && !c.iter().any(|x| looks_like_data(x)))
        .map_or(0, |(line, _)| u32::try_from(*line).unwrap_or(1))
}

pub fn sniff(head: &[u8], options: &ParseOptions) -> ApiResult<Dialect> {
    let encoding = options.encoding.clone().unwrap_or_else(|| {
        if std::str::from_utf8(head).map_or_else(|e| e.error_len().is_none(), |_| true) {
            "utf-8".into()
        } else {
            "windows-1252".into()
        }
    });
    // A UTF-16 file has already been converted when it was staged.
    let text = decode(head, &encoding);
    let text = match text.rfind('\n') {
        Some(end) if head.len() >= HEAD_BYTES => &text[..end],
        _ => &text,
    };
    let delimiter = match options.delimiter.as_deref() {
        Some("\\t") => b'\t',
        Some(d) if d.len() == 1 && d.is_ascii() => d.as_bytes()[0],
        Some(_) => return Err(ApiError::invalid("the delimiter must be a single character")),
        None => sniff_delimiter(text),
    };
    let header_row =
        options.header_row.unwrap_or_else(|| sniff_header(&records(text, delimiter, 25)));
    Ok(Dialect { encoding, delimiter, header_row })
}

pub fn sniff_file(path: &Path, options: &ParseOptions) -> ApiResult<Dialect> {
    sniff(&Input::Path(path).head()?, options)
}

/// Every record including preamble and header. Blank lines are not records.
pub fn for_each_record(
    path: &Path,
    dialect: &Dialect,
    each: &mut dyn FnMut(RawRow) -> ApiResult<()>,
) -> ApiResult<()> {
    records_from(Box::new(File::open(path)?), dialect, each)
}

fn records_from(
    input: Box<dyn Read + '_>,
    dialect: &Dialect,
    each: &mut dyn FnMut(RawRow) -> ApiResult<()>,
) -> ApiResult<()> {
    let mut reader = Records::new(BufReader::new(input), dialect.delimiter);
    loop {
        let next = reader
            .advance()
            .map_err(|e| ApiError::invalid(format!("The file could not be read as CSV: {e}")))?;
        let Some(row_number) = next else { return Ok(()) };
        let record = &reader.record;
        // A runaway quote would otherwise gather the whole rest of the file into one record.
        if record.as_slice().len() > MAX_LINE {
            return Err(ApiError::invalid(
                "A quoted value in this file never ends. Check for a stray quotation mark.",
            ));
        }
        let cells =
            record.iter().map(|c| decode(c, &dialect.encoding).trim().to_string()).collect();
        each(RawRow { row_number, cells })?;
    }
}

/// Data rows only: what comes after the header, skipping rows with no content.
pub fn for_each_row(
    path: &Path,
    dialect: &Dialect,
    each: &mut dyn FnMut(RawRow) -> ApiResult<()>,
) -> ApiResult<()> {
    let header = i64::from(dialect.header_row);
    for_each_record(path, dialect, &mut |row| {
        if row.row_number <= header || row.cells.iter().all(String::is_empty) {
            return Ok(());
        }
        each(row)
    })
}

/// The header cells, or `Column 1`, `Column 2`, ... when there is no header row.
pub fn columns(path: &Path, dialect: &Dialect) -> ApiResult<Vec<String>> {
    let mut header = Vec::new();
    let mut width = 0;
    let mut seen = 0;
    let mut reader = Records::new(BufReader::new(File::open(path)?), dialect.delimiter);
    while let Ok(Some(line)) = reader.advance() {
        let record = &reader.record;
        width = width.max(record.len());
        if line == i64::from(dialect.header_row) {
            header =
                record.iter().map(|c| decode(c, &dialect.encoding).trim().to_string()).collect();
            break;
        }
        seen += 1;
        if seen > 50 {
            break;
        }
    }
    if header.is_empty() {
        header = (1..=width).map(|i| format!("Column {i}")).collect();
    }
    for (i, name) in header.iter_mut().enumerate() {
        if name.is_empty() {
            *name = format!("Column {}", i + 1);
        }
    }
    Ok(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redact(s: &str) -> String {
        redact_text(s)
    }

    #[test]
    fn row_numbers_are_file_lines_for_every_line_ending() {
        let text = "Title\n\nDate,Note\n1,plain\n2,\"two\nlines\"\n\n3,last";
        let want = vec![(1, 1), (3, 2), (4, 2), (5, 2), (8, 2)];
        for (ending, end) in [("\n", ""), ("\r\n", "\r\n"), ("\r", ""), ("\r\n", "")] {
            let text = text.replace('\n', ending) + end;
            let rows = records(&text, b',', 99);
            let got: Vec<_> = rows.iter().map(|(n, cells)| (*n, cells.len())).collect();
            assert_eq!(got, want, "{ending:?} {end:?}");
            assert_eq!(rows[3].1[1], "two\nlines");
            assert_eq!(rows[4].1, ["3", "last"]);
        }
        assert!(records("", b',', 9).is_empty());
    }

    #[test]
    fn masks_card_numbers_only() {
        assert_eq!(redact("card 4111111111111111 ok"), "card ************1111 ok");
        assert_eq!(redact("4111 1111 1111 1111,x"), "**** **** **** 1111,x");
        assert_eq!(redact("3782-822463-10005"), "****-******-*0005");
        assert_eq!(redact("qty 2, 5500005555555559."), "qty 2, ************5559.");
        // Fails Luhn, has no card prefix, or is part of an identifier.
        for keep in [
            "4111111111111112",
            "1234567812345670",
            "ch_4111111111111111",
            "2026-12-17 2026-12-18",
            "9999999999999999",
        ] {
            assert_eq!(redact(keep), keep);
        }
    }

    #[test]
    fn masks_accounts() {
        assert_eq!(mask_account("000123456789"), "****6789");
        assert_eq!(mask_account("4417"), "4417");
        assert_eq!(mask_account("****3306"), "****3306");
    }
}
