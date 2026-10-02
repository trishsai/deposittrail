//! CSV import. Every expected number is worked out by hand from the input shown beside it.

use std::path::PathBuf;

use dt_core::api::dispatch;
use dt_core::api::types::{ImportSummary, ParseOptions, SourceKind};
use dt_core::{Ctx, ingest};
use serde_json::{Value, json};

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
    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn try_import(
        &self,
        name: &str,
        content: &[u8],
        kind: Option<SourceKind>,
        options: ParseOptions,
    ) -> Result<ImportSummary, dt_core::ApiError> {
        ingest::import_file(&self.ctx, self.id, &self.file(name, content), kind, options)
    }

    fn import(&self, name: &str, content: &str) -> ImportSummary {
        self.try_import(name, content.as_bytes(), None, ParseOptions::default()).unwrap()
    }

    fn int(&self, sql: &str) -> i64 {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    fn text(&self, sql: &str) -> String {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    fn op(&self, name: &str, mut args: Value) -> Result<Value, dt_core::ApiError> {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, name, args)
    }

    fn detected(&self, name: &str, content: &str) -> Value {
        let path = self.file(name, content.as_bytes());
        self.op("import_inspect", json!({ "source": { "kind": "path", "path": path } })).unwrap()
    }
}

/// (accepted, needs review, rejected, duplicate)
fn counts(s: &ImportSummary) -> (i64, i64, i64, i64) {
    (s.counts.accepted, s.counts.needs_review, s.counts.rejected, s.counts.duplicate)
}

const BANK: &str = "Date,Description,Amount,Balance\n\
12/14/2026,SQUARE INC TRANSFER,482.10,10482.10\n\
12/15/2026,COFFEE SUPPLY CO,(120.00),10362.10\n\
12/15/2026,BANK FEE,5.00-,10357.10\n";

const SQUARE_TXNS: &str = "Date,Time,Time Zone,Gross Sales,Discounts,Net Sales,Tax,Tip,Total Collected,Card,Cash,Fees,Net Total,Transaction ID,Payment ID,Card Brand,Deposit ID,Deposit Date,Transaction Status,Event Type\n\
2026-12-01,09:15:00,Pacific Time (US & Canada),$20.00,$0.00,$20.00,$1.80,$3.00,$24.80,$24.80,$0.00,-$0.79,$24.01,TXN1,PAY1,Visa,DEP1,2026-12-02,Complete,Payment\n\
2026-12-01,10:00:00,Pacific Time (US & Canada),$10.00,$0.00,$10.00,$0.90,$0.00,$10.90,$0.00,$10.90,$0.00,$10.90,TXN2,PAY2,,,,Complete,Payment\n";

const SQUARE_TRANSFERS: &str = "Deposit Date,Payment Date,Type,Transaction ID,Collected,Fees,Deposited,Deposit ID\n\
2026-12-02,2026-12-01,Sale,TXN1,$24.80,-$0.79,$24.01,DEP1\n";

const SQUARE_ITEMS: &str = "Date,Time,Category,Item,Qty,SKU,Gross Sales,Discounts,Net Sales,Tax,Transaction ID,Payment ID\n\
2026-12-01,09:15:00,Bread,Country loaf,2,BRD-1,$20.00,$0.00,$20.00,$1.80,TXN1,PAY1\n";

const STRIPE_BALANCE: &str = "id,Type,Source,Amount,Fee,Net,Currency,Created (UTC),Available On (UTC),Transfer,Transfer Date (UTC),Description\n\
txn_1,charge,ch_1,100.00,3.20,96.80,usd,2026-12-03 20:00:00,2026-12-05 00:00:00,po_1,2026-12-07 00:00:00,Order 1001\n\
txn_2,adjustment,dp_1,-386.00,15.00,-401.00,usd,2026-12-04 18:00:00,2026-12-04 00:00:00,po_1,2026-12-07 00:00:00,Chargeback withdrawal for ch_0\n\
txn_3,payout,po_1,304.20,0.00,304.20,usd,2026-12-05 12:00:00,2026-12-07 00:00:00,po_1,2026-12-07 00:00:00,STRIPE PAYOUT\n";

