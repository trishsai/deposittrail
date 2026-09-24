//! The CSV files an owner would export. Square and Stripe layouts follow their dashboard
//! exports; the bank, card and business-tool layouts are ordinary; Harborline's is its own.

use crate::base::{Csv, Day, dec, european, thousands, usd, windows_1252};
use crate::ledger::*;

fn clock(minute: u32) -> String {
    format!("{:02}:{:02}:00", minute / 60, minute % 60)
}

/// Pacific time to UTC. The sample keeps sales between 7:00 and 15:40, so the date is the same.
fn utc(date: Day, minute: u32) -> String {
    let (y, _, _) = date.ymd();
    let summer = date >= Day::new(y, 3, 8) && date < Day::new(y, 11, 1);
    let m = minute + if summer { 7 * 60 } else { 8 * 60 };
    format!("{} {}", date.iso(), clock(m))
}

fn midnight(date: Day) -> String {
    format!("{} 00:00:00", date.iso())
}

pub fn square_transactions(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Date",
        "Time",
        "Time Zone",
        "Gross Sales",
        "Discounts",
        "Service Charges",
        "Net Sales",
        "Gift Card Sales",
        "Tax",
        "Tip",
        "Partial Refunds",
        "Total Collected",
        "Source",
        "Card",
        "Card Entry Methods",
        "Cash",
        "Square Gift Card",
        "Other Tender",
        "Fees",
        "Net Total",
        "Transaction ID",
        "Payment ID",
        "Card Brand",
        "PAN Suffix",
        "Device Name",
        "Event Type",
        "Location",
        "Deposit ID",
        "Deposit Date",
    ]);
    let zero = "$0.00".to_string();
    let deposit = |date: Day| l.transfers.iter().find(|t| t.activity == date);
    let row = |c: &mut Csv, s: &Sale, date: Day, minute: u32, id: &str, refund: bool| {
        let sign = if refund { -1 } else { 1 };
        let m = |v: i64| usd(sign * v);
        let fee = if refund { 0 } else { s.fee() };
        let card = if s.card { m(s.total()) } else { zero.clone() };
        let cash = if s.card { zero.clone() } else { m(s.total()) };
        let dep = if s.card { deposit(date) } else { None };
        c.row(&[
            date.iso(),
            clock(minute),
            "Pacific Time (US & Canada)".into(),
            m(s.net_sales),
            zero.clone(),
            zero.clone(),
            m(s.net_sales),
            zero.clone(),
            m(s.tax),
            m(s.tip),
            zero.clone(),
            m(s.total()),
            "Point of Sale".into(),
            card,
            if s.card { "Tapped" } else { "" }.into(),
            cash,
            zero.clone(),
            zero.clone(),
            usd(-fee),
            usd(sign * s.total() - fee),
            id.to_string(),
            format!("P{id}"),
            s.brand.to_string(),
            if s.card { s.last4.to_string() } else { String::new() },
            "Juniper counter".into(),
            if refund { "Refund" } else { "Payment" }.into(),
            "Juniper Street".into(),
            dep.map(|t| t.id.clone()).unwrap_or_default(),
            dep.map(|t| t.sent.iso()).unwrap_or_default(),
        ]);
    };
    let mut refunds = l.square_refunds.iter().peekable();
    for s in &l.sales {
        while let Some(r) = refunds.peek() {
            if r.date >= s.date {
                break;
            }
            row(&mut c, &l.sales[r.sale], r.date, 16 * 60, &r.id, true);
            refunds.next();
        }
        row(&mut c, s, s.date, s.minute, &s.id, false);
    }
    for r in refunds {
        row(&mut c, &l.sales[r.sale], r.date, 16 * 60, &r.id, true);
    }
    c.text
}

