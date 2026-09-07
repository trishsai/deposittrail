//! PDF documents: text positions, fields, confirmation, page images and on-device OCR.

use std::fmt::Write as _;

use dt_core::api::dispatch;
use dt_core::api::types::{ImportSummary, ParseOptions};
use dt_core::{Ctx, ingest};
use serde_json::{Value, json};

/// One page of US Letter. `lines` are (x, y from the bottom, size, text).
fn pdf(objects: Vec<Vec<u8>>) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        writeln!(tail, "{o:010} 00000 n ").unwrap();
    }
    write!(
        tail,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    )
    .unwrap();
    out.extend(tail.bytes());
    out
}

fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut body = format!("<< {dictionary} /Length {} >>\nstream\n", data.len()).into_bytes();
    body.extend(data);
    body.extend(b"\nendstream");
    body
}

fn page_objects(resources: &str, content: Vec<u8>) -> Vec<Vec<u8>> {
    vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << {resources} >> /Contents 4 0 R >>").into_bytes(),
        content,
    ]
}

fn text_pdf(lines: &[(u32, u32, u32, &str)]) -> Vec<u8> {
    let mut content = String::new();
    for (x, y, size, text) in lines {
        let text = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
        writeln!(content, "BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET").unwrap();
    }
    let mut objects = page_objects("/Font << /F1 5 0 R >>", stream("", content.as_bytes()));
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    pdf(objects)
}

fn bill() -> Vec<u8> {
    text_pdf(&[
        (40, 740, 20, "Cascade Flour Mills"),
        (400, 740, 16, "INVOICE"),
        (40, 700, 11, "Invoice Number: CF-20931"),
        (40, 682, 11, "Invoice Date: 2026-12-01"),
        (40, 664, 11, "Due Date: 2026-12-15"),
        (40, 646, 11, "Bill To: Test Shop"),
        (40, 600, 11, "Description"),
        (300, 600, 11, "Qty"),
        (380, 600, 11, "Unit Price"),
        (500, 600, 11, "Amount"),
        (40, 580, 11, "Bread flour"),
        (300, 580, 11, "40"),
        (380, 580, 11, "21.00"),
        (500, 580, 11, "840.00"),
        (40, 562, 11, "Rye flour"),
        (300, 562, 11, "10"),
        (380, 562, 11, "18.50"),
        (500, 562, 11, "185.00"),
        (380, 520, 11, "Total Due"),
        (500, 520, 11, "$1,025.00"),
    ])
}

struct Shop {
    dir: tempfile::TempDir,
    ctx: Ctx,
    id: i64,
}

fn shop() -> Shop {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path().join("data").as_path()).unwrap();
    let req = json!({ "name": "Test Shop", "currency": "USD",
        "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17" });
    let id = dispatch(&ctx, "business_create", req).unwrap()["id"].as_i64().unwrap();
    Shop { dir, ctx, id }
}

impl Shop {
    fn import(&self, name: &str, content: &[u8]) -> ImportSummary {
        let path = self.dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        ingest::import_file(&self.ctx, self.id, &path, None, ParseOptions::default()).unwrap()
    }

    fn int(&self, sql: &str) -> i64 {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    fn op(&self, name: &str, mut args: Value) -> Result<Value, dt_core::ApiError> {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, name, args)
    }

    fn fields(&self, file: i64) -> Vec<Value> {
        self.op("pdf_fields", json!({ "file_id": file })).unwrap().as_array().unwrap().clone()
    }
}

fn field<'a>(fields: &'a [Value], name: &str) -> &'a Value {
    fields.iter().find(|f| f["field"] == name).unwrap_or_else(|| panic!("no {name} in {fields:#?}"))
}