const INVOICES: &str = "Invoice Number,Customer,Invoice Date,Due Date,Amount,Status,Amount Paid\n\
INV-1,Harbor Cafe,2026-12-01,2026-12-31,450.00,open,0.00\n";

const BILLS: &str = "Vendor,Invoice Number,Invoice Date,Due Date,Amount,Tax\n\
Cascade Flour Mills,CF 20931,2026-12-01,2026-12-15,\"1,234.50\",0.00\n";

const PURCHASE_ORDER: &str = "PO Number,Vendor,Order Date,SKU,Description,Quantity,Unit,Unit Price,Line Total\n\
PO-3312,Cascade Flour Mills,2026-11-28,FL-50,Bread flour,40,bag,21.00,840.00\n";

const RECEIVING: &str = "Receiving Number,Vendor,PO Number,Received Date,SKU,Description,Quantity Received,Unit\n\
RC-9,Cascade Flour Mills,PO-3312,2026-12-03,FL-50,Bread flour,38,bag\n";

const PRODUCTS: &str = "SKU,Product Name,Base Unit\nFL-50,Bread flour,lb\n";
const INVENTORY: &str =
    "Count Date,SKU,Item Name,Quantity On Hand,Unit\n2026-12-15,FL-50,Bread flour,12,bag\n";

#[test]
fn bank_amounts_signs_and_provenance() {
    let s = shop();
    let done = s.import("checking.csv", BANK);
    assert_eq!(counts(&done), (3, 0, 0, 0));
    // 48210 - 12000 - 500
    assert_eq!(s.int("SELECT sum(amount_minor) FROM bank_transactions"), 35710);
    assert_eq!(
        s.int(
            "SELECT count(*) FROM bank_transactions t JOIN source_rows r ON r.id = t.source_row_id"
        ),
        3
    );
    assert!(
        s.text("SELECT r.raw_json FROM bank_transactions t JOIN source_rows r ON r.id = t.source_row_id WHERE t.amount_minor = -12000").contains("(120.00)")
    );
    assert_eq!(s.int("SELECT row_number FROM source_rows r JOIN bank_transactions t ON t.source_row_id = r.id WHERE t.amount_minor = -500"), 4);
}

#[test]
fn square_sales_create_charges_and_fees_and_link_to_the_transfer() {
    let s = shop();
    s.import("transactions.csv", SQUARE_TXNS);
    // The card sale only: the fee rate divides by card charges, cash is not one.
    assert_eq!(
        s.int("SELECT count(*) FROM processor_balance_entries WHERE entry_type = 'charge'"),
        1
    );
    assert_eq!(
        s.int("SELECT gross_minor FROM processor_balance_entries WHERE entry_type = 'charge'"),
        2480
    );
    assert_eq!(s.int("SELECT sum(amount_minor) FROM processor_fees"), 79);
    assert_eq!(s.int("SELECT count(*) FROM sales"), 2);
    assert_eq!(s.int("SELECT count(*) FROM payouts"), 0);

    s.import("transfers.csv", SQUARE_TRANSFERS);
    assert_eq!(s.int("SELECT amount_minor FROM payouts"), 2401);
    assert_eq!(s.int("SELECT count(*) FROM processor_balance_entries WHERE entry_type = 'charge' AND payout_id IS NOT NULL"), 1);
}

#[test]
fn stripe_balance_charge_fee_dispute_and_payout() {
    let s = shop();
    let done = s.import("balance.csv", STRIPE_BALANCE);
    assert_eq!(done.counts.rejected, 0);
    assert_eq!(
        s.int("SELECT sum(gross_minor) FROM processor_balance_entries WHERE entry_type = 'charge'"),
        10000
    );
    // $3.20 processing and the $15 dispute fee.
    assert_eq!(s.int("SELECT sum(amount_minor) FROM processor_fees"), 1820);
    assert_eq!(s.int("SELECT count(*) FROM payouts"), 1);
    // 20:00 UTC is noon in Los Angeles, the same day.
    assert_eq!(
        s.text("SELECT occurred_date FROM processor_balance_entries WHERE entry_type = 'charge'"),
        "2026-12-03"
    );
}