pub fn square_items(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Date",
        "Time",
        "Time Zone",
        "Category",
        "Item",
        "Qty",
        "Price Point Name",
        "SKU",
        "Gross Sales",
        "Discounts",
        "Net Sales",
        "Tax",
        "Transaction ID",
        "Payment ID",
        "Event Type",
        "Location",
    ]);
    for s in &l.sales {
        for &(item, qty) in &s.items {
            let i = &MENU[item];
            let gross = i.price * qty;
            c.row(&[
                s.date.iso(),
                clock(s.minute),
                "Pacific Time (US & Canada)".into(),
                i.category.into(),
                i.name.into(),
                qty.to_string(),
                "Regular".into(),
                i.sku.into(),
                usd(gross),
                "$0.00".into(),
                usd(gross),
                usd(crate::base::share(gross, 86_250)),
                s.id.clone(),
                format!("P{}", s.id),
                "Payment".into(),
                "Juniper Street".into(),
            ]);
        }
    }
    c.text
}

pub fn square_transfers(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Sent Date",
        "Estimated Arrival Date",
        "Deposit ID",
        "Status",
        "Total Collected",
        "Refunds",
        "Fees",
        "Net Total",
        "Bank Account",
    ]);
    for t in &l.transfers {
        c.row(&[
            t.sent.iso(),
            t.expected.iso(),
            t.id.clone(),
            "Sent".into(),
            usd(t.gross),
            usd(-t.refunds),
            usd(-t.fees),
            usd(t.amount),
            "First Cedar Bank ••4417".into(),
        ]);
    }
    c.text
}

pub fn stripe_balance(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "balance_transaction_id",
        "created_utc",
        "available_on_utc",
        "currency",
        "gross",
        "fee",
        "net",
        "reporting_category",
        "source_id",
        "description",
        "customer_name",
        "card_brand",
        "automatic_payout_id",
        "automatic_payout_effective_at_utc",
    ]);
    for t in &l.stripe {
        let p = t.payout.map(|i| &l.payouts[i]);
        let category = match t.kind {
            StripeKind::Charge => "charge",
            StripeKind::Refund => "refund",
            StripeKind::Dispute => "dispute",
            StripeKind::DisputeReversal => "dispute_reversal",
        };
        c.row(&[
            t.id.clone(),
            utc(t.date, t.minute),
            midnight(t.date.next_bank_day()),
            "usd".into(),
            dec(t.gross),
            dec(t.fee),
            dec(t.gross - t.fee),
            category.into(),
            t.source.clone(),
            t.description.clone(),
            t.customer.into(),
            t.brand.into(),
            p.map(|p| p.id.clone()).unwrap_or_default(),
            p.map(|p| midnight(p.landed.unwrap_or(p.expected))).unwrap_or_default(),
        ]);
    }
    c.text
}

pub fn stripe_payouts(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "id",
        "Amount",
        "Currency",
        "Created (UTC)",
        "Arrival Date (UTC)",
        "Status",
        "Type",
        "Destination",
    ]);
    for p in &l.payouts {
        c.row(&[
            p.id.clone(),
            dec(p.amount),
            "usd".into(),
            format!("{} 15:00", p.sent.iso()),
            // Stripe shows the expected date until the money arrives.
            format!("{} 00:00", p.landed.unwrap_or(p.expected).iso()),
            if p.landed.is_some() { "paid" } else { "in_transit" }.into(),
            "bank_account".into(),
            "First Cedar Bank ••4417".into(),
        ]);
    }
    c.text
}

pub fn stripe_refunds(l: &Ledger) -> String {
    let mut c =
        Csv::new(&["id", "Charge", "Amount", "Currency", "Created (UTC)", "Reason", "Status"]);
    for t in l.stripe.iter().filter(|t| t.kind == StripeKind::Refund) {
        let charge = t.description.trim_start_matches("Refund for ");
        c.row(&[
            t.source.clone(),
            charge.into(),
            dec(-t.gross),
            "usd".into(),
            utc(t.date, t.minute),
            "requested_by_customer".into(),
            "succeeded".into(),
        ]);
    }
    c.text
}