#[test]
fn a_clear_bill_becomes_a_record_with_lines_and_regions() {
    let s = shop();
    s.ctx.db.write(|tx| Ok(tx.execute("INSERT INTO vendors (business_id, name, normalized_name) VALUES (?1, 'Cascade Flour Mills', 'cascade flour mills')", [s.id])?)).unwrap();
    let done = s.import("cascade.pdf", &bill());
    let fields = s.fields(done.file_id);
    assert_eq!(field(&fields, "total")["money"]["minor"], 102500);
    assert_eq!(field(&fields, "due")["date"], "2026-12-15");
    assert_eq!(field(&fields, "number")["value"], "CF-20931");
    // The total is printed at x = 500, on a baseline 520 points up a 792 point page.
    let region = &field(&fields, "total")["region"];
    assert!((region["x"].as_f64().unwrap() - 500.0).abs() < 2.0, "{region}");
    assert!((region["y"].as_f64().unwrap() - (792.0 - 520.0 - 8.8)).abs() < 3.0, "{region}");

    assert_eq!(s.int("SELECT amount_minor FROM vendor_bills"), 102500);
    assert_eq!(s.int("SELECT count(*) FROM vendor_bill_lines"), 2);
    assert_eq!(s.int("SELECT sum(total_minor) FROM vendor_bill_lines"), 102500);
    assert_eq!(
        s.int("SELECT count(*) FROM source_rows WHERE page = 1 AND region_json IS NOT NULL"),
        fields.len() as i64
    );

    // Correcting a value changes the record made from it.
    let total = field(&fields, "total")["id"].as_i64().unwrap();
    let changed =
        s.op("pdf_confirm_field", json!({ "field_id": total, "value": "1,000.00" })).unwrap();
    assert_eq!(changed["status"], "corrected");
    assert_eq!(s.int("SELECT amount_minor FROM vendor_bills"), 100000);

    s.op("import_undo", json!({ "batch_id": done.batch_id })).unwrap();
    assert_eq!(s.int("SELECT (SELECT count(*) FROM vendor_bills) + (SELECT count(*) FROM vendor_bill_lines) + (SELECT count(*) FROM pdf_fields)"), 0);
}

#[test]
fn an_unsure_value_creates_nothing_until_it_is_confirmed() {
    let s = shop();
    // The vendor is not on file, so the name at the top is only a reading.
    let done = s.import("cascade.pdf", &bill());
    assert_eq!(s.int("SELECT count(*) FROM vendor_bills"), 0);
    assert!(done.counts.needs_review > 0);
    let fields = s.fields(done.file_id);
    let vendor = field(&fields, "vendor");
    assert!(vendor["confidence_ppm"].as_i64().unwrap() < 900_000, "{vendor}");
    s.op("pdf_confirm_field", json!({ "field_id": vendor["id"] })).unwrap();
    assert_eq!(s.int("SELECT amount_minor FROM vendor_bills"), 102500);
    assert_eq!(s.int("SELECT count(*) FROM vendor_bill_lines"), 2);
    assert_eq!(s.int("SELECT needs_review FROM import_batches"), 0);
}

#[test]
fn statement_fee_lines_become_fees() {
    let s = shop();
    let statement = text_pdf(&[
        (40, 740, 20, "Harborline Merchant Services"),
        (40, 710, 12, "Merchant Statement"),
        (40, 690, 11, "Statement Period: 2026-11-01 to 2026-11-30"),
        (40, 650, 11, "Gross Sales"),
        (500, 650, 11, "$4,000.00"),
        (40, 600, 11, "Monthly service fee"),
        (500, 600, 11, "$10.00"),
        (40, 582, 11, "Network access fee"),
        (500, 582, 11, "$24.95"),
        (40, 540, 11, "Total Fees"),
        (500, 540, 11, "$34.95"),
    ]);
    let done = s.import("statement.pdf", &statement);
    for f in s.fields(done.file_id) {
        if f["field"] == "processor" {
            s.op("pdf_confirm_field", json!({ "field_id": f["id"] })).unwrap();
        }
    }
    // 1000 + 2495
    assert_eq!(s.int("SELECT sum(amount_minor) FROM processor_fees"), 3495);
    assert_eq!(s.int("SELECT count(*) FROM processor_fees WHERE charged_on = '2026-11-30' AND fee_kind = 'monthly'"), 2);
    s.op("import_undo", json!({ "batch_id": done.batch_id })).unwrap();
    assert_eq!(s.int("SELECT count(*) FROM processor_fees"), 0);
}

#[test]
fn contract_terms_are_fields_only() {
    let s = shop();
    let contract = text_pdf(&[
        (40, 740, 20, "Harborline Merchant Services"),
        (40, 710, 12, "Processing Agreement and Pricing Schedule"),
        (40, 690, 11, "Effective Date: 2026-01-01"),
        (40, 660, 11, "Each card transaction costs 2.75% plus $0.10 per transaction."),
        (40, 640, 11, "A monthly account fee of $10.00 applies."),
        (40, 620, 11, "The term of this contract is one year."),
    ]);
    let done = s.import("agreement.pdf", &contract);
    let fields = s.fields(done.file_id);
    assert_eq!(field(&fields, "rate_percent")["value"], "2.75%", "{fields:#?}");
    assert_eq!(field(&fields, "fixed_fee")["money"]["minor"], 10);
    assert_eq!(field(&fields, "monthly_fee")["money"]["minor"], 1000);
    assert_eq!(field(&fields, "effective_date")["date"], "2026-01-01");
    for (name, value) in [
        ("rate_percent", "101"),
        ("rate_percent", "-1"),
        ("fixed_fee", "-0.10"),
        ("monthly_fee", "-10"),
    ] {
        let id = field(&fields, name)["id"].clone();
        let said = s.op("pdf_confirm_field", json!({ "field_id": id, "value": value }));
        assert!(said.is_err(), "{name} {value}");
    }
    let id = field(&fields, "rate_percent")["id"].clone();
    s.op("pdf_confirm_field", json!({ "field_id": id, "value": "100" })).unwrap();
    assert_eq!(
        s.int("SELECT (SELECT count(*) FROM processor_fees) + (SELECT count(*) FROM vendor_bills)"),
        0
    );
}