#[test]
fn every_export_layout_is_recognised() {
    let s = shop();
    for (name, content, kind) in [
        ("checking.csv", BANK, "bank_csv"),
        ("transactions.csv", SQUARE_TXNS, "square_transactions"),
        ("transfers.csv", SQUARE_TRANSFERS, "square_transfers"),
        ("items.csv", SQUARE_ITEMS, "square_items"),
        ("balance.csv", STRIPE_BALANCE, "stripe_balance"),
        (
            "payouts.csv",
            "id,Amount,Currency,Arrival Date (UTC),Created (UTC),Status\npo_1,10.00,usd,2026-12-07,2026-12-05,paid\n",
            "stripe_payouts",
        ),
        (
            "payments.csv",
            "id,Created date (UTC),Amount,Amount Refunded,Currency,Captured,Fee,Status,Seller Message,Transfer\nch_1,2026-12-03,100.00,0.00,usd,true,3.20,Paid,ok,po_1\n",
            "stripe_payments",
        ),
        (
            "refunds.csv",
            "id,Charge,Amount,Currency,Created (UTC),Reason,Status\nre_1,ch_1,5.00,usd,2026-12-04,requested_by_customer,succeeded\n",
            "stripe_refunds",
        ),
        (
            "disputes.csv",
            "id,Charge ID,Amount,Fee,Currency,Reason,Status,Created (UTC),Due By (UTC)\ndp_1,ch_1,386.00,15.00,usd,fraudulent,needs_response,2026-12-04,2026-12-20\n",
            "stripe_disputes",
        ),
        ("invoices.csv", INVOICES, "invoices"),
        ("vendor-bills.csv", BILLS, "vendor_bills"),
        ("purchase-orders.csv", PURCHASE_ORDER, "purchase_orders"),
        ("receiving.csv", RECEIVING, "receiving"),
        ("products.csv", PRODUCTS, "products"),
        ("inventory.csv", INVENTORY, "inventory"),
    ] {
        assert_eq!(s.detected(name, content)["detected"], kind, "{name}");
    }
}

#[test]
fn payables_stock_and_receivables_import() {
    let s = shop();
    s.import("transactions.csv", SQUARE_TXNS);
    for (name, content) in [
        ("products.csv", PRODUCTS),
        ("purchase-orders.csv", PURCHASE_ORDER),
        ("receiving.csv", RECEIVING),
        ("vendor-bills.csv", BILLS),
        ("inventory.csv", INVENTORY),
        ("invoices.csv", INVOICES),
        ("items.csv", SQUARE_ITEMS),
    ] {
        let done = s.import(name, content);
        let why = s.text("SELECT coalesce(group_concat(reason, '; '), '') FROM source_rows WHERE outcome IN ('rejected','needs_review')");
        assert_eq!((done.counts.rejected, done.counts.needs_review), (0, 0), "{name}: {why}");
    }
    assert_eq!(s.int("SELECT amount_minor FROM vendor_bills"), 123450);
    assert_eq!(s.int("SELECT quantity_micro FROM purchase_order_lines"), 40_000_000);
    assert_eq!(s.int("SELECT quantity_micro FROM receiving_lines"), 38_000_000);
    assert_eq!(s.int("SELECT amount_minor FROM customer_invoices"), 45000);
}

#[test]
fn savings_export_semicolons_windows_1252_day_first() {
    let s = shop();
    // "Überweisung" and "Café" in Windows-1252; dates DD/MM/YYYY; 1.234,56 = 123456.
    let content = b"Datum;Beschreibung;Betrag;Saldo\n\
13/11/2026;\xdcberweisung;1.234,56;5.234,56\n\
02/12/2026;Caf\xe9;-34,56;5.200,00\n";
    let done = s
        .try_import("savings.csv", content, Some(SourceKind::BankCsv), ParseOptions::default())
        .unwrap();
    assert_eq!(counts(&done), (2, 0, 0, 0));
    assert_eq!(s.int("SELECT sum(amount_minor) FROM bank_transactions"), 120000);
    assert_eq!(
        s.text("SELECT posted_on FROM bank_transactions WHERE amount_minor = -3456"),
        "2026-12-02"
    );
    assert_eq!(
        s.text("SELECT description_raw FROM bank_transactions WHERE amount_minor = 123456"),
        "Überweisung"
    );
}

