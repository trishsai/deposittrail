//! PDF text with positions, field extraction and fields awaiting confirmation. OCR
//! (ingest::ocr) runs only for pages with no text. Page images come from ingest::raster.
//!
//! Every value keeps its page and region. A value that affects a bill, deadline, fee or match
//! and was not read with high confidence creates nothing until the owner confirms it.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::types::{
    DuplicateFile, FieldStatus, FieldValue, ImportCounts, ImportPreview, ImportSummary,
    ImportWarning, Inspection, ParseOptions, PdfConfirmReq, PdfField, PdfFieldsReq, PdfPage,
    PdfPageReq, PreviewRow, Region, RowOutcome, RowReason, SourceKind, TextMethod,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};
use crate::ingest::csv::{redact_text, sha256_hex};
use crate::ingest::normalize::{dated, micro_text, parse_date, parse_micro};
use crate::ingest::profiles::{kind_name, norm_header};
use crate::ingest::{Staged, detect, ocr, raster, write};
use crate::money::{Money, NumberStyle};

/// Values read at or above this are used without confirmation.
const TRUSTED_PPM: i64 = 900_000;
/// Text recognition is never trusted enough to skip confirmation.
const OCR_CAP_PPM: i64 = 850_000;
const MAX_PAGES: usize = 50;

// ---- text and layout ----

#[derive(Debug, Clone)]
pub struct Segment {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub confidence_ppm: i64,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub segments: Vec<Segment>,
}

impl Line {
    pub fn text(&self) -> String {
        self.segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("  ")
    }
}

#[derive(Debug, Clone)]
pub struct Doc {
    pub pages: Vec<Vec<Line>>,
    pub method: TextMethod,
}

impl Doc {
    pub fn text(&self) -> String {
        self.pages.iter().flatten().map(Line::text).collect::<Vec<_>>().join("\n")
    }
}

struct Glyph {
    x: f64,
    y: f64,
    width: f64,
    size: f64,
    text: String,
}

#[derive(Default)]
struct Collector {
    pages: Vec<Vec<Glyph>>,
    top: f64,
    left: f64,
    glyphs: usize,
}

