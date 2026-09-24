//! Deterministic fictional sample business ("Juniper Street Bakehouse").
//!
//! This crate deliberately does not depend on `dt-core`, so the facts it
//! states are computed independently of the engine that is tested against them.

use std::path::Path;

use serde::{Deserialize, Serialize};

mod base;
mod docs;
mod export;
mod facts;
mod ledger;
mod pdf;

pub const DEFAULT_SEED: u32 = 20261217;
pub const BUSINESS_NAME: &str = "Juniper Street Bakehouse";
pub const AS_OF: &str = "2026-12-17";

pub const CHECKING: &str = "Checking ••4417";
pub const SAVINGS: &str = "Savings ••9082";
pub const CARD: &str = "Business Visa ••3306";

/// Header of the Harborline batch report, in column order.
pub const HARBOR_HEADER: [&str; 13] = export::HARBOR_HEADER;
pub const HARBOR_TEMPLATE: &str = "Harborline batch report";

/// Harborline's agreed pricing: rate in parts per million, per-item and monthly cents.
pub const HARBOR_CONTRACT: (i64, i64, i64) =
    (ledger::HARBOR_PPM, ledger::HARBOR_FIXED, ledger::HARBOR_MONTHLY);

/// How the owner files each regular payee: (text in the bank line, category key).
pub const CATEGORY_RULES: [(&str, &str); 25] = [
    ("BAYLINE GAS", "utilities"),
    ("BAYSIDE FUEL", "other"),
    ("BRIGHTWAVE FIBER", "utilities"),
    ("CEDAR MUTUAL", "insurance"),
    ("CITY LIGHT", "utilities"),
    ("CLEARLINE MOBILE", "utilities"),
    ("CLEARSPRING WATER", "utilities"),
    ("DOCKSIDE PIER LEASE", "rent"),
    ("EVERGREEN PEST", "other"),
    ("GATEHOUSE ALARM", "utilities"),
    ("HARBOR LINEN", "other"),
    ("HARBORLINE MSI FEES", "fees"),
    ("LEDGERLEAF", "software"),
    ("LOAFLY", "software"),
    ("NEIGHBOR HARDWARE", "equipment"),
    ("NORTHBANK DAIRY", "inventory"),
    ("ORCHARD LANE", "inventory"),
    ("PRINTWORKS", "marketing"),
    ("PROOFBOX", "software"),
    ("RESTAURANT SUPPLY", "equipment"),
    ("STACKBOX", "software"),
    ("STREAMCAST", "software"),
    ("TIDEWATER WASTE", "utilities"),
    ("STATE REVENUE", "taxes"),
    ("HARBORVIEW PROPERTIES", "rent"),
];

/// Files attached to the open dispute: (path, evidence kind, title). Delivery proof is missing.
pub const DISPUTE_EVIDENCE: [(&str, &str, &str); 3] = [
    ("evidence/catering-invoice-C-1103.pdf", "invoice", "Catering invoice C-1103"),
    ("evidence/catering-receipt-C-1103.pdf", "receipt", "Catering receipt C-1103"),
    ("evidence/dispute-notice-dp_1JSB1208.pdf", "processor_notice", "Dispute notice"),
];

#[derive(Debug, thiserror::Error)]
pub enum SampleError {
    #[error("could not write sample files: {0}")]
    Io(#[from] std::io::Error),
    #[error("could not write sample facts: {0}")]
    Json(#[from] serde_json::Error),
}

/// One generated source file, in the order it must be imported.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleFile {
    /// Relative to the output directory.
    pub path: String,
    /// A `SourceKind` wire name, such as `bank_csv`.
    pub source_kind: String,
    pub account_name: Option<String>,
    pub processor_key: Option<String>,
}

/// A planted situation the owner can verify.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub title: String,
    pub look_for: String,
    /// A `Section` wire name.
    pub section: String,
    /// `kind:value` naming the record after import, such as `invoice:INV-1048`.
    pub locator: Option<String>,
}

/// A number or statement tests can assert, computed by the generator itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fact {
    pub key: String,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub business_name: String,
    pub currency: String,
    pub timezone: String,
    pub as_of: String,
    pub files: Vec<SampleFile>,
    pub scenarios: Vec<Scenario>,
    pub facts: Vec<Fact>,
}