#[test]
fn ambiguous_dates_go_to_review_until_an_order_is_chosen() {
    let s = shop();
    let content = "Date,Description,Amount\n01/02/2026,A,10.00\n03/04/2026,B,20.00\n";
    let inspection = s.detected("a.csv", content);
    assert!(
        inspection["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "ambiguous_dates")
    );
    let done = s.import("a.csv", content);
    assert_eq!(counts(&done), (0, 2, 0, 0));
    assert_eq!(s.int("SELECT count(*) FROM bank_transactions"), 0);

    let other = shop();
    let options = ParseOptions {
        date_order: Some(dt_core::api::types::DateOrder::Dmy),
        ..Default::default()
    };
    let done = other.try_import("a.csv", content.as_bytes(), None, options).unwrap();
    assert_eq!(counts(&done), (2, 0, 0, 0));
    assert_eq!(
        other.text("SELECT posted_on FROM bank_transactions WHERE amount_minor = 1000"),
        "2026-02-01"
    );
}

#[test]
fn malformed_rows_are_rejected_with_a_reason_and_repeats_survive() {
    let s = shop();
    let content = "Date,Description,Amount\n\
12/15/2026,Coffee,-4.50\n\
12/15/2026,Coffee,-4.50\n\
not a date,Broken,xx\n\
12/16/2026,\"Quoted, with\nnewline\",7.00\n";
    let done = s.import("c.csv", content);
    assert_eq!(counts(&done), (3, 0, 1, 0));
    assert_eq!(s.int("SELECT count(*) FROM bank_transactions WHERE amount_minor = -450"), 2);
    assert!(s.text("SELECT reason FROM source_rows WHERE outcome = 'rejected'").len() > 10);
}

#[test]
fn same_file_is_refused_and_overlapping_exports_do_not_double_count() {
    let s = shop();
    s.import(
        "nov.csv",
        "Date,Description,Amount\n11/30/2026,A,1.00\n12/15/2026,B,2.00\n12/15/2026,B,2.00\n",
    );
    let again = s.try_import(
        "copy.csv",
        b"Date,Description,Amount\n11/30/2026,A,1.00\n12/15/2026,B,2.00\n12/15/2026,B,2.00\n",
        None,
        ParseOptions::default(),
    );
    assert!(matches!(again, Err(dt_core::ApiError::Conflict(_))), "{again:?}");

    // Overlaps with both rows of the pair, and has a third identical one that is new.
    let done = s.import("dec.csv", "Date,Description,Amount\n12/15/2026,B,2.00\n12/15/2026,B,2.00\n12/15/2026,B,2.00\n12/16/2026,C,3.00\n");
    assert_eq!(counts(&done), (2, 0, 0, 2));
    // 100 + 200 * 3 + 300
    assert_eq!(s.int("SELECT sum(amount_minor) FROM bank_transactions"), 1000);
}

#[test]
fn utf16_and_bom_files_read_the_same() {
    let s = shop();
    let mut utf16 = vec![0xff, 0xfe];
    for unit in "Date\tDescription\tAmount\n12/15/2026\tCrème\t-4.50\n".encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    s.try_import("u.csv", &utf16, Some(SourceKind::BankCsv), ParseOptions::default()).unwrap();
    assert_eq!(s.text("SELECT description_raw FROM bank_transactions"), "Crème");
    s.import("bom.csv", "\u{feff}Date,Description,Amount\n12/17/2026,D,1.00\n");
    assert_eq!(s.int("SELECT count(*) FROM bank_transactions"), 2);
}

#[test]
fn preamble_rows_and_debit_credit_columns() {
    let s = shop();
    let done = s.import(
        "p.csv",
        "Account activity\nDownloaded 2026-12-17\n\nPosting Date,Payee,Debit,Credit\n12/14/2026,Rent,1500.00,\n12/15/2026,Deposit,,200.00\n",
    );
    assert_eq!(counts(&done), (2, 0, 0, 0));
    assert_eq!(s.int("SELECT sum(amount_minor) FROM bank_transactions"), -130000);
}

fn walk(dir: &std::path::Path, out: &mut Vec<u8>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.extend(std::fs::read(path).unwrap());
        }
    }
}