pub fn stripe_disputes() -> String {
    let mut c = Csv::new(&[
        "id",
        "Charge",
        "Amount",
        "Currency",
        "Reason",
        "Status",
        "Created (UTC)",
        "Evidence Due By (UTC)",
        "Fee",
    ]);
    c.row(&[
        "dp_1JSB0603",
        "ch_3JSBCATER0512",
        "124.00",
        "usd",
        "fraudulent",
        "won",
        "2026-06-03 18:00:00",
        "2026-06-17 23:59:59",
        "15.00",
    ]);
    c.row(&[
        "dp_1JSB1208",
        "ch_3JSBCATER1103",
        "386.00",
        "usd",
        "product_not_received",
        "needs_response",
        "2026-12-08 19:00:00",
        "2026-12-22 23:59:59",
        "15.00",
    ]);
    c.text
}

pub const HARBOR_HEADER: [&str; 13] = [
    "TERM ID",
    "BATCH NO",
    "SETTLE DT",
    "TXN DT",
    "TXN TIME",
    "CARD TYPE",
    "ACCT LAST4",
    "AUTH CD",
    "TXN AMT",
    "DISC RT",
    "DISC AMT",
    "ITEM FEE",
    "NET AMT",
];

/// One report per month: a two-line banner, then the batches.
pub fn harbor_month(l: &Ledger, month: &str) -> String {
    let mut c = Csv::new(&["HARBORLINE MERCHANT SERVICES - SETTLEMENT BATCH DETAIL"]);
    c.row(&[format!("Merchant: Juniper Street Bakehouse   Terminal: DK-01   Period: {month}")]);
    c.row(&HARBOR_HEADER);
    for t in l.harbor.iter().filter(|t| t.date.month() == month) {
        let b = &l.batches[t.batch];
        c.row(&[
            "DK-01".into(),
            b.id.clone(),
            b.expected.us(),
            t.date.us(),
            clock(t.minute),
            t.brand.into(),
            format!("{:04}", t.last4),
            t.auth.to_string(),
            thousands(t.amount),
            format!("{}.{:02}%", t.rate_ppm / 10_000, (t.rate_ppm % 10_000) / 100),
            dec(t.discount()),
            dec(HARBOR_FIXED),
            dec(t.amount - t.discount() - HARBOR_FIXED),
        ]);
    }
    c.text
}

pub fn checking(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Account Number",
        "Post Date",
        "Check",
        "Description",
        "Debit",
        "Credit",
        "Status",
        "Balance",
    ]);
    let mut balance = l.checking_opening;
    let mut broken = false;
    for t in &l.checking {
        // One line of system noise in the middle of the export.
        if !broken && t.date >= Day::new(2026, 8, 10) {
            c.row(&["XXXXXX4417", "08/1#/2026", "", "*** EXPORT INTERRUPTED - SEE STATEMENT"]);
            broken = true;
        }
        balance += t.amount;
        let row = [
            "XXXXXX4417".to_string(),
            t.date.us(),
            String::new(),
            t.desc.clone(),
            if t.amount < 0 { dec(-t.amount) } else { String::new() },
            if t.amount > 0 { dec(t.amount) } else { String::new() },
            "Posted".into(),
            dec(balance),
        ];
        c.row(&row);
        if t.repeated_in_file {
            c.row(&row);
        }
    }
    c.text
}

/// Semicolons, day first, `1.234,56`, Windows-1252.
pub fn savings(l: &Ledger) -> Vec<u8> {
    let mut c = Csv::with_sep(&["Date", "Description", "Amount", "Balance", "Currency"], ';');
    let mut balance = l.savings_opening;
    for t in &l.savings {
        balance += t.amount;
        c.row(&[t.date.dmy(), t.desc.clone(), european(t.amount), european(balance), "USD".into()]);
    }
    windows_1252(&c.text)
}

pub fn card(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Transaction Date",
        "Posted Date",
        "Card No.",
        "Description",
        "Category",
        "Debit",
        "Credit",
    ]);
    for t in &l.card {
        c.row(&[
            t.date.iso(),
            t.date.iso(),
            "3306".into(),
            t.desc.clone(),
            if t.category == "transfer" { "Payment" } else { "Purchase" }.into(),
            if t.amount < 0 { dec(-t.amount) } else { String::new() },
            if t.amount > 0 { dec(t.amount) } else { String::new() },
        ]);
    }
    c.text
}