/// (id, title, what to look for, section, locator)
const SCENARIOS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "S01",
        "Sales that reconcile to the cent",
        "Open the Sep 15 Square transfer: sales less fees equal the deposit.",
        "money_in",
        "payout:SQD-20260915",
    ),
    (
        "S02",
        "A refund after the money was paid out",
        "The $48.60 refund of Nov 18 comes out of that day's transfer, not the Nov 12 one.",
        "money_in",
        "payout:SQD-20261118",
    ),
    (
        "S03",
        "A payout that arrived late",
        "Stripe sent it Dec 11; it reached the bank Dec 16 instead of Dec 14.",
        "money_in",
        "payout:po_1JSB20261211",
    ),
    (
        "S04",
        "A payout that never arrived",
        "The Square transfer for Saturday Dec 12 is not in the bank through Dec 17.",
        "money_in",
        "payout:SQD-20261212",
    ),
    (
        "S05",
        "One transfer, three invoices",
        "Fernhill's $3,417.75 on Dec 9 pays INV-1048, INV-1051 and INV-1053.",
        "receivables",
        "invoice:INV-1048",
    ),
    (
        "S06",
        "A part payment and a broken promise",
        "INV-1044 is partly paid. Marigold promised to pay INV-1039 on Dec 11 and did not.",
        "receivables",
        "invoice:INV-1039",
    ),
    (
        "S07a",
        "The same supplier bill three times",
        "Cascade CF-20931 is in the bill list and in two PDFs.",
        "money_out",
        "bill:CF 20931",
    ),
    (
        "S07b",
        "A bill paid twice",
        "Northbank ND-7716 ($642.80) left the bank on Nov 24 and again on Dec 1.",
        "money_out",
        "bill:ND-7716",
    ),
    (
        "S07c",
        "A credit never used",
        "Cascade credit CM-118 for $212.00 has not been taken off any bill.",
        "money_out",
        "credit:CM-118",
    ),
    (
        "S08",
        "A price rise hidden in the pack size",
        "Bread flour is still $28.50 a sack, but the sack went from 50 lb to 44 lb.",
        "money_out",
        "bill:CF-20988",
    ),
    (
        "S09",
        "A new processor fee and a higher rate",
        "Harborline's November statement charges 2.95% and adds a Network access fee.",
        "fees",
        "processor:harborline",
    ),
    (
        "S10",
        "A subscription that got dearer",
        "Loafly went from $49.00 to $64.00; ProofBox turned a $1 trial into $19.00 a month.",
        "recurring",
        "recurring:loafly",
    ),
    (
        "S11",
        "A week where bills arrive first",
        "Dec 28 to Jan 3 holds payroll, rent, suppliers and sales tax.",
        "cash",
        "invoice:INV-1059",
    ),
    (
        "S12",
        "A chargeback missing proof",
        "The $386.00 dispute is due Dec 22 and has no proof of delivery.",
        "chargebacks",
        "dispute:dp_1JSB1208",
    ),
    (
        "S13",
        "A transfer that could be two invoices",
        "\"T ROWAN\" $480.00 fits INV-1055 and INV-1057. It stays a proposal until you choose.",
        "money_in",
        "bank:T ROWAN",
    ),
    (
        "S14",
        "A deposit posted twice",
        "The Nov 6 Square deposit appears again on Nov 9.",
        "transactions",
        "bank:SQUARE INC SQ261105 JUNIPER ST BAKEH",
    ),
    (
        "S15",
        "Billed for more than arrived",
        "PO-3312 ordered 40 sacks, 38 arrived, 40 were billed.",
        "money_out",
        "bill:CF 20931",
    ),
    (
        "S16",
        "Files with real-world mess",
        "The savings file uses semicolons and day-first dates; checking has a broken row and a repeated row.",
        "imports",
        "file:savings-9082.csv",
    ),
    (
        "S17",
        "A scanned bill",
        "Northbank ND-7790 is a picture; confirm what was read from it.",
        "money_out",
        "bill:ND-7790",
    ),
];

/// The planted situations. They do not depend on the seed.
pub fn scenarios() -> Vec<Scenario> {
    SCENARIOS
        .iter()
        .map(|&(id, title, look_for, section, locator)| Scenario {
            id: id.into(),
            title: title.into(),
            look_for: look_for.into(),
            section: section.into(),
            locator: Some(locator.into()),
        })
        .collect()
}

fn entry(
    path: impl Into<String>,
    kind: &str,
    account: Option<&str>,
    processor: Option<&str>,
) -> SampleFile {
    SampleFile {
        path: path.into(),
        source_kind: kind.into(),
        account_name: account.map(Into::into),
        processor_key: processor.map(Into::into),
    }
}

fn write(root: &Path, path: &str, bytes: &[u8]) -> Result<(), SampleError> {
    let full = root.join(path);
    if let Some(dir) = full.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(full, bytes)?;
    Ok(())
}