#[test]
fn card_and_account_numbers_never_reach_disk() {
    let s = shop();
    // 4111 1111 1111 1111 is the standard test card number.
    let content = "Date,Account Number,Description,Amount\n12/15/2026,000123456789,Card 4111 1111 1111 1111 purchase,-4.50\n";
    s.try_import("x.csv", content.as_bytes(), Some(SourceKind::BankCsv), ParseOptions::default())
        .unwrap();
    let mut all = Vec::new();
    walk(&s.dir.path().join("data"), &mut all);
    let found = |needle: &str| all.windows(needle.len()).any(|w| w == needle.as_bytes());
    assert!(!found("4111 1111 1111 1111") && !found("4111111111111111"));
    assert!(!found("000123456789"));
}

#[test]
fn an_unfamiliar_layout_imports_through_a_saved_template() {
    let s = shop();
    let day = |n: u32, id: &str, gross: &str, fee: &str, net: &str| {
        format!("2026-12-{n:02};{id};B-{n};{gross};{fee};{net}\n")
    };
    let head = "Txn Day;Ref No;Batch Ref;Sale Amt;Proc Chg;Settle Amt\n";
    let first = format!("{head}{}", day(1, "H1", "100.00", "2.50", "97.50"));
    let inspection = s.detected("harbor-1.csv", &first);
    let mapping = json!([
        { "field": "date", "column": "Txn Day" }, { "field": "transaction_id", "column": "Ref No" },
        { "field": "batch_id", "column": "Batch Ref" }, { "field": "gross", "column": "Sale Amt" },
        { "field": "fee", "column": "Proc Chg" }, { "field": "net", "column": "Settle Amt" },
    ]);
    let job = s
        .op("import_commit", json!({ "inspection_id": inspection["inspection_id"], "source_kind": "generic", "mapping": mapping,
            "options": { "account_name": "Harborline Merchant Services" }, "save_template_name": "Harborline daily batch" }))
        .unwrap();
    s.ctx.jobs.wait(job["job_id"].as_i64().unwrap());
    assert_eq!(
        s.int("SELECT gross_minor FROM processor_balance_entries WHERE entry_type = 'charge'"),
        10000
    );
    assert_eq!(s.int("SELECT amount_minor FROM processor_fees"), 250);
    assert_eq!(s.text("SELECT name FROM processors"), "Harborline Merchant Services");

    // Next day's file has an extra column; the template still applies.
    let second = "Txn Day;Ref No;Batch Ref;Sale Amt;Proc Chg;Settle Amt;Terminal\n2026-12-02;H2;B-2;50.00;1.30;48.70;T1\n";
    let inspection = s.detected("harbor-2.csv", second);
    assert!(inspection["template_id"].is_i64(), "{inspection}");
    assert_eq!(inspection["detected"], "generic");
    let done = s.import("harbor-2.csv", second);
    assert_eq!(done.counts.accepted, 1);
    assert_eq!(s.int("SELECT sum(gross_minor) FROM processor_balance_entries"), 15000);
}

