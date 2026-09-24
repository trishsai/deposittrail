//! What kind of file is this?

use crate::api::types::SourceKind;
use crate::ingest::profiles::{CSV_KINDS, norm_header, signature};

pub struct Detection {
    pub kind: SourceKind,
    pub confidence_ppm: i64,
    /// Plain-language evidence, shown to the owner.
    pub reasons: Vec<String>,
}

pub fn label(kind: SourceKind) -> &'static str {
    use SourceKind as K;
    match kind {
        K::BankCsv => "bank statement",
        K::CardCsv => "business card statement",
        K::SquareTransactions => "Square transactions export",
        K::SquareTransfers => "Square transfers export",
        K::SquareItems => "Square item sales export",
        K::StripeBalance => "Stripe balance transactions export",
        K::StripePayouts => "Stripe payouts export",
        K::StripePayments => "Stripe payments export",
        K::StripeRefunds => "Stripe refunds export",
        K::StripeDisputes => "Stripe disputes export",
        K::Invoices => "customer invoice list",
        K::CustomerPayments => "customer payment list",
        K::VendorBills => "vendor bill list",
        K::VendorBillLines => "vendor bill line list",
        K::VendorCredits => "vendor credit list",
        K::PurchaseOrders => "purchase order list",
        K::Receiving => "receiving record list",
        K::Products => "product list",
        K::Inventory => "inventory count",
        K::Recipes => "recipe file",
        K::PdfInvoice => "invoice or bill PDF",
        K::PdfStatement => "processor statement PDF",
        K::PdfContract => "processor contract PDF",
        K::Generic => "sales or batch export from another system",
        K::Unknown => "unrecognized file",
    }
}

/// Detect a delimited file from its header row and file name.
pub fn detect_csv(file_name: &str, columns: &[String]) -> Detection {
    let headers: Vec<String> = columns.iter().map(|c| norm_header(c)).collect();
    let name = norm_header(file_name);
    let mut best = Detection {
        kind: SourceKind::Unknown,
        confidence_ppm: 0,
        reasons: vec![
            "The column names do not match a known export; choose the type and map the columns."
                .into(),
        ],
    };
    let mut best_score = 0_i64;
    for &kind in CSV_KINDS {
        let groups = signature(kind);
        let found: Vec<&str> = groups
            .iter()
            .filter_map(|alts| alts.iter().find(|a| headers.iter().any(|h| h == *a)).copied())
            .collect();
        if found.len() < groups.len() {
            continue;
        }
        // Longer signatures are more specific.
        let mut score = found.len() as i64 * 100;
        // An evidence deadline appears in no other export, though the rest overlaps refunds.
        if kind == SourceKind::StripeDisputes {
            score += 300;
        }
        let hint = match kind {
            SourceKind::CardCsv => {
                ["card", "visa", "mastercard", "amex"].iter().any(|w| name.contains(w))
            }
            SourceKind::Generic => {
                ["batch", "harborline", "merchant"].iter().any(|w| name.contains(w))
            }
            SourceKind::BankCsv => ["bank", "checking", "savings"].iter().any(|w| name.contains(w)),
            SourceKind::Inventory => name.contains("inventory"),
            SourceKind::Products => name.contains("product"),
            SourceKind::Recipes => name.contains("recipe"),
            SourceKind::CustomerPayments => name.contains("payment"),
            SourceKind::Invoices => name.contains("invoice"),
            SourceKind::VendorBills => name.contains("bill"),
            _ => false,
        };
        if hint {
            score += 150;
        }
        if score > best_score {
            best_score = score;
            let mut reasons =
                vec![format!("Has the columns of a {}: {}.", label(kind), found.join(", "))];
            if hint {
                reasons.push("The file name agrees.".into());
            }
            let confidence =
                (600_000 + found.len() as i64 * 80_000 + i64::from(hint) * 50_000).min(980_000);
            best = Detection { kind, confidence_ppm: confidence, reasons };
        }
    }
    best
}

/// Detect a PDF from its text.
pub fn detect_pdf(text: &str) -> Detection {
    let t = text.to_lowercase();
    let count = |words: &[&str]| words.iter().filter(|w| t.contains(*w)).count() as i64;
    let statement = count(&[
        "statement",
        "merchant",
        "processing fees",
        "card volume",
        "gross sales",
        "deposits",
        "statement period",
    ]);
    let contract = count(&[
        "agreement",
        "contract",
        "pricing schedule",
        "rate schedule",
        "effective date",
        "term of",
        "per transaction",
    ]);
    let invoice =
        count(&["invoice", "bill to", "amount due", "total due", "due date", "subtotal", "qty"]);
    let (kind, hits) = if statement >= 3 && statement >= invoice && statement >= contract {
        (SourceKind::PdfStatement, statement)
    } else if contract >= 3 && contract > invoice {
        (SourceKind::PdfContract, contract)
    } else if invoice >= 2 {
        (SourceKind::PdfInvoice, invoice)
    } else {
        return Detection {
            kind: SourceKind::Unknown,
            confidence_ppm: 0,
            reasons: vec![
                "The text does not read like an invoice, statement or contract; choose the type."
                    .into(),
            ],
        };
    };
    Detection {
        kind,
        confidence_ppm: (500_000 + hits * 90_000).min(950_000),
        reasons: vec![format!("The wording matches a {}.", label(kind))],
    }
}