pub fn invoices(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Invoice Number",
        "Customer",
        "Issue Date",
        "Due Date",
        "Subtotal",
        "Tax",
        "Total",
        "Amount Paid",
        "Status",
        "Paid Date",
        "Memo",
    ]);
    for i in &l.invoices {
        let paid = if i.recorded_paid.is_some() { i.amount } else { 0 };
        c.row(&[
            i.number.clone(),
            i.customer.into(),
            i.issued.us(),
            i.due.us(),
            dec(i.amount),
            "0.00".into(),
            dec(i.amount),
            dec(paid),
            if i.recorded_paid.is_some() { "Paid" } else { "Sent" }.into(),
            i.recorded_paid.map(Day::us).unwrap_or_default(),
            i.memo.into(),
        ]);
    }
    c.text
}

/// The bill list as the owner's tool exports it. CF-20931 is typed there as "CF 20931".
fn listed_number(number: &str) -> String {
    if number == "CF-20931" { "CF 20931".into() } else { number.into() }
}

fn category_name(key: &str) -> &'static str {
    if key == "taxes" { "Taxes" } else { "Inventory" }
}

pub fn bills(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Vendor",
        "Bill Number",
        "Bill Date",
        "Due Date",
        "Amount",
        "Status",
        "Paid Date",
        "Category",
        "PO Number",
    ]);
    for b in l.bills.iter().filter(|b| b.in_list) {
        c.row(&[
            b.vendor.into(),
            listed_number(&b.number),
            b.issued.us(),
            b.due.us(),
            dec(b.amount),
            if b.paid.is_empty() { "Open" } else { "Paid" }.into(),
            b.paid.first().map(|d| d.us()).unwrap_or_default(),
            category_name(b.category).into(),
            b.po.into(),
        ]);
    }
    c.text
}

pub fn bill_lines(l: &Ledger) -> String {
    let mut c = Csv::new(&[
        "Vendor",
        "Bill Number",
        "Line",
        "SKU",
        "Description",
        "Quantity",
        "Unit",
        "Pack Size",
        "Pack Unit",
        "Unit Price",
        "Line Total",
        "Line Type",
    ]);
    for b in l.bills.iter().filter(|b| b.in_list) {
        for (n, line) in b.lines.iter().enumerate() {
            c.row(&[
                b.vendor.into(),
                listed_number(&b.number),
                (n + 1).to_string(),
                line.sku.into(),
                line.description.into(),
                line.qty.to_string(),
                line.unit.into(),
                line.pack.to_string(),
                line.pack_unit.into(),
                dec(line.unit_price),
                dec(line.total()),
                line.kind.into(),
            ]);
        }
    }
    c.text
}

pub fn credits() -> String {
    let mut c =
        Csv::new(&["Vendor", "Credit Number", "Date", "Amount", "Reason", "Applied To", "Status"]);
    c.row(&["Cascade Flour Co.", "CM-118", "10/28/2026", "212.00", "Damaged bags", "", "Open"]);
    c.text
}

const PO_LINES: [(&str, &str, i64, i64, i64); 3] = [
    // sku, description, ordered, received, unit price
    ("BF-BREAD", "Bread flour", 40, 38, 2_850),
    ("WW-FLOUR", "Whole wheat flour", 10, 10, 3_160),
    ("RYE", "Dark rye flour", 12, 12, 3_100),
];

pub fn purchase_orders() -> String {
    let mut c = Csv::new(&[
        "PO Number",
        "Vendor",
        "Order Date",
        "Expected Date",
        "SKU",
        "Description",
        "Quantity",
        "Unit",
        "Pack Size",
        "Unit Price",
        "Line Total",
    ]);
    for (sku, what, ordered, _, price) in PO_LINES {
        let pack = if sku == "BF-BREAD" { "44" } else { "50" };
        c.row(&[
            "PO-3312",
            "Cascade Flour Co.",
            "11/27/2026",
            "12/03/2026",
            sku,
            what,
            &ordered.to_string(),
            "bag",
            pack,
            &dec(price),
            &dec(ordered * price),
        ]);
    }
    c.text
}