#[test]
fn preview_matches_commit_and_saves_nothing() {
    let s = shop();
    let content = "Date,Description,Amount\n12/15/2026,A,1.00\nbad,B,2.00\n";
    let inspection = s.detected("p.csv", content);
    let mapping: Vec<Value> = inspection["mapping"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| json!({ "field": m["field"], "column": m["column"] }))
        .collect();
    let preview = s
        .op("import_preview", json!({ "inspection_id": inspection["inspection_id"], "source_kind": "bank_csv", "mapping": mapping, "options": inspection["options"] }))
        .unwrap();
    assert_eq!(preview["counts"]["accepted"], 1);
    assert_eq!(preview["counts"]["rejected"], 1);
    assert_eq!(s.int("SELECT (SELECT count(*) FROM bank_transactions) + (SELECT count(*) FROM import_batches) + (SELECT count(*) FROM source_rows)"), 0);
}

const TABLES: &[&str] = &[
    "source_rows",
    "bank_transactions",
    "sales",
    "processor_balance_entries",
    "processor_fees",
    "payouts",
    "payout_components",
    "vendor_bills",
    "customer_invoices",
    "purchase_orders",
    "purchase_order_lines",
];

fn totals(s: &Shop) -> Vec<i64> {
    TABLES.iter().map(|t| s.int(&format!("SELECT count(*) FROM {t}"))).collect()
}

#[test]
fn undo_removes_exactly_that_batch() {
    let s = shop();
    s.import("bank.csv", BANK);
    s.import("po.csv", PURCHASE_ORDER);
    let before = totals(&s);
    let square = s.import("transactions.csv", SQUARE_TXNS);
    let transfers = s.import("transfers.csv", SQUARE_TRANSFERS);
    s.op("import_undo", json!({ "batch_id": transfers.batch_id })).unwrap();
    s.op("import_undo", json!({ "batch_id": square.batch_id })).unwrap();
    assert_eq!(totals(&s), before);
    // The same file can be imported again afterwards.
    assert_eq!(s.import("transactions.csv", SQUARE_TXNS).counts.accepted, 2);
}

#[test]
fn undo_is_refused_when_an_approval_depends_on_it() {
    let s = shop();
    let bills = s.import("vendor-bills.csv", BILLS);
    s.ctx
        .db
        .write(|tx| Ok(tx.execute("UPDATE vendor_bills SET status = 'approved'", [])?))
        .unwrap();
    let refused = s.op("import_undo", json!({ "batch_id": bills.batch_id }));
    let message = refused.unwrap_err().to_string();
    assert!(message.contains("approved"), "{message}");
    assert_eq!(s.int("SELECT count(*) FROM vendor_bills"), 1);
}

#[test]
fn empty_and_unusable_files_say_what_is_wrong() {
    let s = shop();
    let done = s
        .try_import(
            "h.csv",
            b"Date,Description,Amount\n",
            Some(SourceKind::BankCsv),
            ParseOptions::default(),
        )
        .unwrap();
    assert_eq!(done.counts.total, 0);
    for (name, bytes) in [
        ("e.csv", &b""[..]),
        ("z.xlsx", &b"PK\x03\x04rest"[..]),
        ("broken.pdf", &b"%PDF-1.4 nonsense"[..]),
    ] {
        let result = s.try_import(name, bytes, None, ParseOptions::default());
        assert!(result.is_err(), "{name}");
    }
}

/// Run with `--ignored`; the peak memory figure is measured separately on a release build.
#[test]
#[ignore]
fn two_hundred_thousand_rows() {
    let s = shop();
    let mut content = String::from("Date,Description,Amount\n");
    for i in 0..200_000u32 {
        content.push_str(&format!("12/{:02}/2026,Row {i},1.01\n", 13 + i % 5));
    }
    let started = std::time::Instant::now();
    let done = s.import("big.csv", &content);
    println!("200000 rows in {:?}", started.elapsed());
    assert_eq!(done.counts.accepted, 200_000);
    assert_eq!(s.int("SELECT sum(amount_minor) FROM bank_transactions"), 20_200_000);
}