impl pdf_extract::OutputDev for Collector {
    fn begin_page(
        &mut self,
        _n: u32,
        media: &pdf_extract::MediaBox,
        _art: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), pdf_extract::OutputError> {
        self.top = media.ury - media.lly;
        self.left = media.llx;
        self.pages.push(Vec::new());
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        trm: &pdf_extract::Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        text: &str,
    ) -> Result<(), pdf_extract::OutputError> {
        // The text matrix is in PDF space, measured from the bottom left.
        let scale = (trm.m11 * trm.m11 + trm.m12 * trm.m12).sqrt();
        let size = font_size * (trm.m21 * trm.m21 + trm.m22 * trm.m22).sqrt();
        self.glyphs += 1;
        if let Some(page) = self.pages.last_mut().filter(|_| self.glyphs < 200_000) {
            page.push(Glyph {
                x: trm.m31 - self.left,
                y: self.top - trm.m32,
                width: width * font_size * scale,
                size: size.abs().max(1.0),
                text: text.to_string(),
            });
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
}

/// Glyphs to lines of segments; a wide gap starts a new segment (a column).
fn assemble(mut glyphs: Vec<Glyph>) -> Vec<Line> {
    glyphs.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Vec<Glyph>> = Vec::new();
    for g in glyphs {
        match rows.last_mut() {
            Some(row) if (g.y - row[0].y).abs() <= row[0].size * 0.4 => row.push(g),
            _ => rows.push(vec![g]),
        }
    }
    rows.into_iter()
        .filter_map(|mut row| {
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut segments: Vec<Segment> = Vec::new();
            let mut space = false;
            for g in row {
                if g.text.trim().is_empty() {
                    space = true;
                    continue;
                }
                match segments.last_mut() {
                    Some(s) if g.x - (s.x + s.width) <= g.size * 1.2 => {
                        if space || g.x - (s.x + s.width) > g.size * 0.2 {
                            s.text.push(' ');
                        }
                        s.text.push_str(&g.text);
                        s.width = g.x + g.width - s.x;
                        s.height = s.height.max(g.size);
                    }
                    _ => segments.push(Segment {
                        text: g.text,
                        x: g.x,
                        y: g.y - g.size * 0.8,
                        width: g.width,
                        height: g.size,
                        confidence_ppm: 1_000_000,
                    }),
                }
                space = false;
            }
            (!segments.is_empty()).then_some(Line { segments })
        })
        .collect()
}

fn extract_text(bytes: &[u8]) -> ApiResult<Doc> {
    let unreadable = || {
        ApiError::invalid("That PDF could not be read. It may be damaged or password protected.")
    };
    // The extractor panics on some malformed files.
    let collected = std::panic::catch_unwind(|| {
        let mut document = pdf_extract::Document::load_mem(bytes).ok()?;
        if document.is_encrypted() {
            document.decrypt("").ok()?;
        }
        if document.get_pages().len() > MAX_PAGES {
            return None;
        }
        let mut collector = Collector::default();
        pdf_extract::output_doc(&document, &mut collector).ok()?;
        Some(collector)
    })
    .map_err(|_| unreadable())?
    .ok_or_else(unreadable)?;
    Ok(Doc { pages: collected.pages.into_iter().map(assemble).collect(), method: TextMethod::Text })
}

/// Refuse a PDF that shows a full card number: its bytes cannot be redacted before saving.
pub(crate) fn check_storable(bytes: &[u8]) -> ApiResult<()> {
    let text = extract_text(bytes)?.text();
    if redact_text(&text) != text {
        return Err(ApiError::invalid(
            "This PDF shows a full card number, so it was not saved. Import a copy with the number blacked out.",
        ));
    }
    Ok(())
}

fn recognise(path: &Path, pages: usize) -> ApiResult<Doc> {
    let engine = ocr::system()?;
    let mut out = Vec::new();
    for page in 1..=pages.max(1) {
        let image = raster::render(path, page as u32)?;
        let mut boxes = engine.recognize(&image.png, image.width_px, image.height_px)?;
        boxes.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut lines: Vec<Line> = Vec::new();
        for b in boxes {
            let segment = Segment {
                text: redact_text(&b.text),
                x: b.x * image.width_pt,
                y: b.y * image.height_pt,
                width: b.width * image.width_pt,
                height: b.height * image.height_pt,
                confidence_ppm: b.confidence_ppm.min(OCR_CAP_PPM),
            };
            match lines.last_mut() {
                Some(l) if (segment.y - l.segments[0].y).abs() <= l.segments[0].height * 0.6 => {
                    l.segments.push(segment)
                }
                _ => lines.push(Line { segments: vec![segment] }),
            }
        }
        for line in &mut lines {
            line.segments.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        out.push(lines);
    }
    Ok(Doc { pages: out, method: TextMethod::Ocr })
}

/// Text layer first; recognise the image only when there is none.
pub fn read_document(path: &Path) -> ApiResult<Doc> {
    let doc = extract_text(&std::fs::read(path)?)?;
    if doc.text().chars().filter(|c| c.is_alphanumeric()).count() >= 12 {
        return Ok(doc);
    }
    recognise(path, doc.pages.len())
}

// ---- fields ----

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LineItem {
    pub description: String,
    pub quantity_micro: Option<i64>,
    pub unit: Option<String>,
    pub pack_size_micro: Option<i64>,
    pub pack_unit: Option<String>,
    pub unit_price_micro: Option<i64>,
    pub total_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FieldData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money: Option<Money>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// A percentage rate in parts per million.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ppm: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<LineItem>,
}

impl FieldData {
    fn display(&self) -> String {
        if let Some(l) = &self.line {
            let total = self.money.as_ref().map(Money::format_plain).unwrap_or_default();
            let quantity =
                l.quantity_micro.map(|q| format!("{} x ", micro_text(q))).unwrap_or_default();
            return format!("{quantity}{}: {total}", l.description);
        }
        if let Some(m) = &self.money {
            return match &self.text {
                Some(label) => format!("{label}: {}", m.format_plain()),
                None => m.format_plain(),
            };
        }
        if let Some(p) = self.ppm {
            return format!("{}%", micro_text(p * 100));
        }
        self.date.clone().or_else(|| self.text.clone()).unwrap_or_default()
    }

    /// [`FieldData::display`] with money and dates written for reading.
    fn read(&self) -> String {
        if let Some(l) = &self.line {
            let total = self.money.as_ref().map(Money::to_string).unwrap_or_default();
            let quantity =
                l.quantity_micro.map(|q| format!("{} x ", micro_text(q))).unwrap_or_default();
            return format!("{quantity}{}: {total}", l.description);
        }
        if let Some(m) = &self.money {
            return match &self.text {
                Some(label) => format!("{label}: {m}"),
                None => m.to_string(),
            };
        }
        match &self.date {
            Some(date) if self.ppm.is_none() => dated(date),
            _ => self.display(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Extracted {
    pub field: &'static str,
    pub raw: String,
    pub data: FieldData,
    pub page: u32,
    pub region: Region,
    pub confidence_ppm: i64,
    pub affects: Option<&'static str>,
}

fn label_of(field: &str) -> &'static str {
    match field {
        "vendor" => "Vendor",
        "issuer" => "Issued by",
        "customer" => "Customer",
        "processor" => "Processor",
        "number" => "Number",
        "issued" => "Issue date",
        "due" => "Due date",
        "total" => "Total",
        "tax" => "Tax",
        "po_number" => "Purchase order",
        "line_item" => "Line item",
        "period_end" => "Statement period ends",
        "gross_volume" => "Card sales",
        "total_fees" => "Total fees",
        "fee_line" => "Fee",
        "rate_percent" => "Percentage rate",
        "fixed_fee" => "Fixed fee per transaction",
        "monthly_fee" => "Monthly fee",
        "dispute_fee" => "Dispute fee",
        "effective_date" => "Effective date",
        _ => "Value",
    }
}

fn region(s: &Segment) -> Region {
    Region { x: s.x as f32, y: s.y as f32, width: s.width as f32, height: s.height as f32 }
}

struct Reader<'a> {
    doc: &'a Doc,
    currency: &'a str,
}

impl Reader<'_> {
    fn lines(&self) -> impl Iterator<Item = (u32, usize, &Line)> {
        self.doc
            .pages
            .iter()
            .enumerate()
            .flat_map(|(p, lines)| lines.iter().enumerate().map(move |(i, l)| (p as u32 + 1, i, l)))
    }

    fn money(&self, text: &str) -> Option<i64> {
        let t = text.trim();
        if !t.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        Money::parse(t, self.currency, NumberStyle::Auto).ok().map(|m| m.minor)
    }

    fn date(text: &str) -> Option<String> {
        parse_date(text.trim(), None, false, &jiff::tz::TimeZone::UTC).ok().map(|d| d.0)
    }

    /// The value written after one of `labels`: in the same segment, to the right, or below.
    /// Returns the value's segment text, its box and how sure the placement makes us.
    fn labelled(
        &self,
        labels: &[&str],
        accept: &dyn Fn(&str) -> bool,
    ) -> Option<(u32, Segment, String, i64)> {
        for label in labels {
            for (page, index, line) in self.lines() {
                for (i, segment) in line.segments.iter().enumerate() {
                    let lower = segment.text.to_lowercase();
                    let Some(rest) = lower.strip_prefix(label) else { continue };
                    // "total" must not match "totals" or "invoice" match "invoiced".
                    if rest.chars().next().is_some_and(char::is_alphanumeric) {
                        continue;
                    }
                    let tail = segment
                        .text
                        .get(label.len()..)
                        .unwrap_or_default()
                        .trim_start_matches([' ', ':', '#', '.'])
                        .trim();
                    if !tail.is_empty() {
                        if accept(tail) {
                            return Some((page, segment.clone(), tail.to_string(), 970_000));
                        }
                        continue;
                    }
                    if let Some(next) = line.segments.get(i + 1).filter(|n| accept(&n.text)) {
                        return Some((page, next.clone(), next.text.clone(), 960_000));
                    }
                    let below = self.doc.pages[page as usize - 1].get(index + 1).and_then(|l| {
                        l.segments
                            .iter()
                            .find(|s| (s.x - segment.x).abs() < 30.0 && accept(&s.text))
                    });
                    if let Some(s) = below {
                        return Some((page, s.clone(), s.text.clone(), 910_000));
                    }
                }
            }
        }
        None
    }

    fn push(
        &self,
        out: &mut Vec<Extracted>,
        field: &'static str,
        found: Option<(u32, Segment, String, i64)>,
        data: impl Fn(&str) -> Option<FieldData>,
        affects: Option<&'static str>,
    ) {
        let Some((page, segment, raw, confidence)) = found else { return };
        let Some(data) = data(&raw) else { return };
        out.push(Extracted {
            field,
            raw: segment.text.clone(),
            data,
            page,
            region: region(&segment),
            confidence_ppm: confidence.min(segment.confidence_ppm),
            affects,
        });
    }

    fn money_field(
        &self,
        out: &mut Vec<Extracted>,
        field: &'static str,
        labels: &[&str],
        affects: Option<&'static str>,
    ) {
        let found = self.labelled(labels, &|t| self.money(t).is_some() && !t.contains('%'));
        self.push(
            out,
            field,
            found,
            |raw| {
                self.money(raw).map(|m| FieldData {
                    money: Some(Money::new(m, self.currency)),
                    ..Default::default()
                })
            },
            affects,
        );
    }

    fn date_field(
        &self,
        out: &mut Vec<Extracted>,
        field: &'static str,
        labels: &[&str],
        affects: Option<&'static str>,
    ) {
        let found = self.labelled(labels, &|t| Self::date(t).is_some());
        self.push(
            out,
            field,
            found,
            |raw| Self::date(raw).map(|d| FieldData { date: Some(d), ..Default::default() }),
            affects,
        );
    }

    fn text_field(
        &self,
        out: &mut Vec<Extracted>,
        field: &'static str,
        labels: &[&str],
        need_digit: bool,
        affects: Option<&'static str>,
    ) {
        let found = self.labelled(labels, &|t| {
            !need_digit || (t.chars().any(|c| c.is_ascii_digit()) && Self::date(t).is_none())
        });
        self.push(
            out,
            field,
            found,
            |raw| Some(FieldData { text: Some(redact_text(raw)), ..Default::default() }),
            affects,
        );
    }

    /// The name at the head of the first page.
    fn heading(
        &self,
        out: &mut Vec<Extracted>,
        field: &'static str,
        affects: &'static str,
        known: &[String],
    ) {
        let skip = [
            "invoice",
            "statement",
            "credit memo",
            "bill",
            "receipt",
            "tax invoice",
            "merchant statement",
        ];
        let Some(first_page) = self.doc.pages.first() else { return };
        let candidates: Vec<&Segment> = first_page
            .iter()
            .take(6)
            .flat_map(|l| &l.segments)
            .filter(|s| {
                s.text.chars().filter(|c| c.is_alphabetic()).count() >= 3
                    && !skip.contains(&norm_header(&s.text).as_str())
            })
            .collect();
        // A name already on file is certain; otherwise the largest text near the top.
        let by_name = candidates
            .iter()
            .find(|s| known.iter().any(|k| *k == norm_header(&s.text)))
            .map(|s| (*s, 980_000));
        let largest = candidates.iter().fold(None::<&Segment>, |best, s| match best {
            Some(b) if b.height >= s.height => Some(b),
            _ => Some(s),
        });
        let found = by_name.or_else(|| largest.map(|s| (s, 850_000)));
        if let Some((s, confidence)) = found {
            out.push(Extracted {
                field,
                raw: s.text.clone(),
                data: FieldData { text: Some(redact_text(s.text.trim())), ..Default::default() },
                page: 1,
                region: region(s),
                confidence_ppm: confidence.min(s.confidence_ppm),
                affects: Some(affects),
            });
        }
    }

    /// Rows of the table that has a description column and an amount column.
    fn line_items(&self, out: &mut Vec<Extracted>) {
        let column_of = |h: &str| -> Option<&'static str> {
            Some(match norm_header(h).as_str() {
                "description" | "item" | "product" => "description",
                "qty" | "quantity" => "quantity",
                "unit" | "uom" => "unit",
                "pack" | "pack size" | "size" => "pack",
                "unit price" | "price" | "rate" => "price",
                "amount" | "total" | "line total" => "amount",
                _ => return None,
            })
        };
        for (p, lines) in self.doc.pages.iter().enumerate() {
            let Some(head) = lines.iter().position(|l| {
                let names: Vec<&str> =
                    l.segments.iter().filter_map(|s| column_of(&s.text)).collect();
                names.contains(&"description") && names.contains(&"amount")
            }) else {
                continue;
            };
            let columns: Vec<(&str, &Segment)> = lines[head]
                .segments
                .iter()
                .filter_map(|s| column_of(&s.text).map(|c| (c, s)))
                .collect();
            for line in &lines[head + 1..] {
                let first = line.text().to_lowercase();
                if ["subtotal", "total", "tax", "sales tax", "amount due", "balance"]
                    .iter()
                    .any(|w| first.starts_with(w))
                {
                    break;
                }
                let mut item = LineItem::default();
                let mut total = None;
                for segment in &line.segments {
                    // Text is left aligned and numbers right aligned, so compare both edges.
                    let near = columns.iter().min_by(|a, b| {
                        let d = |h: &Segment| {
                            (segment.x - h.x)
                                .abs()
                                .min((segment.x + segment.width - h.x - h.width).abs())
                        };
                        d(a.1).total_cmp(&d(b.1))
                    });
                    let value = segment.text.trim();
                    match near.map(|n| n.0) {
                        Some("description") => item.description = redact_text(value),
                        Some("quantity") => {
                            item.quantity_micro = parse_micro(value, NumberStyle::Auto).ok()
                        }
                        Some("unit") => item.unit = Some(value.to_string()),
                        Some("pack") => {
                            let (size, unit) = value.split_once(' ').unwrap_or((value, ""));
                            item.pack_size_micro = parse_micro(size, NumberStyle::Auto).ok();
                            item.pack_unit = (!unit.is_empty()).then(|| unit.to_string());
                        }
                        Some("price") => {
                            item.unit_price_micro = parse_micro(value, NumberStyle::Auto).ok()
                        }
                        Some("amount") => total = self.money(value),
                        _ => {}
                    }
                }
                let Some(total) = total.filter(|_| !item.description.is_empty()) else { continue };
                item.total_minor = total;
                let (Some(a), Some(b)) = (line.segments.first(), line.segments.last()) else {
                    continue;
                };
                let area = Region {
                    x: a.x as f32,
                    y: a.y as f32,
                    width: (b.x + b.width - a.x) as f32,
                    height: a.height as f32,
                };
                out.push(Extracted {
                    field: "line_item",
                    raw: redact_text(&line.text()),
                    data: FieldData {
                        money: Some(Money::new(total, self.currency)),
                        line: Some(item),
                        ..Default::default()
                    },
                    page: p as u32 + 1,
                    region: area,
                    confidence_ppm: line
                        .segments
                        .iter()
                        .map(|s| s.confidence_ppm)
                        .min()
                        .unwrap_or(0)
                        .min(950_000),
                    affects: Some("bill lines"),
                });
            }
        }
    }

    fn fee_lines(&self, out: &mut Vec<Extracted>) {
        for (page, _, line) in self.lines() {
            let Some(label) = line.segments.first() else { continue };
            let lower = label.text.to_lowercase();
            let is_fee = ["fee", "charge", "discount"].iter().any(|w| lower.contains(w));
            if !is_fee || lower.starts_with("total") || lower.contains("chargeback amount") {
                continue;
            }
            // The last amount on the line; rates such as 2.95% are not amounts.
            let Some(value) = line
                .segments
                .iter()
                .skip(1)
                .rev()
                .find(|s| !s.text.contains('%') && self.money(&s.text).is_some())
            else {
                continue;
            };
            let Some(amount) = self.money(&value.text) else { continue };
            out.push(Extracted {
                field: "fee_line",
                raw: redact_text(&line.text()),
                data: FieldData {
                    text: Some(redact_text(label.text.trim())),
                    money: Some(Money::new(amount, self.currency)),
                    ..Default::default()
                },
                page,
                region: region(value),
                confidence_ppm: value.confidence_ppm.min(label.confidence_ppm).min(960_000),
                affects: Some("processor fees"),
            });
        }
    }

    fn contract_terms(&self, out: &mut Vec<Extracted>) {
        for (page, _, line) in self.lines() {
            let text = line.text();
            let lower = text.to_lowercase();
            let Some(segment) = line.segments.first() else { continue };
            let words: Vec<&str> = text.split_whitespace().collect();
            let mut term = |field: &'static str, data: FieldData| {
                if !out.iter().any(|e| e.field == field) {
                    out.push(Extracted {
                        field,
                        raw: redact_text(&text),
                        data,
                        page,
                        region: region(segment),
                        confidence_ppm: segment.confidence_ppm.min(880_000),
                        affects: Some("expected fees"),
                    });
                }
            };
            let percent =
                words.iter().find_map(|w| w.trim_end_matches([',', '.', ';']).strip_suffix('%'));
            if let Some(ppm) = percent.and_then(|p| parse_micro(p, NumberStyle::Auto).ok()) {
                term("rate_percent", FieldData { ppm: Some(ppm / 100), ..Default::default() });
            }
            let amount = words
                .iter()
                .filter(|w| w.starts_with('$'))
                .find_map(|w| self.money(w.trim_end_matches([',', '.', ';'])));
            if let Some(amount) = amount {
                let data = FieldData {
                    money: Some(Money::new(amount, self.currency)),
                    ..Default::default()
                };
                if lower.contains("month") {
                    term("monthly_fee", data);
                } else if lower.contains("dispute") || lower.contains("chargeback") {
                    term("dispute_fee", data);
                } else if lower.contains("transaction") || lower.contains('%') {
                    term("fixed_fee", data);
                }
            }
        }
        self.date_field(
            out,
            "effective_date",
            &["effective date", "effective from", "effective"],
            Some("expected fees"),
        );
    }
}

/// Extract the fields for a PDF of this kind. `known` holds names already on file.
pub fn extract(
    doc: &Doc,
    kind: SourceKind,
    currency: &str,
    known: &[String],
    own_name: &str,
) -> Vec<Extracted> {
    let r = Reader { doc, currency };
    let mut out = Vec::new();
    match kind {
        SourceKind::PdfStatement => {
            r.heading(&mut out, "processor", "processor fees", known);
            let found = r.labelled(&["statement period", "period", "statement date"], &|t| {
                t.chars().any(|c| c.is_ascii_digit())
            });
            r.push(
                &mut out,
                "period_end",
                found,
                |raw| {
                    // "Nov 1 - Nov 30, 2026" or "2026-11-01 to 2026-11-30": the last date.
                    let last = raw.split([' ']).collect::<Vec<_>>();
                    let tail = [" to ", " - ", "–", "—"]
                        .iter()
                        .find_map(|sep| raw.rsplit_once(sep).map(|p| p.1.to_string()));
                    let tail = tail.or_else(|| Some(last.join(" ")));
                    tail.and_then(|t| Reader::date(&t))
                        .map(|d| FieldData { date: Some(d), ..Default::default() })
                },
                Some("fee date"),
            );
            r.money_field(
                &mut out,
                "gross_volume",
                &["gross sales", "card sales", "total sales", "card volume", "sales volume"],
                None,
            );
            r.money_field(&mut out, "total_fees", &["total fees"], None);
            r.fee_lines(&mut out);
        }
        SourceKind::PdfContract => {
            r.heading(&mut out, "processor", "expected fees", known);
            r.contract_terms(&mut out);
        }
        _ => {
            r.heading(&mut out, "vendor", "bill vendor", known);
            r.text_field(
                &mut out,
                "customer",
                &["bill to", "billed to"],
                false,
                Some("invoice customer"),
            );
            r.text_field(
                &mut out,
                "number",
                &["invoice number", "invoice no", "invoice #", "bill number", "invoice"],
                true,
                Some("bill number"),
            );
            r.date_field(
                &mut out,
                "issued",
                &["invoice date", "date of issue", "issue date", "bill date", "date"],
                Some("bill date"),
            );
            r.date_field(
                &mut out,
                "due",
                &["due date", "payment due", "due by", "due"],
                Some("bill due date"),
            );
            r.money_field(
                &mut out,
                "total",
                &["total due", "amount due", "balance due", "invoice total", "total"],
                Some("bill amount"),
            );
            r.money_field(&mut out, "tax", &["sales tax", "tax"], Some("bill tax"));
            r.text_field(
                &mut out,
                "po_number",
                &["po number", "purchase order", "po #", "po"],
                true,
                None,
            );
            r.line_items(&mut out);
        }
    }
    // Our own invoice to a customer: the heading is this business, not a vendor.
    if out.iter().any(|e| {
        e.field == "vendor"
            && e.data.text.as_deref().is_some_and(|t| norm_header(t) == norm_header(own_name))
    }) {
        for e in &mut out {
            if e.field == "vendor" {
                e.field = "issuer";
            }
            e.affects = e.affects.map(|a| match a {
                "bill number" => "invoice number",
                "bill date" => "invoice date",
                "bill due date" => "invoice due date",
                "bill amount" => "invoice amount",
                "bill tax" => "invoice tax",
                "bill lines" => "invoice lines",
                other => other,
            });
        }
    }
    out
}

// ---- storing and records ----

struct Stored {
    id: i64,
    source_row: i64,
    field: String,
    data: FieldData,
    confidence_ppm: i64,
    status: String,
    target: Option<(String, i64)>,
}

fn load_fields(conn: &Connection, file: i64) -> ApiResult<Vec<Stored>> {
    let mut stmt = conn.prepare(
        "SELECT id, source_row_id, field, value_json, confidence_ppm, status, target_kind, target_id
         FROM pdf_fields WHERE source_file_id = ?1 AND source_row_id IS NOT NULL ORDER BY id",
    )?;
    let rows = stmt
        .query_map([file], |r| {
            let data: String = r.get(3)?;
            let target: Option<String> = r.get(6)?;
            Ok(Stored {
                id: r.get(0)?,
                source_row: r.get(1)?,
                field: r.get(2)?,
                data: serde_json::from_str(&data).unwrap_or_default(),
                confidence_ppm: r.get(4)?,
                status: r.get(5)?,
                target: target.zip(r.get(7)?),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

impl Stored {
    fn trusted(&self) -> bool {
        matches!(self.status.as_str(), "confirmed" | "corrected")
            || (self.status == "unconfirmed" && self.confidence_ppm >= TRUSTED_PPM)
    }
}

fn set_row(
    conn: &Connection,
    source_row: i64,
    outcome: RowOutcome,
    reason: Option<&str>,
    rec: Option<(&str, i64)>,
) -> ApiResult<()> {
    conn.execute(
        "UPDATE source_rows SET outcome = ?2, reason_code = ?3, reason = ?4,
             raw_json = CASE WHEN ?5 IS NULL THEN raw_json ELSE json_set(raw_json, '$.rec', json_object('kind', ?5, 'id', ?6)) END
         WHERE id = ?1",
        params![source_row, crate::ingest::outcome_name(outcome), reason.map(|_| "needs_confirmation"), reason, rec.map(|r| r.0), rec.map(|r| r.1)],
    )?;
    Ok(())
}

fn set_target(conn: &Connection, field: &Stored, kind: &str, id: i64) -> ApiResult<()> {
    conn.execute(
        "UPDATE pdf_fields SET target_kind = ?2, target_id = ?3 WHERE id = ?1",
        params![field.id, kind, id],
    )?;
    set_row(conn, field.source_row, RowOutcome::Accepted, None, Some((kind, id)))
}

const CONFIRM: &str = "Confirm the values from this document before they are used.";

fn fee_kind(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("dispute") || n.contains("chargeback") {
        "dispute"
    } else if n.contains("adjust") {
        "adjustment"
    } else if n.contains("instant") {
        "instant_payout"
    } else if ["month", "network", "access", "statement", "service", "annual", "pci"]
        .iter()
        .any(|w| n.contains(w))
    {
        "monthly"
    } else if ["processing", "transaction", "discount", "card fee", "per-item", "per item"]
        .iter()
        .any(|w| n.contains(w))
    {
        "transaction"
    } else {
        "other"
    }
}

/// Create whatever the trusted values are enough for. Safe to call again after a confirmation.
fn apply(
    conn: &Connection,
    business: i64,
    file: i64,
    kind: SourceKind,
    options: &ParseOptions,
) -> ApiResult<()> {
    let fields = load_fields(conn, file)?;
    let (currency, own): (String, String) = {
        let b = crate::business::get(conn, business)?;
        (b.currency, b.name)
    };
    let find = |name: &str| fields.iter().find(|f| f.field == name && f.status != "rejected");
    let trusted = |name: &str| find(name).filter(|f| f.trusted());
    let waiting: Vec<&Stored> =
        fields.iter().filter(|f| f.target.is_none() && f.status != "rejected").collect();
    for f in &waiting {
        let outcome = if f.trusted() { RowOutcome::Accepted } else { RowOutcome::NeedsReview };
        set_row(conn, f.source_row, outcome, (!f.trusted()).then_some(CONFIRM), None)?;
    }
    match kind {
        SourceKind::PdfStatement => {
            let date = trusted("period_end").and_then(|f| f.data.date.clone());
            let name = trusted("processor").and_then(|f| f.data.text.clone());
            let chosen = options.processor_id.is_some() || options.account_name.is_some();
            let (Some(date), true) = (date, name.is_some() || chosen) else {
                for f in waiting.iter().filter(|f| f.field == "fee_line") {
                    set_row(
                        conn,
                        f.source_row,
                        RowOutcome::NeedsReview,
                        Some("Confirm the processor name and statement period first."),
                        None,
                    )?;
                }
                return Ok(());
            };
            let processor = crate::ingest::resolve_processor(
                conn,
                business,
                kind,
                options,
                name.as_deref().unwrap_or("Card processor"),
            )?;
            for f in waiting.iter().filter(|f| f.field == "fee_line" && f.trusted()) {
                let (Some(label), Some(money)) = (&f.data.text, &f.data.money) else { continue };
                conn.execute(
                    "INSERT INTO processor_fees (business_id, processor_id, fee_kind, original_name, amount_minor, currency, charged_on, source_row_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![business, processor, fee_kind(label), label, money.minor, currency, date, f.source_row],
                )?;
                set_target(conn, f, "processor_fee", conn.last_insert_rowid())?;
            }
            write::link(conn, business)?;
        }
        SourceKind::PdfContract => {}
        _ => {
            // All values that decide what is owed and when must be settled together.
            let ours = find("issuer").is_some()
                || find("vendor")
                    .and_then(|f| f.data.text.as_deref())
                    .is_some_and(|t| norm_header(t) == norm_header(&own));
            // The other party is the customer on our own invoice and the vendor otherwise.
            let needed = [
                if ours { "customer" } else { "vendor" },
                "number",
                "issued",
                "due",
                "total",
                "tax",
            ];
            let unsettled = fields.iter().any(|f| {
                needed.contains(&f.field.as_str()) && f.status != "rejected" && !f.trusted()
            });
            let party = if ours { trusted("customer") } else { trusted("vendor") };
            let total = trusted("total");
            let issued = trusted("issued");
            let existing = fields.iter().find_map(|f| f.target.clone());
            let target = match existing {
                Some(t) => Some(t),
                None => {
                    let (false, Some(party), Some(total), Some(issued)) =
                        (unsettled, party, total, issued)
                    else {
                        for f in &waiting {
                            let reason = if f.trusted() {
                                "Waiting for the vendor, date and total to be confirmed."
                            } else {
                                CONFIRM
                            };
                            set_row(
                                conn,
                                f.source_row,
                                RowOutcome::NeedsReview,
                                Some(reason),
                                None,
                            )?;
                        }
                        return Ok(());
                    };
                    let (Some(name), Some(amount), Some(date)) = (
                        party.data.text.as_deref(),
                        total.data.money.as_ref(),
                        issued.data.date.as_deref(),
                    ) else {
                        return Ok(());
                    };
                    let number = trusted("number").and_then(|f| f.data.text.as_deref());
                    let due = trusted("due").and_then(|f| f.data.date.as_deref());
                    let tax =
                        trusted("tax").and_then(|f| f.data.money.as_ref()).map_or(0, |m| m.minor);
                    if ours {
                        let customer = write::customer_id(conn, business, name)?;
                        let number = number.unwrap_or("(no number)");
                        let found: Option<i64> = conn
                            .query_row("SELECT id FROM customer_invoices WHERE business_id = ?1 AND customer_id = ?2 AND number = ?3", params![business, customer, number], |r| r.get(0))
                            .optional()?;
                        let id = match found {
                            Some(id) => id,
                            None => {
                                conn.execute(
                                    "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on, amount_minor, tax_minor, currency, source_row_id)
                                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                                    params![business, customer, number, date, due, amount.minor, tax, currency, total.source_row],
                                )?;
                                conn.last_insert_rowid()
                            }
                        };
                        Some(("invoice".to_string(), id))
                    } else {
                        let vendor = write::vendor_id(conn, business, name)?;
                        let po = trusted("po_number").and_then(|f| f.data.text.as_deref());
                        let po_id: Option<i64> = match po {
                            Some(n) => conn
                                .query_row("SELECT id FROM purchase_orders WHERE business_id = ?1 AND vendor_id = ?2 AND number = ?3", params![business, vendor, n], |r| r.get(0))
                                .optional()?,
                            None => None,
                        };
                        conn.execute(
                            "INSERT INTO vendor_bills (business_id, vendor_id, number, number_norm, issued_on, due_on, amount_minor, tax_minor, currency, po_id, source_row_id)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                            params![business, vendor, number, number.map(write::norm_number), date, due, amount.minor, tax, currency, po_id, total.source_row],
                        )?;
                        Some(("vendor_bill".to_string(), conn.last_insert_rowid()))
                    }
                }
            };
            let Some((target_kind, target)) = target else { return Ok(()) };
            let vendor: Option<i64> = conn
                .query_row("SELECT vendor_id FROM vendor_bills WHERE id = ?1", [target], |r| {
                    r.get(0)
                })
                .optional()?;
            for f in &waiting {
                if f.field == "line_item" {
                    if !f.trusted() {
                        continue;
                    }
                    if let (Some(line), Some(vendor), "vendor_bill") =
                        (&f.data.line, vendor, target_kind.as_str())
                    {
                        write::add_bill_line(
                            conn,
                            business,
                            target,
                            vendor,
                            &write::BillLine {
                                line_no: None,
                                kind: None,
                                description: &line.description,
                                sku: None,
                                quantity: line.quantity_micro,
                                unit: line.unit.as_deref(),
                                pack_size: line.pack_size_micro,
                                pack_unit: line.pack_unit.as_deref(),
                                unit_price: line.unit_price_micro,
                                total: line.total_minor,
                            },
                            &currency,
                            f.source_row,
                        )?;
                    }
                }
                set_target(conn, f, &target_kind, target)?;
            }
        }
    }
    if kind == SourceKind::PdfContract {
        for f in &waiting {
            let outcome = if f.trusted() { RowOutcome::Accepted } else { RowOutcome::NeedsReview };
            set_row(conn, f.source_row, outcome, (!f.trusted()).then_some(CONFIRM), None)?;
        }
    }
    Ok(())
}

fn counts(conn: &Connection, batch: i64) -> ApiResult<ImportCounts> {
    let mut counts = ImportCounts::zero();
    let mut stmt = conn.prepare("SELECT outcome FROM source_rows WHERE import_batch_id = ?1")?;
    for outcome in stmt.query_map([batch], |r| r.get::<_, String>(0))? {
        counts.add(crate::ingest::outcome_from(&outcome?));
    }
    Ok(counts)
}

struct Prepared {
    kind: SourceKind,
    doc: Doc,
    fields: Vec<Extracted>,
}

fn known_names(conn: &Connection, business: i64) -> ApiResult<Vec<String>> {
    let names = conn
        .prepare(
            "SELECT name FROM vendors WHERE business_id = ?1 UNION SELECT name FROM processors WHERE business_id = ?1
             UNION SELECT name FROM businesses WHERE id = ?1 ORDER BY 1",
        )?
        .query_map([business], |r| r.get::<_, String>(0))?
        .map(|n| n.map(|n| norm_header(&n)))
        .collect::<Result<_, _>>()?;
    Ok(names)
}

fn prepare(
    ctx: &Ctx,
    business: i64,
    staged: &Staged,
    kind: Option<SourceKind>,
) -> ApiResult<Prepared> {
    let doc = read_document(&staged.path)?;
    let kind = kind.unwrap_or_else(|| detect::detect_pdf(&doc.text()).kind);
    let kind = match kind {
        SourceKind::PdfInvoice | SourceKind::PdfStatement | SourceKind::PdfContract => kind,
        SourceKind::Unknown => SourceKind::PdfInvoice,
        _ => {
            return Err(ApiError::invalid(
                "that file type only applies to spreadsheets, not PDF files",
            ));
        }
    };
    let (currency, name, known) = ctx.db.read(|c| {
        let b = crate::business::get(c, business)?;
        Ok((b.currency, b.name, known_names(c, business)?))
    })?;
    let fields = extract(&doc, kind, &currency, &known, &name);
    Ok(Prepared { kind, doc, fields })
}

/// Store the file, its fields and whatever can be created from them.
fn store(
    conn: &Connection,
    business: i64,
    staged: &Staged,
    p: &Prepared,
    options: &ParseOptions,
) -> ApiResult<(i64, i64)> {
    crate::ingest::claim_file(conn, business, &staged.sha256)?;
    let pages = p.doc.pages.len() as u32;
    let file =
        crate::ingest::upsert_source_file(conn, business, staged, p.kind, None, Some(pages))?;
    conn.execute(
        "INSERT INTO import_batches (business_id, source_file_id, source_kind, status, options_json, created_at)
         VALUES (?1, ?2, ?3, 'preview', ?4, ?5)",
        params![business, file, kind_name(p.kind), serde_json::to_string(options)?, crate::dates::now_utc()],
    )?;
    let batch = conn.last_insert_rowid();
    conn.execute("UPDATE import_batches SET mapping_json = '{\"columns\":[\"Field\",\"Text\"]}' WHERE id = ?1", [batch])?;
    let method = if p.doc.method == TextMethod::Ocr { "ocr" } else { "text" };
    for (i, f) in p.fields.iter().enumerate() {
        let region = serde_json::to_string(&f.region)?;
        conn.execute(
            "INSERT INTO source_rows (business_id, source_file_id, import_batch_id, row_number, page, region_json, raw_json, row_hash, outcome)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'needs_review')",
            params![business, file, batch, i as i64 + 1, f.page, region, json!({ "cells": [label_of(f.field), f.raw] }).to_string(),
                sha256_hex(format!("pdf\u{1f}{}\u{1f}{i}", staged.sha256).as_bytes())],
        )?;
        conn.execute(
            "INSERT INTO pdf_fields (business_id, source_file_id, source_row_id, page, field, raw_text, value_json, region_json, confidence_ppm, method, affects)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![business, file, conn.last_insert_rowid(), f.page, f.field, f.raw, serde_json::to_string(&f.data)?, region,
                f.confidence_ppm.clamp(0, 1_000_000), method, f.affects],
        )?;
    }
    apply(conn, business, file, p.kind, options)?;
    Ok((batch, file))
}

pub(crate) fn inspect(
    ctx: &Ctx,
    business: i64,
    staged: &Staged,
    forced: Option<SourceKind>,
    duplicate_of: Option<DuplicateFile>,
) -> ApiResult<Inspection> {
    let mut warnings = Vec::new();
    let mut warn = |code: &str, message: &str| {
        warnings.push(ImportWarning {
            code: code.into(),
            message: message.into(),
            row_number: None,
        })
    };
    let (prepared, detection) = match prepare(ctx, business, staged, forced) {
        Ok(p) => {
            let detection = detect::detect_pdf(&p.doc.text());
            (Some(p), detection)
        }
        Err(e @ ApiError::Unavailable(_)) => {
            warn("ocr_unavailable", &e.to_string());
            (None, detect::detect_pdf(""))
        }
        Err(e) => return Err(e),
    };
    let fields: &[Extracted] = prepared.as_ref().map_or(&[], |p| &p.fields);
    if prepared.as_ref().is_some_and(|p| p.doc.method == TextMethod::Ocr) {
        warn(
            "scanned",
            "This is a scanned page. Check each value against the picture before confirming.",
        );
    }
    if prepared.is_some() && fields.is_empty() {
        warn("nothing_found", "No values could be read from this document.");
    }
    if duplicate_of.is_some() {
        warn("already_imported", "This exact file was already imported.");
    }
    let kind = prepared.as_ref().map_or(forced.unwrap_or(SourceKind::Unknown), |p| p.kind);
    Ok(Inspection {
        inspection_id: staged.sha256.clone(),
        file_name: staged.name.clone(),
        sha256: staged.sha256.clone(),
        size_bytes: staged.size_bytes,
        detected: kind,
        confidence_ppm: if forced.is_some() { 1_000_000 } else { detection.confidence_ppm },
        reasons: match fields.iter().find(|f| f.field == "issuer") {
            Some(_) => {
                let to = fields.iter().find(|f| f.field == "customer");
                let to = to.map_or_else(|| "a customer".into(), |f| f.data.read());
                vec![format!("This is your own invoice to {to}, not a bill to pay.")]
            }
            None => detection.reasons,
        },
        encoding: None,
        delimiter: None,
        header_row: None,
        columns: vec!["Field".into(), "Value".into()],
        preview_rows: fields
            .iter()
            .map(|f| vec![label_of(f.field).to_string(), f.data.read()])
            .collect(),
        total_rows: fields.len() as i64,
        mapping: Vec::new(),
        options: ParseOptions::default(),
        warnings,
        duplicate_of,
        template_id: None,
        page_count: prepared.map(|p| p.doc.pages.len() as u32),
    })
}

pub(crate) fn preview(
    ctx: &Ctx,
    business: i64,
    staged: &Staged,
    kind: SourceKind,
) -> ApiResult<ImportPreview> {
    let p = prepare(ctx, business, staged, Some(kind))?;
    let mut out = None;
    let rolled_back = ctx.db.write(|tx| -> ApiResult<()> {
        let (batch, _) = store(tx, business, staged, &p, &ParseOptions::default())?;
        let outcomes: Vec<(String, Option<String>)> = tx
            .prepare(
                "SELECT outcome, reason FROM source_rows WHERE import_batch_id = ?1 ORDER BY id",
            )?
            .query_map([batch], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let rows = p
            .fields
            .iter()
            .zip(outcomes)
            .enumerate()
            .map(|(i, (f, (outcome, reason)))| PreviewRow {
                row_number: i as i64 + 1,
                raw: vec![label_of(f.field).to_string(), f.raw.clone()],
                normalized: vec![FieldValue { field: f.field.to_string(), value: f.data.read() }],
                outcome: crate::ingest::outcome_from(&outcome),
                reasons: reason
                    .map(|message| {
                        vec![RowReason {
                            code: "needs_confirmation".into(),
                            message,
                            field: Some(f.field.into()),
                        }]
                    })
                    .unwrap_or_default(),
            })
            .collect();
        out = Some(ImportPreview { counts: counts(tx, batch)?, rows, warnings: Vec::new() });
        Err(ApiError::internal("preview"))
    });
    match (out, rolled_back) {
        (Some(preview), _) => Ok(preview),
        (None, Err(e)) => Err(e),
        (None, Ok(())) => Err(ApiError::internal("the preview did not run")),
    }
}

pub(crate) fn commit(
    ctx: &Ctx,
    business: i64,
    staged: &Staged,
    kind: SourceKind,
    options: &ParseOptions,
) -> ApiResult<ImportSummary> {
    let p = prepare(ctx, business, staged, Some(kind))?;
    // The file is in place before the records that point at it.
    crate::ingest::keep_file(ctx, business, staged)?;
    ctx.db.write(|tx| {
        let (batch_id, file_id) = store(tx, business, staged, &p, options)?;
        let counts = counts(tx, batch_id)?;
        crate::ingest::finish_batch(tx, business, batch_id, &counts)?;
        Ok(ImportSummary { batch_id, file_id, counts })
    })
}

// ---- ops ----

struct FileRow {
    /// `None` once the stored copy is gone; the values read from it are still there.
    path: Option<std::path::PathBuf>,
    pages: u32,
}

fn pdf_file(ctx: &Ctx, business: i64, file: i64) -> ApiResult<FileRow> {
    let (stored, pages): (Option<String>, u32) = ctx.db.read(|c| {
        c.query_row(
            "SELECT stored_path, coalesce(page_count, 1) FROM source_files WHERE business_id = ?1 AND id = ?2 AND media_type = 'application/pdf' AND stored_path IS NOT NULL",
            params![business, file],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that document"))
    })?;
    Ok(FileRow { path: stored.map(|s| ctx.data_dir.join(s)), pages })
}

/// Op `pdf_page`. Rasterise one page to pages/<file>/<n>.png and return its size.
pub fn page(ctx: &Ctx, req: PdfPageReq) -> ApiResult<PdfPage> {
    let file = pdf_file(ctx, req.business_id, req.file_id)?;
    if req.page == 0 || req.page > file.pages {
        return Err(ApiError::invalid(format!("the document has {} pages", file.pages)));
    }
    let Some(path) = file.path else {
        return Err(ApiError::Unavailable(
            "The original document is no longer stored. Import it again to see its pages.".into(),
        ));
    };
    let relative = format!("pages/{}/{}.png", req.file_id, req.page);
    let image = raster::render(&path, req.page)?;
    let target = ctx.data_dir.join(&relative);
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
        crate::db::restrict_permissions(dir)?;
    }
    std::fs::write(&target, &image.png)?;
    crate::db::restrict_permissions(&target)?;
    let ocr: bool = ctx.db.read(|c| {
        Ok(c.prepare("SELECT 1 FROM pdf_fields WHERE source_file_id = ?1 AND method = 'ocr'")?
            .exists([req.file_id])?)
    })?;
    Ok(PdfPage {
        file_id: req.file_id,
        page: req.page,
        page_count: file.pages,
        width: image.width_pt as f32,
        height: image.height_pt as f32,
        image_path: relative,
        method: if ocr { TextMethod::Ocr } else { TextMethod::Text },
    })
}

fn field_rows(
    conn: &Connection,
    business: i64,
    file: i64,
    only: Option<i64>,
) -> ApiResult<Vec<PdfField>> {
    let mut stmt = conn.prepare(
        "SELECT id, field, raw_text, value_json, page, region_json, confidence_ppm, method, status, affects
         FROM pdf_fields WHERE business_id = ?1 AND source_file_id = ?2 AND (?3 IS NULL OR id = ?3) ORDER BY id",
    )?;
    let rows = stmt
        .query_map(params![business, file, only], |r| {
            let field: String = r.get(1)?;
            let data: Option<String> = r.get(3)?;
            let data: FieldData =
                data.and_then(|d| serde_json::from_str(&d).ok()).unwrap_or_default();
            let region: Option<String> = r.get(5)?;
            Ok(PdfField {
                id: r.get(0)?,
                file_id: file,
                label: match (&data.text, field.as_str()) {
                    (Some(name), "fee_line") => name.clone(),
                    _ => label_of(&field).to_string(),
                },
                raw_text: r.get(2)?,
                value: match (&data.money, field.as_str()) {
                    (Some(m), "fee_line") => m.format_plain(),
                    _ => data.display(),
                },
                money: data.money,
                date: data.date,
                page: r.get(4)?,
                region: region.and_then(|s| serde_json::from_str(&s).ok()),
                confidence_ppm: r.get(6)?,
                method: if r.get::<_, String>(7)? == "ocr" {
                    TextMethod::Ocr
                } else {
                    TextMethod::Text
                },
                status: match r.get::<_, String>(8)?.as_str() {
                    "confirmed" => FieldStatus::Confirmed,
                    "corrected" => FieldStatus::Corrected,
                    "rejected" => FieldStatus::Rejected,
                    _ => FieldStatus::Unconfirmed,
                },
                affects: r.get(9)?,
                field,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Op `pdf_fields`. Extracted fields with their regions and confirmation state.
pub fn fields(ctx: &Ctx, req: PdfFieldsReq) -> ApiResult<Vec<PdfField>> {
    pdf_file(ctx, req.business_id, req.file_id)?;
    ctx.db.read(|c| field_rows(c, req.business_id, req.file_id, None))
}

/// Read an owner's typed correction as the kind of value the field holds.
fn corrected(field: &str, old: &FieldData, text: &str, currency: &str) -> ApiResult<FieldData> {
    let mut data = old.clone();
    let text = redact_text(text.trim());
    if text.is_empty() {
        return Err(ApiError::invalid("enter a value, or mark the reading as wrong"));
    }
    match field {
        "issued" | "due" | "period_end" | "effective_date" => {
            data.date = Some(
                parse_date(&text, None, false, &jiff::tz::TimeZone::UTC)
                    .map_err(|_| ApiError::invalid("enter the date as YYYY-MM-DD"))?
                    .0,
            );
        }
        "total" | "tax" | "gross_volume" | "total_fees" | "fee_line" | "fixed_fee"
        | "monthly_fee" | "dispute_fee" | "line_item" => {
            let money = Money::parse(&text, currency, NumberStyle::Auto)?;
            let rate_or_fee =
                matches!(field, "total_fees" | "fixed_fee" | "monthly_fee" | "dispute_fee");
            if rate_or_fee && money.minor < 0 {
                return Err(ApiError::invalid("a fee cannot be below zero"));
            }
            if let Some(line) = &mut data.line {
                line.total_minor = money.minor;
            }
            data.money = Some(money);
        }
        "rate_percent" => {
            let ppm = parse_micro(text.trim_end_matches('%'), NumberStyle::Auto)? / 100;
            if !(0..=1_000_000).contains(&ppm) {
                return Err(ApiError::invalid("a rate is between 0% and 100%"));
            }
            data.ppm = Some(ppm);
        }
        _ => data.text = Some(text),
    }
    Ok(data)
}

/// Push a corrected or withdrawn value into the record already made from this document.
fn update_record(
    conn: &Connection,
    business: i64,
    f: &Stored,
    data: &FieldData,
    rejected: bool,
) -> ApiResult<()> {
    let Some((kind, id)) = &f.target else { return Ok(()) };
    let id = *id;
    let required = || {
        ApiError::Conflict("This value is needed by the record made from this document. Correct it instead, or undo the import.".into())
    };
    let date = data.date.as_deref().filter(|_| !rejected);
    let amount = data.money.as_ref().filter(|_| !rejected).map(|m| m.minor);
    let text = data.text.as_deref().filter(|_| !rejected);
    let table = match kind.as_str() {
        "vendor_bill" => "vendor_bills",
        "invoice" => "customer_invoices",
        "processor_fee" => {
            match amount {
                Some(a) => conn.execute("UPDATE processor_fees SET amount_minor = ?3 WHERE business_id = ?1 AND id = ?2", params![business, id, a])?,
                None => conn.execute("DELETE FROM processor_fees WHERE business_id = ?1 AND id = ?2", params![business, id])?,
            };
            return Ok(());
        }
        _ => return Ok(()),
    };
    // `table` is one of the two literals above.
    let set = |column: &str, value: &dyn rusqlite::ToSql| -> ApiResult<()> {
        conn.execute(
            &format!("UPDATE {table} SET {column} = ?3 WHERE business_id = ?1 AND id = ?2"),
            params![business, id, value],
        )?;
        Ok(())
    };
    match f.field.as_str() {
        "issued" => set("issued_on", &date.ok_or_else(required)?),
        "due" => set("due_on", &date),
        "total" => set("amount_minor", &amount.ok_or_else(required)?),
        "tax" => set("tax_minor", &amount.unwrap_or(0)),
        "number" if table == "vendor_bills" => {
            set("number", &text)?;
            set("number_norm", &text.map(write::norm_number))
        }
        "number" => set("number", &text.ok_or_else(required)?),
        "vendor" if table == "vendor_bills" => {
            set("vendor_id", &write::vendor_id(conn, business, text.ok_or_else(required)?)?)
        }
        "customer" if table == "customer_invoices" => {
            set("customer_id", &write::customer_id(conn, business, text.ok_or_else(required)?)?)
        }
        "line_item" => {
            match amount {
                Some(a) => conn.execute(
                    "UPDATE vendor_bill_lines SET total_minor = ?2 WHERE source_row_id = ?1",
                    params![f.source_row, a],
                )?,
                None => conn.execute(
                    "DELETE FROM vendor_bill_lines WHERE source_row_id = ?1",
                    [f.source_row],
                )?,
            };
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Op `pdf_confirm_field`. Confirm, correct or reject a field; updates what depends on it.
pub fn confirm_field(ctx: &Ctx, req: PdfConfirmReq) -> ApiResult<PdfField> {
    let business = req.business_id;
    let field = confirm_field_deferred(ctx, req)?;
    crate::pipeline::after_import(ctx, business)?;
    Ok(field)
}

/// `confirm_field` without the pipeline that follows it.
pub(crate) fn confirm_field_deferred(ctx: &Ctx, req: PdfConfirmReq) -> ApiResult<PdfField> {
    let field = ctx.db.write(|tx| {
        let (file, name): (i64, String) = tx
            .query_row("SELECT source_file_id, field FROM pdf_fields WHERE business_id = ?1 AND id = ?2", params![req.business_id, req.field_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| ApiError::not_found("that value"))?;
        let currency = crate::business::get(tx, req.business_id)?.currency;
        let stored = load_fields(tx, file)?;
        let current = stored.iter().find(|f| f.id == req.field_id).ok_or_else(|| ApiError::not_found("that value"))?;
        let rejected = req.reject.unwrap_or(false);
        let (status, data) = match (&req.value, rejected) {
            (_, true) => ("rejected", current.data.clone()),
            (Some(v), false) => ("corrected", corrected(&name, &current.data, v, &currency)?),
            (None, false) => ("confirmed", current.data.clone()),
        };
        tx.execute(
            "UPDATE pdf_fields SET status = ?2, value_json = ?3, confirmed_at = ?4 WHERE id = ?1",
            params![req.field_id, status, serde_json::to_string(&data)?, crate::dates::now_utc()],
        )?;
        update_record(tx, req.business_id, current, &data, rejected)?;
        if rejected {
            set_row(tx, current.source_row, RowOutcome::Skipped, None, None)?;
        }
        let (batch, kind, options): (i64, String, String) = tx.query_row(
            "SELECT b.id, b.source_kind, coalesce(b.options_json, '{}') FROM import_batches b JOIN source_rows s ON s.import_batch_id = b.id WHERE s.id = ?1",
            [current.source_row],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let kind = crate::ingest::profiles::kind_from_name(&kind);
        apply(tx, req.business_id, file, kind, &serde_json::from_str(&options).unwrap_or_default())?;
        let c = counts(tx, batch)?;
        tx.execute(
            "UPDATE import_batches SET accepted = ?2, rejected = ?3, needs_review = ?4, duplicate = ?5 WHERE id = ?1",
            params![batch, c.accepted, c.rejected, c.needs_review, c.duplicate],
        )?;
        audit::append(
            tx,
            NewAudit {
                business_id: Some(req.business_id),
                actor: "owner",
                action: "pdf.confirm_field",
                entity: Some(("pdf_field", req.field_id)),
                detail: json!({ "field": name, "status": status }),
            },
        )?;
        field_rows(tx, req.business_id, file, Some(req.field_id))?
            .into_iter()
            .next()
            .ok_or_else(|| ApiError::not_found("that value"))
    })?;
    Ok(field)
}