pub fn receiving() -> String {
    let mut c = Csv::new(&[
        "Receiving Number",
        "PO Number",
        "Vendor",
        "Received Date",
        "SKU",
        "Description",
        "Quantity Received",
        "Unit",
        "Pack Size",
    ]);
    for (sku, what, _, got, _) in PO_LINES {
        let pack = if sku == "BF-BREAD" { "44" } else { "50" };
        c.row(&[
            "RCV-0887",
            "PO-3312",
            "Cascade Flour Co.",
            "12/03/2026",
            sku,
            what,
            &got.to_string(),
            "bag",
            pack,
        ]);
    }
    c.text
}

/// sku, name, base unit, quantity on hand at the last count
pub const INGREDIENTS: &[(&str, &str, &str, i64)] = &[
    ("BF-BREAD", "Bread flour", "lb", 1_320),
    ("WW-FLOUR", "Whole wheat flour", "lb", 450),
    ("RYE", "Dark rye flour", "lb", 500),
    ("SUGAR", "Cane sugar", "lb", 600),
    ("BUTTER", "European butter", "lb", 180),
    ("MILK", "Whole milk", "each", 36),
    ("EGGS", "Cage free eggs", "each", 540),
    ("COFFEE", "Espresso blend", "lb", 65),
    ("BOXES", "Pastry boxes and cups", "each", 900),
    ("FRUIT", "Seasonal fruit and vegetables", "lb", 75),
];

pub fn products() -> String {
    let mut c = Csv::new(&["SKU", "Product Name", "Unit", "Price"]);
    for (sku, name, unit, _) in INGREDIENTS {
        c.row(&[*sku, name, unit, ""]);
    }
    for i in MENU {
        c.row(&[i.sku, i.name, "each", &dec(i.price)]);
    }
    c.text
}

pub fn inventory() -> String {
    let mut c =
        Csv::new(&["SKU", "Product Name", "Location", "Count Date", "Quantity On Hand", "Unit"]);
    for (month, percent) in [("11/16/2026", 112), ("12/14/2026", 100)] {
        for (sku, name, unit, qty) in INGREDIENTS {
            c.row(&[*sku, name, "Juniper Street", month, &(qty * percent / 100).to_string(), unit]);
        }
    }
    c.text
}