#[test]
fn a_chosen_type_and_header_row_are_read_again() {
    let s = shop();
    // A bank list under one line of preamble, with headings detection cannot place.
    let path = s.file("odd.csv", b"Export for Test Shop\nA,B,C\n12/14/2026,COFFEE,-4.00\n");
    let got = s
        .op(
            "import_inspect",
            json!({ "source": { "kind": "path", "path": path }, "source_kind": "bank_csv",
                "options": { "header_row": 2 } }),
        )
        .unwrap();
    assert_eq!(got["detected"], "bank_csv");
    assert_eq!(got["columns"], json!(["A", "B", "C"]));
    assert_eq!(got["total_rows"], 1);
    let fields: Vec<_> =
        got["mapping"].as_array().unwrap().iter().map(|m| m["field"].clone()).collect();
    assert!(fields.contains(&json!("posted_on")));
}

#[test]
fn a_file_can_be_opened_at_one_row() {
    let s = shop();
    let mut csv = String::from("Date,Description,Amount\n");
    for i in 1..=40 {
        csv.push_str(&format!("12/14/2026,ROW {i},-{i}.00\n"));
    }
    let done = s.import("long.csv", &csv);
    // Data row 30 sits on line 31 of the file; eight rows of context come before it.
    let id = s.int("SELECT id FROM source_rows WHERE row_number = 31");
    let got =
        s.op("import_get", json!({ "batch_id": done.batch_id, "from_source_row": id })).unwrap();
    assert_eq!(got["rows"][0]["source"]["row_number"], 23);
    assert_eq!(got["total_count"], 40);
}

/// A whole import of the same bank file with the given line ending: every row arrives, the
/// first one included, and each keeps the row number the file shows it on.
fn every_row_arrives_with(newline: &str) {
    let s = shop();
    let done = s.import("bank.csv", &BANK.replace('\n', newline));
    assert_eq!(counts(&done), (3, 0, 0, 0));
    assert_eq!(s.int("SELECT count(*) FROM bank_transactions"), 3);
    assert_eq!(s.int("SELECT sum(amount_minor) FROM bank_transactions"), 48_210 - 12_000 - 500);
    // The header is row 1.
    assert_eq!(
        s.text(
            "SELECT group_concat(r.row_number || ':' || t.description_raw, '|')
             FROM bank_transactions t JOIN source_rows r ON r.id = t.source_row_id
             ORDER BY r.row_number"
        ),
        "2:SQUARE INC TRANSFER|3:COFFEE SUPPLY CO|4:BANK FEE"
    );
}

#[test]
fn an_lf_file_imports_every_row() {
    every_row_arrives_with("\n");
}

#[test]
fn a_crlf_file_imports_every_row() {
    every_row_arrives_with("\r\n");
}

