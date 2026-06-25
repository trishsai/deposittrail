//! The documents: supplier bills, customer invoices, the fictional processor's statements and
//! contract, and the dispute papers. Every page says it is a fictional sample.

use crate::base::{Day, d, dec, thousands, usd};
use crate::ledger::*;
use crate::pdf::{Page, document, scan};

const FOOTER: &str =
    "Fictional sample document made for DepositTrail. No real company, person or account.";

fn sheet(title: &str, from: &str, address: &str) -> Page {
    let mut p = Page::default();
    p.band(0.0, 0.0, 612.0, 8.0, 0.25);
    p.bold(54.0, 62.0, 17.0, from);
    p.muted(54.0, 78.0, 9.0, address);
    p.right(558.0, 62.0, 17.0, true, title);
    p.rule(54.0, 558.0, 96.0, 0.75);
    p.muted(54.0, 750.0, 8.0, FOOTER);
    p
}

fn pairs(p: &mut Page, y: f64, rows: &[(&str, String)]) -> f64 {
    let mut y = y;
    for (label, value) in rows {
        p.muted(54.0, y, 10.0, label);
        p.text(190.0, y, 10.0, value);
        y += 17.0;
    }
    y
}

fn table(p: &mut Page, y: f64, head: &[(&str, f64)], rows: &[Vec<String>], step: f64) -> f64 {
    p.band(54.0, y - 11.0, 504.0, 16.0, 0.93);
    for (i, (label, x)) in head.iter().enumerate() {
        if i == 0 { p.bold(*x, y, 9.0, label) } else { p.right(*x, y, 9.0, true, label) }
    }
    let mut y = y + step + 3.0;
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            let x = head[i].1;
            if i == 0 { p.text(x, y, 9.5, cell) } else { p.right(x, y, 9.5, false, cell) }
        }
        p.rule(54.0, 558.0, y + 5.0, 0.9);
        y += step;
    }
    y
}

fn total(p: &mut Page, y: f64, label: &str, cents: i64) {
    p.bold(360.0, y, 11.0, label);
    p.right(558.0, y, 12.0, true, &usd(cents));
}

fn bill_of<'a>(l: &'a Ledger, number: &str) -> Option<&'a Bill> {
    l.bills.iter().find(|b| b.number == number)
}

fn cascade(bill: &Bill, resent: bool) -> Vec<u8> {
    let mut p = sheet("INVOICE", "Cascade Flour Co.", "2200 Mill Spur Road, Alder Falls, OR 97000");
    let y = pairs(
        &mut p,
        122.0,
        &[
            ("Invoice number", bill.number.clone()),
            ("Invoice date", bill.issued.long()),
            ("Due date", bill.due.long()),
            ("Purchase order", bill.po.to_string()),
            ("Bill to", "Juniper Street Bakehouse".into()),
        ],
    );
    if resent {
        p.bold(400.0, 122.0, 10.0, "COPY - SENT AGAIN");
    }
    let rows: Vec<Vec<String>> = bill
        .lines
        .iter()
        .map(|l| {
            let pack = if l.kind == "item" {
                format!("{} {}", l.pack, l.pack_unit)
            } else {
                String::new()
            };
            vec![l.description.into(), l.qty.to_string(), pack, dec(l.unit_price), dec(l.total())]
        })
        .collect();
    let y = table(
        &mut p,
        y + 24.0,
        &[
            ("Description", 58.0),
            ("Qty", 320.0),
            ("Pack size", 390.0),
            ("Unit price", 470.0),
            ("Amount", 554.0),
        ],
        &rows,
        20.0,
    );
    total(&mut p, y + 14.0, "Total due", bill.amount);
    p.muted(
        54.0,
        y + 60.0,
        9.0,
        "Payment terms: net 20 days. Please quote the invoice number with your payment.",
    );
    document(&[p])
}