/// Write every source file under `out_dir` and describe them. Same seed, same bytes.
pub fn generate(seed: u32, out_dir: &Path) -> Result<Manifest, SampleError> {
    let l = ledger::Ledger::build(seed);
    let (square, stripe, harbor) = (Some("square"), Some("stripe"), Some("harborline"));
    let mut files = Vec::new();
    let mut put = |file: SampleFile, bytes: &[u8]| -> Result<(), SampleError> {
        write(out_dir, &file.path, bytes)?;
        files.push(file);
        Ok(())
    };

    put(
        entry("bank/checking-4417.csv", "bank_csv", Some(CHECKING), None),
        export::checking(&l).as_bytes(),
    )?;
    put(entry("bank/savings-9082.csv", "bank_csv", Some(SAVINGS), None), &export::savings(&l))?;
    put(entry("bank/card-3306.csv", "card_csv", Some(CARD), None), export::card(&l).as_bytes())?;
    put(entry("catalog/products.csv", "products", None, None), export::products().as_bytes())?;
    put(
        entry("purchasing/purchase-orders.csv", "purchase_orders", None, None),
        export::purchase_orders().as_bytes(),
    )?;
    put(
        entry("purchasing/receiving.csv", "receiving", None, None),
        export::receiving().as_bytes(),
    )?;
    put(entry("bills/vendor-bills.csv", "vendor_bills", None, None), export::bills(&l).as_bytes())?;
    put(
        entry("bills/vendor-bill-lines.csv", "vendor_bill_lines", None, None),
        export::bill_lines(&l).as_bytes(),
    )?;
    put(
        entry("bills/vendor-credits.csv", "vendor_credits", None, None),
        export::credits().as_bytes(),
    )?;
    put(
        entry("invoices/customer-invoices.csv", "invoices", None, None),
        export::invoices(&l).as_bytes(),
    )?;
    put(
        entry("square/transfers.csv", "square_transfers", None, square),
        export::square_transfers(&l).as_bytes(),
    )?;
    put(
        entry("square/transactions.csv", "square_transactions", None, square),
        export::square_transactions(&l).as_bytes(),
    )?;
    put(
        entry("square/items.csv", "square_items", None, square),
        export::square_items(&l).as_bytes(),
    )?;
    put(
        entry("stripe/payouts.csv", "stripe_payouts", None, stripe),
        export::stripe_payouts(&l).as_bytes(),
    )?;
    put(
        entry("stripe/balance.csv", "stripe_balance", None, stripe),
        export::stripe_balance(&l).as_bytes(),
    )?;
    put(
        entry("stripe/refunds.csv", "stripe_refunds", None, stripe),
        export::stripe_refunds(&l).as_bytes(),
    )?;
    put(
        entry("stripe/disputes.csv", "stripe_disputes", None, stripe),
        export::stripe_disputes().as_bytes(),
    )?;
    for month in
        std::iter::once("2025-12".to_string()).chain((1..=12).map(|m| format!("2026-{m:02}")))
    {
        let path = format!("harborline/batches-{month}.csv");
        put(entry(path, "generic", None, harbor), export::harbor_month(&l, &month).as_bytes())?;
    }
    put(
        entry("catalog/inventory-counts.csv", "inventory", None, None),
        export::inventory().as_bytes(),
    )?;
    put(entry("catalog/recipes.csv", "recipes", None, None), export::recipes().as_bytes())?;

    for (path, bytes) in docs::all(&l, seed) {
        let kind = if path.starts_with("pdf/") {
            Some(entry(path.clone(), "pdf_invoice", None, None))
        } else if path.starts_with("harborline/statement") {
            Some(entry(path.clone(), "pdf_statement", None, harbor))
        } else if path == "harborline/pricing-schedule.pdf" {
            Some(entry(path.clone(), "pdf_contract", None, harbor))
        } else {
            None
        };
        match kind {
            Some(file) => put(file, &bytes)?,
            None => write(out_dir, &path, &bytes)?,
        }
    }
    for (name, bytes) in export::malformed() {
        write(out_dir, &format!("malformed/{name}"), &bytes)?;
    }

    let facts = facts::build(&l, seed);
    let mut text = serde_json::to_string_pretty(&facts)?;
    text.push('\n');
    write(out_dir, "expected-facts.json", text.as_bytes())?;

    Ok(Manifest {
        business_name: BUSINESS_NAME.into(),
        currency: "USD".into(),
        timezone: "America/Los_Angeles".into(),
        as_of: AS_OF.into(),
        files,
        scenarios: scenarios(),
        facts: facts
            .as_object()
            .map(|o| o.iter().map(|(k, v)| Fact { key: k.clone(), value: v.clone() }).collect())
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests;