/// What goes into each thing sold: (item, ingredient, quantity, unit, items it makes). The
/// item and ingredient are SKUs; an ingredient may itself be something sold.
pub const RECIPES: &[(&str, &str, &str, &str, i64)] = &[
    ("JSB-101", "BF-BREAD", "4", "lb", 24),
    ("JSB-101", "BUTTER", "2", "lb", 24),
    ("JSB-101", "SUGAR", "6", "oz", 24),
    ("JSB-101", "MILK", "1", "each", 48),
    ("JSB-101", "EGGS", "2", "each", 24),
    ("JSB-101", "BOXES", "1", "each", 1),
    ("JSB-102", "BF-BREAD", "4", "lb", 24),
    ("JSB-102", "BUTTER", "3", "lb", 24),
    ("JSB-102", "SUGAR", "24", "oz", 24),
    ("JSB-102", "MILK", "1", "each", 48),
    ("JSB-102", "EGGS", "8", "each", 24),
    ("JSB-102", "BOXES", "1", "each", 1),
    ("JSB-103", "BF-BREAD", "3", "lb", 12),
    ("JSB-103", "SUGAR", "24", "oz", 12),
    ("JSB-103", "BUTTER", "1", "lb", 12),
    ("JSB-103", "EGGS", "3", "each", 12),
    ("JSB-103", "MILK", "1", "each", 48),
    ("JSB-103", "BOXES", "1", "each", 1),
    ("JSB-104", "BF-BREAD", "2", "lb", 12),
    ("JSB-104", "WW-FLOUR", "8", "oz", 12),
    ("JSB-104", "BUTTER", "1", "lb", 12),
    ("JSB-104", "SUGAR", "8", "oz", 12),
    ("JSB-104", "EGGS", "3", "each", 12),
    ("JSB-104", "FRUIT", "1", "lb", 12),
    ("JSB-104", "BOXES", "1", "each", 1),
    ("JSB-201", "BF-BREAD", "22", "lb", 20),
    ("JSB-201", "WW-FLOUR", "4", "lb", 20),
    ("JSB-202", "RYE", "12", "lb", 20),
    ("JSB-202", "BF-BREAD", "14", "lb", 20),
    ("JSB-203", "BF-BREAD", "13", "lb", 20),
    ("JSB-301", "COFFEE", "1", "lb", 16),
    ("JSB-301", "BOXES", "1", "each", 1),
    ("JSB-302", "COFFEE", "1", "lb", 21),
    ("JSB-302", "MILK", "1", "each", 12),
    ("JSB-302", "BOXES", "1", "each", 1),
    ("JSB-401", "JSB-203", "1", "each", 2),
    ("JSB-401", "EGGS", "2", "each", 1),
    ("JSB-401", "FRUIT", "4", "oz", 1),
    ("JSB-401", "BUTTER", "1", "oz", 2),
    ("JSB-401", "BOXES", "1", "each", 1),
    ("JSB-402", "FRUIT", "12", "oz", 1),
    ("JSB-402", "JSB-201", "1", "each", 8),
    ("JSB-402", "BOXES", "1", "each", 1),
    ("JSB-501", "BF-BREAD", "24", "oz", 1),
    ("JSB-501", "SUGAR", "24", "oz", 1),
    ("JSB-501", "BUTTER", "1", "lb", 1),
    ("JSB-501", "EGGS", "8", "each", 1),
    ("JSB-501", "MILK", "1", "each", 4),
    ("JSB-501", "FRUIT", "8", "oz", 1),
    ("JSB-501", "BOXES", "1", "each", 1),
    ("JSB-502", "JSB-101", "2", "each", 1),
    ("JSB-502", "JSB-103", "2", "each", 1),
    ("JSB-502", "JSB-104", "2", "each", 1),
    ("JSB-502", "BOXES", "1", "each", 1),
];

pub fn recipes() -> String {
    let mut c = Csv::new(&[
        "Item Sold",
        "Item Code",
        "Ingredient",
        "Ingredient Code",
        "Quantity",
        "Unit",
        "Makes",
    ]);
    let name = |sku: &str| {
        INGREDIENTS
            .iter()
            .map(|i| (i.0, i.1))
            .chain(MENU.iter().map(|i| (i.sku, i.name)))
            .find(|i| i.0 == sku)
            .map_or("", |i| i.1)
    };
    for &(item, ingredient, quantity, unit, makes) in RECIPES {
        c.row(&[
            name(item),
            item,
            name(ingredient),
            ingredient,
            quantity,
            unit,
            &makes.to_string(),
        ]);
    }
    c.text
}

/// Files that should be refused or flagged, never silently accepted.
pub fn malformed() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("empty.csv", Vec::new()),
        ("header-only.csv", b"Post Date,Description,Debit,Credit,Balance\r\n".to_vec()),
        ("broken-quote.csv", b"Post Date,Description,Amount\r\n03/02/2026,\"UNCLOSED,12.00\r\n03/03/2026,OK,4.00\r\n".to_vec()),
        ("wrong-columns.csv", b"alpha,beta\r\n1,2\r\n3,4,5\r\n".to_vec()),
        ("bad-values.csv", b"Post Date,Description,Amount\r\n02/30/2026,NO SUCH DAY,10.00\r\n03/01/2026,NOT A NUMBER,ten dollars\r\n03/02/2026,,\r\n".to_vec()),
        ("not-a-pdf.pdf", b"This file is named like a PDF but is plain text.\n".to_vec()),
        ("truncated.pdf", b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog".to_vec()),
    ]
}