fn dairy_scan(seed: u32, bill: &Bill) -> Vec<u8> {
    let mut lines: Vec<(f64, f64, f64, bool, String)> = vec![
        (110.0, 130.0, 44.0, true, "NORTHBANK DAIRY".into()),
        (110.0, 205.0, 22.0, false, "18 CREAMERY LANE, ALDER FALLS, OR 97000".into()),
        (850.0, 140.0, 38.0, true, "INVOICE".into()),
        (110.0, 320.0, 27.0, true, format!("INVOICE NUMBER: {}", bill.number)),
        (110.0, 375.0, 27.0, false, format!("INVOICE DATE: {}", bill.issued.us())),
        (110.0, 430.0, 27.0, false, format!("DUE DATE: {}", bill.due.us())),
        (110.0, 485.0, 27.0, false, "BILL TO: JUNIPER STREET BAKEHOUSE".into()),
        (110.0, 590.0, 24.0, true, "DESCRIPTION".into()),
        (660.0, 590.0, 24.0, true, "QTY".into()),
        (800.0, 590.0, 24.0, true, "PRICE".into()),
        (1000.0, 590.0, 24.0, true, "AMOUNT".into()),
    ];
    let mut y = 660.0;
    for l in &bill.lines {
        lines.push((110.0, y, 24.0, false, l.description.to_uppercase()));
        lines.push((660.0, y, 24.0, false, l.qty.to_string()));
        lines.push((800.0, y, 24.0, false, dec(l.unit_price)));
        lines.push((1000.0, y, 24.0, false, thousands(l.total())));
        y += 58.0;
    }
    lines.push((560.0, y + 50.0, 32.0, true, format!("TOTAL DUE: {}", usd(bill.amount))));
    lines.push((
        110.0,
        1560.0,
        18.0,
        false,
        "FICTIONAL SAMPLE DOCUMENT MADE FOR DEPOSITTRAIL".into(),
    ));
    scan(seed, &lines, &[255.0, 632.0, y + 10.0])
}

fn statement(l: &Ledger, month: &str) -> Vec<u8> {
    let (first, last) = l
        .harbor
        .iter()
        .filter(|t| t.date.month() == month)
        .fold((None, None), |(a, _), t| (a.or(Some(t.date)), Some(t.date)));
    let (Some(first), Some(last)) = (first, last) else { return Vec::new() };
    let fees = l.fees();
    let fee = |name: &str| {
        fees.iter()
            .find(|((p, m, n), _)| *p == "harborline" && m == month && *n == name)
            .map_or(0, |f| *f.1)
    };
    let volume = l.volume().get(&("harborline", month.to_string())).copied().unwrap_or(0);
    let count = l.harbor.iter().filter(|t| t.date.month() == month).count();
    let rate = if month >= "2026-11" { HARBOR_NEW_PPM } else { HARBOR_PPM };
    let mut p = sheet(
        "MONTHLY STATEMENT",
        "Harborline Merchant Services",
        "90 Pier Road, Alder Falls, OR 97000",
    );
    let y = pairs(
        &mut p,
        120.0,
        &[
            ("Merchant", "Juniper Street Bakehouse - Dockside Kiosk".into()),
            ("Statement period", format!("{} to {}", first.long(), last.long())),
            ("Card sales", format!("{count} transactions")),
            ("Gross card volume", usd(volume)),
        ],
    );
    let mut rows = vec![
        vec![
            format!("Discount fee ({}.{:02}%)", rate / 10_000, (rate % 10_000) / 100),
            dec(fee("Discount fee")),
        ],
        vec!["Per-item fee ($0.10)".into(), dec(fee("Per-item fee"))],
        vec!["Monthly service fee".into(), dec(fee("Monthly service fee"))],
    ];
    if fee("Network access fee") != 0 {
        rows.push(vec!["Network access fee".into(), dec(fee("Network access fee"))]);
    }
    let total_fees: i64 =
        fees.iter().filter(|((p, m, _), _)| *p == "harborline" && m == month).map(|f| *f.1).sum();
    let y = table(&mut p, y + 18.0, &[("Fee", 58.0), ("Amount", 554.0)], &rows, 16.0);
    total(&mut p, y + 8.0, "Total fees", total_fees);
    let rows: Vec<Vec<String>> = l
        .batches
        .iter()
        .filter(|b| b.activity.month() == month)
        .map(|b| {
            vec![
                format!("Batch {}", b.id),
                b.activity.us(),
                dec(b.gross),
                dec(b.fees),
                dec(b.amount),
            ]
        })
        .collect();
    table(
        &mut p,
        y + 40.0,
        &[
            ("Batch", 58.0),
            ("Sales date", 220.0),
            ("Gross", 340.0),
            ("Fees", 440.0),
            ("Net deposit", 554.0),
        ],
        &rows,
        12.0,
    );
    document(&[p])
}