#[test]
fn our_own_invoice_attaches_to_the_one_already_on_file() {
    let s = shop();
    s.import("invoices.csv", b"Invoice Number,Customer,Invoice Date,Due Date,Amount\nINV-77,Harbor Cafe,2026-12-01,2026-12-31,450.00\n");
    let invoice = text_pdf(&[
        (40, 740, 20, "Test Shop"),
        (400, 740, 16, "INVOICE"),
        (40, 700, 11, "Invoice Number: INV-77"),
        (40, 682, 11, "Invoice Date: 2026-12-01"),
        (40, 664, 11, "Due Date: 2026-12-31"),
        (40, 646, 11, "Bill To: Harbor Cafe"),
        (40, 600, 11, "Total Due: $450.00"),
    ]);
    let done = s.import("inv-77.pdf", &invoice);
    assert_eq!(s.int("SELECT count(*) FROM customer_invoices"), 1);
    assert_eq!(s.int("SELECT count(*) FROM vendor_bills"), 0);
    let fields = s.fields(done.file_id);
    assert_eq!(field(&fields, "total")["affects"], "invoice amount");
    s.op("import_undo", json!({ "batch_id": done.batch_id })).unwrap();
    // The invoice came from the spreadsheet, so it stays.
    assert_eq!(s.int("SELECT count(*) FROM customer_invoices"), 1);
}

#[test]
fn page_images_match_the_page_size() {
    let s = shop();
    let done = s.import("cascade.pdf", &bill());
    let page = s.op("pdf_page", json!({ "file_id": done.file_id, "page": 1 })).unwrap();
    assert_eq!((page["width"].as_f64(), page["height"].as_f64()), (Some(612.0), Some(792.0)));
    let png = std::fs::read(s.dir.path().join("data").join(page["image_path"].as_str().unwrap()))
        .unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert!(s.op("pdf_page", json!({ "file_id": done.file_id, "page": 2 })).is_err());
}

#[test]
fn a_full_card_number_keeps_the_pdf_off_disk() {
    let s = shop();
    let path = s.dir.path().join("card.pdf");
    std::fs::write(&path, text_pdf(&[(40, 700, 11, "Paid with card 4111 1111 1111 1111")]))
        .unwrap();
    let refused = ingest::import_file(&s.ctx, s.id, &path, None, ParseOptions::default())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("card number"), "{refused}");
    assert_eq!(s.int("SELECT count(*) FROM source_files"), 0);
}

/// An image-only PDF made from a rendering of the text one, read back with the system OCR.
#[cfg(target_os = "macos")]
#[test]
fn a_scanned_bill_is_read_and_waits_for_confirmation() {
    let s = shop();
    let source = s.dir.path().join("source.pdf");
    std::fs::write(&source, bill()).unwrap();
    let image = ingest::raster::render(&source, 1).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(&image.png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    let gray: Vec<u8> = pixels.chunks(4).map(|p| p[0]).collect();
    let mut objects =
        page_objects("/XObject << /Im 5 0 R >>", stream("", b"q 612 0 0 792 0 0 cm /Im Do Q"));
    objects.push(stream(
        &format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8", image.width_px, image.height_px),
        &gray,
    ));

    let done = s.import("scan_0047.pdf", &pdf(objects));
    let fields = s.fields(done.file_id);
    assert!(fields.iter().all(|f| f["method"] == "ocr"), "{fields:#?}");
    assert_eq!(field(&fields, "total")["money"]["minor"], 102500);
    assert_eq!(field(&fields, "due")["date"], "2026-12-15");
    assert_eq!(s.int("SELECT count(*) FROM vendor_bills"), 0);
    for name in ["vendor", "number", "issued", "due", "total"] {
        s.op("pdf_confirm_field", json!({ "field_id": field(&fields, name)["id"] })).unwrap();
    }
    assert_eq!(s.int("SELECT amount_minor FROM vendor_bills"), 102500);
}