#[test]
fn a_rejected_or_held_row_can_be_fixed_skipped_taken_and_undone() {
    let s = shop();
    let first = "Date,Description,Amount,Balance\n\
        12/14/2026,SQUARE INC TRANSFER,482.10,10482.10\n\
        12/15/2026,COFFEE SUPPLY CO,oops,10362.10\n\
        12/15/2026,BANK FEE,-5.00,10357.10\n\
        12/15/2026,BANK FEE,-5.00,10357.10\n";
    let done = s.import("checking.csv", first);
    // The line without an amount is rejected; the fee listed twice is held as a repeat.
    assert_eq!(counts(&done), (2, 0, 1, 1));
    let detail = |outcome: &str| {
        let d =
            s.op("import_get", json!({ "batch_id": done.batch_id, "outcome": outcome })).unwrap();
        d["rows"][0].clone()
    };
    let bad = detail("rejected")["source"]["source_row_id"].as_i64().unwrap();
    let repeat = detail("duplicate")["source"]["source_row_id"].as_i64().unwrap();
    let total = "SELECT coalesce(sum(amount_minor), 0) FROM bank_transactions";
    assert_eq!(s.int(total), 48_210 - 500);
    let resolve = |ids: &[i64], action: &str, values: Value| {
        s.op(
            "import_rows_resolve",
            json!({ "source_row_ids": ids, "action": action, "values": values }),
        )
        .unwrap()
    };

    // Taken as it is, the unreadable line stays refused and nothing changes.
    let refused = resolve(&[bad], "accept", Value::Null);
    assert_eq!((refused["applied"].as_i64(), refused["refused"].as_i64()), (Some(0), Some(1)));
    assert_eq!(s.int(total), 47_710);

    let fixed = resolve(&[bad], "fix", json!([{ "field": "Amount", "value": "-120.00" }]));
    assert_eq!(fixed["rows"][0]["applied"], true, "{fixed}");
    assert_eq!(fixed["rows"][0]["record"]["kind"], "bank_transaction");
    assert_eq!(s.int(total), 35_710);
    let row = detail("accepted");
    let now = s.op("import_get", json!({ "batch_id": done.batch_id })).unwrap();
    let corrected = now["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["source"]["source_row_id"] == bad)
        .unwrap();
    // The file's own text is kept beside the correction.
    assert_eq!(corrected["raw"][2]["value"], "oops", "{corrected} {row}");
    assert_eq!(corrected["correction"]["values"][0]["value"], "-120.00");
    assert_eq!(corrected["correction"]["actor"], "owner");
    assert_eq!(
        (now["batch"]["counts"]["accepted"].as_i64(), now["batch"]["counts"]["rejected"].as_i64()),
        (Some(3), Some(0))
    );

    let taken = resolve(&[repeat], "accept", Value::Null);
    assert_eq!(taken["applied"], 1, "{taken}");
    assert_eq!(s.int(total), 35_210);

    let ids: Vec<i64> =
        [&fixed, &taken].iter().map(|r| r["rows"][0]["correction_id"].as_i64().unwrap()).collect();
    let undone = s.op("import_rows_undo", json!({ "correction_ids": ids })).unwrap();
    assert_eq!(undone["undone"], 2);
    assert_eq!(s.int(total), 47_710);
    assert_eq!(detail("rejected")["source"]["source_row_id"], bad);
    assert_eq!(detail("duplicate")["source"]["source_row_id"], repeat);

    let skipped = resolve(&[bad, repeat], "skip", Value::Null);
    assert_eq!(skipped["applied"], 2);
    assert_eq!(s.int("SELECT count(*) FROM source_rows WHERE outcome = 'skipped'"), 2);
    assert_eq!(s.int("SELECT count(*) FROM audit_events WHERE action LIKE 'import.row_%'"), 6);
    // Undoing the whole file still works and takes the decisions with it.
    s.op("import_undo", json!({ "batch_id": done.batch_id })).unwrap();
    assert_eq!(s.int("SELECT count(*) FROM row_corrections"), 0);
}

/// The process is killed during an import: the rows of its finished slices are on disk and
/// the batch never became committed. Opening the data again takes all of it back.
#[test]
fn an_import_cut_off_by_a_crash_leaves_nothing_behind() {
    let s = shop();
    s.import("transfers.csv", SQUARE_TRANSFERS);
    let rows = s.int("SELECT count(*) FROM source_rows");
    // A second file that adds to the same deposit and brings one of its own.
    let more = "Deposit Date,Payment Date,Type,Transaction ID,Collected,Fees,Deposited,Deposit ID\n\
2026-12-02,2026-12-01,Sale,TXN3,$5.00,-$0.25,$4.75,DEP1\n\
2026-12-03,2026-12-02,Sale,TXN4,$10.00,-$0.50,$9.50,DEP2\n";
    let cut = s.import("more.csv", more);
    assert_eq!(s.int("SELECT sum(amount_minor) FROM payouts"), 2401 + 475 + 950);
    s.ctx
        .db
        .write(|tx| {
            tx.execute(
                "UPDATE import_batches SET status = 'preview', committed_at = NULL WHERE id = ?1",
                [cut.batch_id],
            )?;
            Ok(())
        })
        .unwrap();

    let ctx = Ctx::open(s.dir.path().join("data").as_path()).unwrap();
    let again = Shop { dir: s.dir, ctx, id: s.id };
    assert_eq!(again.int("SELECT count(*) FROM payouts"), 1);
    assert_eq!(again.int("SELECT sum(amount_minor) FROM payouts"), 2401);
    assert_eq!(again.int("SELECT count(*) FROM source_rows"), rows);
    assert_eq!(counts(&again.import("more.csv", more)), (2, 0, 0, 0));
}