fn contract() -> Vec<u8> {
    let mut p = sheet(
        "PRICING SCHEDULE",
        "Harborline Merchant Services",
        "90 Pier Road, Alder Falls, OR 97000",
    );
    let y = pairs(
        &mut p,
        122.0,
        &[
            ("Merchant", "Juniper Street Bakehouse".into()),
            ("Terminal", "DK-01, Dockside Kiosk".into()),
            ("Effective date", "December 1, 2025".into()),
            ("Term", "24 months".into()),
        ],
    );
    let rows = vec![
        vec!["Card discount rate".into(), "2.75%".into()],
        vec!["Per-transaction fee".into(), "$0.10".into()],
        vec!["Monthly service fee".into(), "$10.00".into()],
    ];
    let y = table(&mut p, y + 24.0, &[("Charge", 58.0), ("Price", 554.0)], &rows, 22.0);
    p.text(
        54.0,
        y + 30.0,
        10.0,
        "No other monthly or network charges apply unless agreed in writing.",
    );
    document(&[p])
}

fn customer_invoice(
    number: &str,
    customer: &str,
    issued: Day,
    due: Day,
    what: &str,
    cents: i64,
) -> Vec<u8> {
    let mut p =
        sheet("INVOICE", "Juniper Street Bakehouse", "41 Juniper Street, Alder Falls, OR 97000");
    let y = pairs(
        &mut p,
        122.0,
        &[
            ("Invoice number", number.into()),
            ("Invoice date", issued.long()),
            ("Due date", due.long()),
            ("Bill to", customer.into()),
        ],
    );
    let y = table(
        &mut p,
        y + 24.0,
        &[("Description", 58.0), ("Amount", 554.0)],
        &[vec![what.into(), dec(cents)]],
        22.0,
    );
    total(&mut p, y + 14.0, "Total due", cents);
    document(&[p])
}

fn receipt() -> Vec<u8> {
    let mut p =
        sheet("RECEIPT", "Juniper Street Bakehouse", "41 Juniper Street, Alder Falls, OR 97000");
    pairs(
        &mut p,
        122.0,
        &[
            ("Order", "Catering order #C-1103".into()),
            ("Customer", "Orla Penrose".into()),
            ("Paid on", d(11, 3).long()),
            ("Paid by", "Card, online (charge ch_3JSBCATER1103)".into()),
            ("Amount paid", usd(38_600)),
        ],
    );
    document(&[p])
}

fn notice() -> Vec<u8> {
    let mut p =
        sheet("DISPUTE NOTICE", "Saved copy of a card dispute", "Kept by Juniper Street Bakehouse");
    pairs(
        &mut p,
        122.0,
        &[
            ("Dispute", "dp_1JSB1208".into()),
            ("Charge", "ch_3JSBCATER1103".into()),
            ("Received", d(12, 8).long()),
            ("Reason given", "Product not received".into()),
            ("Amount disputed", usd(38_600)),
            ("Dispute fee", usd(STRIPE_DISPUTE_FEE)),
            ("Evidence due", d(12, 22).long()),
        ],
    );
    p.text(54.0, 270.0, 10.0, "Proof that the order was delivered has not been found yet.");
    document(&[p])
}

/// (path, bytes) for every document.
pub fn all(l: &Ledger, seed: u32) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if let Some(b) = bill_of(l, "CF-20931") {
        out.push(("pdf/cascade-flour-dec.pdf".to_string(), cascade(b, false)));
        out.push(("pdf/scan_0047.pdf".to_string(), cascade(b, true)));
    }
    if let Some(b) = bill_of(l, "ND-7790") {
        out.push(("pdf/northbank-nd-7790.pdf".to_string(), dairy_scan(seed, b)));
    }
    for month in harbor_statement_months() {
        out.push((format!("harborline/statement-{month}.pdf"), statement(l, &month)));
    }
    out.push(("harborline/pricing-schedule.pdf".to_string(), contract()));
    for number in ["INV-1059", "INV-1062"] {
        if let Some(i) = l.invoices.iter().find(|i| i.number == number) {
            out.push((
                format!("invoices/{number}.pdf"),
                customer_invoice(&i.number, i.customer, i.issued, i.due, i.memo, i.amount),
            ));
        }
    }
    out.push((
        "evidence/catering-invoice-C-1103.pdf".to_string(),
        customer_invoice(
            "C-1103",
            "Orla Penrose",
            d(11, 3),
            d(11, 3),
            "Catering order #C-1103, holiday lunch",
            38_600,
        ),
    ));
    out.push(("evidence/catering-receipt-C-1103.pdf".to_string(), receipt()));
    out.push(("evidence/dispute-notice-dp_1JSB1208.pdf".to_string(), notice()));
    out
}
