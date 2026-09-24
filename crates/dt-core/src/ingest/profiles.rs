//! Target fields and header synonyms for each source kind (Square, Stripe, bank, ...).
//! Header names and where they were found are listed in docs/IMPORT_FORMATS.md.

use crate::api::types::SourceKind;

/// What a cell of this field must contain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Text,
    Date,
    Money,
    /// A quantity or sub-cent unit price, stored in millionths.
    Micro,
}

pub struct TargetField {
    pub name: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub required: bool,
    pub ty: FieldType,
    /// Header spellings seen in real exports, normalised by [`norm_header`].
    /// The first is the current name, the rest are older or renamed forms.
    pub synonyms: &'static [&'static str],
}

/// Lower case, punctuation turned into single spaces.
pub fn norm_header(text: &str) -> String {
    let lower = text.to_lowercase();
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

macro_rules! fields {
    ($($name:literal, $label:literal, $ty:ident, $req:literal, [$($syn:literal),* $(,)?], $help:literal;)*) => {
        &[$(TargetField { name: $name, label: $label, help: $help, required: $req,
            ty: FieldType::$ty, synonyms: &[$($syn),*] }),*]
    };
}

const BANK: &[TargetField] = fields![
    "posted_on", "Date", Date, true, ["date", "posted date", "posting date", "post date", "transaction date", "trans date", "buchungstag", "booking date", "value date", "datum", "fecha"], "The day the bank recorded the transaction.";
    "description", "Description", Text, true, ["description", "transaction description", "details", "memo", "narrative", "payee", "name", "buchungstext", "verwendungszweck", "beschreibung", "particulars"], "The bank's text for the transaction.";
    "amount", "Amount", Money, false, ["amount", "transaction amount", "betrag", "value", "amt"], "Positive is money in, negative is money out.";
    "debit", "Money out", Money, false, ["debit", "withdrawal", "withdrawals", "debit amount", "money out", "paid out", "charge"], "Used when the file has separate in and out columns.";
    "credit", "Money in", Money, false, ["credit", "deposit", "deposits", "credit amount", "money in", "paid in", "payment"], "Used when the file has separate in and out columns.";
    "balance", "Balance after", Money, false, ["balance", "running balance", "running bal", "ledger balance", "available balance", "saldo"], "The account balance after the transaction.";
    "reference", "Reference", Text, false, ["reference", "reference number", "ref", "ref number", "transaction id", "fitid", "confirmation number", "referenz"], "A bank reference, if there is one.";
    "check_number", "Check number", Text, false, ["check number", "check no", "check", "cheque number", "check or slip"], "";
    "txn_type", "Type", Text, false, ["type", "transaction type", "trans type"], "";
    "counterparty", "Other party", Text, false, ["counterparty", "merchant", "merchant name", "payer", "beneficiary"], "Who paid or was paid.";
    "currency", "Currency", Text, false, ["currency", "currency code", "waehrung"], "";
    "account_number", "Account", Text, false, ["account", "account number", "account no", "acct", "card number", "card no"], "Only the last four digits are kept.";
    "category", "Category", Text, false, ["category"], "The bank's own category.";
];

const SQUARE_TRANSACTIONS: &[TargetField] = fields![
    "date", "Date", Date, true, ["date", "transaction date"], "";
    "time", "Time", Text, false, ["time"], "";
    "gross_sales", "Gross sales", Money, false, ["gross sales"], "";
    "discounts", "Discounts", Money, false, ["discounts", "discount"], "";
    "service_charges", "Service charges", Money, false, ["service charges"], "";
    "gift_card_sales", "Gift card sales", Money, false, ["gift card sales", "gift card load"], "";
    "tax", "Tax", Money, false, ["tax"], "";
    "tip", "Tip", Money, false, ["tip", "tips"], "";
    "partial_refunds", "Partial refunds", Money, false, ["partial refunds"], "";
    "total_collected", "Total collected", Money, true, ["total collected", "total", "gross amount"], "Everything the customer paid.";
    "card", "Card amount", Money, false, ["card"], "The part paid by card.";
    "cash", "Cash amount", Money, false, ["cash"], "";
    "fees", "Fees", Money, false, ["fees", "processing fees", "fee"], "Square's processing fee (shown as a negative number).";
    "net_total", "Net total", Money, false, ["net total", "net"], "";
    "transaction_id", "Transaction ID", Text, true, ["transaction id"], "";
    "payment_id", "Payment ID", Text, false, ["payment id"], "";
    "card_brand", "Card brand", Text, false, ["card brand"], "";
    "deposit_id", "Deposit ID", Text, false, ["deposit id", "transfer id"], "";
    "event_type", "Event type", Text, false, ["event type", "transaction type"], "Payment or refund.";
    "status", "Status", Text, false, ["transaction status", "status"], "";
    "location", "Location", Text, false, ["location"], "";
    "customer", "Customer", Text, false, ["customer name", "customer"], "";
    "description", "Description", Text, false, ["description", "details"], "";
    "channel", "Source", Text, false, ["source"], "";
];

const SQUARE_TRANSFERS: &[TargetField] = fields![
    "deposit_date", "Transfer date", Date, true, ["deposit date", "transfer date", "sent date", "date"], "The day Square sent the money.";
    "arrival_date", "Expected arrival", Date, false, ["arrival date", "expected deposit date", "estimated arrival", "estimated arrival date"], "";
    "deposit_id", "Deposit ID", Text, true, ["deposit id", "transfer id"], "Rows with the same ID arrive as one deposit.";
    "transaction_id", "Transaction ID", Text, false, ["transaction id", "payment id"], "";
    "type", "Type", Text, false, ["type"], "";
    "collected", "Collected", Money, false, ["collected", "total collected", "gross"], "";
    "fees", "Fees", Money, false, ["fees", "fee"], "";
    "deposited", "Deposited", Money, true, ["deposited", "net deposit", "net amount", "amount", "net total"], "What reaches the bank.";
    "status", "Status", Text, false, ["status"], "";
    "currency", "Currency", Text, false, ["currency"], "";
];

const SQUARE_ITEMS: &[TargetField] = fields![
    "date", "Date", Date, true, ["date"], "";
    "item", "Item", Text, true, ["item", "item name"], "";
    "quantity", "Quantity", Micro, true, ["qty", "quantity"], "";
    "sku", "SKU", Text, false, ["sku"], "";
    "gross_sales", "Gross sales", Money, false, ["gross sales"], "";
    "net_sales", "Net sales", Money, true, ["net sales", "total"], "";
    "transaction_id", "Transaction ID", Text, true, ["transaction id"], "";
    "payment_id", "Payment ID", Text, false, ["payment id"], "";
    "category", "Category", Text, false, ["category"], "";
];

const STRIPE_BALANCE: &[TargetField] = fields![
    "id", "Balance transaction ID", Text, true, ["balance transaction id", "id"], "";
    "type", "Type", Text, true, ["reporting category", "type"], "Charge, refund, payout and so on.";
    "source", "Source ID", Text, false, ["source id", "charge id", "source"], "The charge, refund or payout this belongs to.";
    "gross", "Gross amount", Money, true, ["gross", "amount"], "";
    "fee", "Fee", Money, false, ["fee"], "";
    "net", "Net", Money, true, ["net"], "";
    "currency", "Currency", Text, false, ["currency"], "";
    "created", "Created", Date, true, ["created utc", "created", "created date utc"], "";
    "available_on", "Available on", Date, false, ["available on utc", "available on"], "";
    "payout_id", "Payout ID", Text, false, ["automatic payout id", "transfer", "payout id"], "";
    "payout_date", "Payout arrival", Date, false, ["automatic payout effective at utc", "transfer date utc", "automatic payout effective at"], "";
    "description", "Description", Text, false, ["description"], "";
    "card_brand", "Card brand", Text, false, ["card brand"], "";
];

const STRIPE_PAYOUTS: &[TargetField] = fields![
    "id", "Payout ID", Text, true, ["id", "payout id"], "";
    "amount", "Amount", Money, true, ["amount", "gross", "net"], "";
    "currency", "Currency", Text, false, ["currency"], "";
    "arrival_date", "Arrival date", Date, true, ["arrival date utc", "arrival date", "expected arrival date", "effective at utc", "date"], "";
    "created", "Created", Date, false, ["created utc", "created", "created date utc"], "";
    "status", "Status", Text, false, ["status"], "";
    "description", "Description", Text, false, ["description", "statement descriptor"], "";
];

const STRIPE_PAYMENTS: &[TargetField] = fields![
    "id", "Payment ID", Text, true, ["id"], "";
    "created", "Created", Date, true, ["created date utc", "created utc", "created"], "";
    "amount", "Amount", Money, true, ["amount"], "";
    "amount_refunded", "Amount refunded", Money, false, ["amount refunded"], "";
    "currency", "Currency", Text, false, ["currency"], "";
    "fee", "Fee", Money, false, ["fee"], "";
    "status", "Status", Text, true, ["status"], "";
    "description", "Description", Text, false, ["description"], "";
    "payout_id", "Payout ID", Text, false, ["transfer"], "";
    "customer", "Customer", Text, false, ["customer description", "customer name", "customer email"], "";
    "card_brand", "Card brand", Text, false, ["card brand"], "";
    "invoice_number", "Invoice number", Text, false, ["invoice number"], "";
];

const STRIPE_REFUNDS: &[TargetField] = fields![
    "id", "Refund ID", Text, true, ["id", "refund id"], "";
    "charge", "Charge ID", Text, false, ["charge", "charge id", "source"], "";
    "amount", "Amount", Money, true, ["amount"], "";
    "currency", "Currency", Text, false, ["currency"], "";
    "created", "Created", Date, true, ["created utc", "created date utc", "created"], "";
    "reason", "Reason", Text, false, ["reason"], "";
    "status", "Status", Text, false, ["status"], "";
];

const STRIPE_DISPUTES: &[TargetField] = fields![
    "id", "Dispute ID", Text, true, ["id", "dispute id"], "";
    "charge", "Charge ID", Text, false, ["charge", "charge id"], "";
    "amount", "Amount", Money, true, ["amount", "disputed amount"], "";
    "fee", "Dispute fee", Money, false, ["fee", "dispute fee"], "";
    "currency", "Currency", Text, false, ["currency"], "";
    "reason", "Reason", Text, false, ["reason", "dispute reason"], "";
    "status", "Status", Text, true, ["status", "dispute status"], "";
    "created", "Opened", Date, true, ["created utc", "created", "dispute date utc"], "";
    "due", "Evidence due", Date, false, ["evidence due by utc", "evidence due utc", "dispute evidence due utc", "evidence due by", "due by utc", "due by"], "";
    "invoice_number", "Invoice number", Text, false, ["invoice number", "invoice"], "";
];

const INVOICES: &[TargetField] = fields![
    "number", "Invoice number", Text, true, ["invoice number", "invoice no", "invoice", "number", "doc number", "num"], "";
    "customer", "Customer", Text, true, ["customer", "customer name", "client", "bill to"], "";
    "issued", "Issue date", Date, true, ["invoice date", "issue date", "issued", "issued on", "date"], "";
    "due", "Due date", Date, false, ["due date", "due", "due on"], "";
    "amount", "Total", Money, true, ["amount", "total", "invoice total", "total amount"], "";
    "tax", "Tax", Money, false, ["tax", "sales tax"], "";
    "status", "Status", Text, false, ["status"], "";
    "amount_paid", "Amount paid", Money, false, ["amount paid", "paid"], "";
    "currency", "Currency", Text, false, ["currency"], "";
    "notes", "Notes", Text, false, ["notes", "memo"], "";
];

const CUSTOMER_PAYMENTS: &[TargetField] = fields![
    "received", "Date received", Date, true, ["payment date", "date received", "received", "received on", "date"], "";
    "customer", "Customer", Text, true, ["customer", "customer name", "payer", "received from"], "";
    "amount", "Amount", Money, true, ["amount", "payment amount"], "";
    "method", "Method", Text, false, ["method", "payment method"], "";
    "reference", "Reference", Text, false, ["reference", "ref", "check number"], "";
    "invoice_number", "Invoice number", Text, false, ["invoice number", "invoice", "applied to"], "";
    "currency", "Currency", Text, false, ["currency"], "";
];

const VENDOR_BILLS: &[TargetField] = fields![
    "vendor", "Vendor", Text, true, ["vendor", "vendor name", "supplier", "payee"], "";
    "number", "Bill number", Text, false, ["bill number", "bill no", "invoice number", "invoice no", "number"], "";
    "issued", "Bill date", Date, true, ["bill date", "invoice date", "issue date", "issued", "date"], "";
    "received", "Date received", Date, false, ["received date", "received", "received on"], "";
    "due", "Due date", Date, false, ["due date", "due", "due on"], "";
    "amount", "Total", Money, true, ["amount", "total", "bill total", "amount due"], "";
    "tax", "Tax", Money, false, ["tax"], "";
    "surcharge", "Surcharges", Money, false, ["surcharge", "surcharges", "fuel surcharge"], "";
    "category", "Category", Text, false, ["category"], "";
    "status", "Status", Text, false, ["status"], "";
    "po_number", "Purchase order", Text, false, ["po number", "po", "purchase order"], "";
    "currency", "Currency", Text, false, ["currency"], "";
];

const VENDOR_BILL_LINES: &[TargetField] = fields![
    "vendor", "Vendor", Text, true, ["vendor", "vendor name", "supplier"], "";
    "number", "Bill number", Text, true, ["bill number", "bill no", "invoice number"], "";
    "line_no", "Line", Text, false, ["line", "line no", "line number"], "";
    "kind", "Line type", Text, false, ["kind", "line type", "type"], "";
    "description", "Description", Text, true, ["description", "item", "product"], "";
    "sku", "SKU", Text, false, ["sku", "item code"], "";
    "quantity", "Quantity", Micro, false, ["quantity", "qty"], "";
    "unit", "Unit", Text, false, ["unit", "uom"], "";
    "pack_size", "Pack size", Micro, false, ["pack size", "size"], "";
    "pack_unit", "Pack unit", Text, false, ["pack unit", "size unit"], "";
    "unit_price", "Unit price", Micro, false, ["unit price", "price", "rate"], "";
    "total", "Line total", Money, true, ["line total", "total", "amount"], "";
];

const VENDOR_CREDITS: &[TargetField] = fields![
    "vendor", "Vendor", Text, true, ["vendor", "vendor name", "supplier"], "";
    "number", "Credit number", Text, false, ["credit number", "credit memo", "credit no", "number"], "";
    "issued", "Credit date", Date, true, ["credit date", "issue date", "date"], "";
    "amount", "Amount", Money, true, ["amount", "credit amount", "total"], "";
    "reason", "Reason", Text, false, ["reason", "memo", "description"], "";
    "applied_bill", "Applied to bill", Text, false, ["applied to bill", "applied bill", "applied to"], "";
    "currency", "Currency", Text, false, ["currency"], "";
];

const PURCHASE_ORDERS: &[TargetField] = fields![
    "po_number", "Purchase order number", Text, true, ["po number", "po no", "po", "purchase order"], "";
    "vendor", "Vendor", Text, true, ["vendor", "vendor name", "supplier"], "";
    "ordered", "Order date", Date, true, ["order date", "ordered", "ordered on", "date"], "";
    "expected", "Expected date", Date, false, ["expected date", "expected", "expected on", "delivery date"], "";
    "line_no", "Line", Text, false, ["line", "line no"], "";
    "sku", "SKU", Text, false, ["sku", "item code"], "";
    "description", "Description", Text, true, ["description", "item", "product"], "";
    "quantity", "Quantity ordered", Micro, true, ["quantity ordered", "quantity", "qty", "ordered qty"], "";
    "unit", "Unit", Text, false, ["unit", "uom"], "";
    "pack_size", "Pack size", Micro, false, ["pack size"], "";
    "unit_price", "Unit price", Micro, false, ["unit price", "price"], "";
    "total", "Line total", Money, false, ["line total", "total", "amount"], "";
    "currency", "Currency", Text, false, ["currency"], "";
];

const RECEIVING: &[TargetField] = fields![
    "number", "Receipt number", Text, true, ["receipt number", "receiving number", "receipt no", "receipt", "grn"], "";
    "vendor", "Vendor", Text, true, ["vendor", "vendor name", "supplier"], "";
    "po_number", "Purchase order", Text, false, ["po number", "po", "purchase order"], "";
    "received", "Date received", Date, true, ["received date", "date received", "received on", "date"], "";
    "line_no", "Line", Text, false, ["line", "line no"], "";
    "sku", "SKU", Text, false, ["sku", "item code"], "";
    "description", "Description", Text, true, ["description", "item", "product"], "";
    "quantity", "Quantity received", Micro, true, ["quantity received", "qty received", "received quantity", "quantity", "qty"], "";
    "unit", "Unit", Text, false, ["unit", "uom"], "";
    "pack_size", "Pack size", Micro, false, ["pack size"], "";
];

const PRODUCTS: &[TargetField] = fields![
    "sku", "SKU", Text, false, ["sku", "item code"], "";
    "name", "Product name", Text, true, ["product name", "name", "product", "item"], "";
    "base_unit", "Base unit", Text, false, ["base unit", "unit", "uom"], "";
];

const INVENTORY: &[TargetField] = fields![
    "counted_on", "Count date", Date, true, ["count date", "counted on", "counted", "as of", "date"], "";
    "sku", "SKU", Text, false, ["sku", "item code"], "";
    "name", "Product name", Text, false, ["product name", "name", "product", "item"], "";
    "quantity", "Quantity on hand", Micro, true, ["quantity on hand", "on hand", "quantity", "qty", "stock"], "";
    "unit", "Unit", Text, false, ["unit", "uom"], "";
    "location", "Location", Text, false, ["location"], "";
];

const RECIPES: &[TargetField] = fields![
    "item", "Item sold", Text, false, ["item sold", "sold item", "menu item", "made item"], "The name or item code of what is sold.";
    "item_sku", "Item sold code", Text, false, ["item sold code", "item code", "item sku"], "";
    "ingredient", "Ingredient", Text, false, ["ingredient", "ingredient name"], "The name or item code of what goes into it.";
    "ingredient_sku", "Ingredient code", Text, false, ["ingredient code", "ingredient sku"], "";
    "quantity", "Quantity", Micro, true, ["quantity", "qty", "recipe quantity"], "";
    "unit", "Unit", Text, true, ["unit", "uom"], "";
    "makes", "Makes", Micro, false, ["makes", "yield", "servings"], "How many sold items the quantity makes; 1 when empty.";
];

/// A sales or batch export from a processor or till without its own importer.
const GENERIC: &[TargetField] = fields![
    "date", "Date", Date, true, ["date", "transaction date", "sale date", "batch date", "settle date", "business date"], "";
    "transaction_id", "Transaction ID", Text, false, ["transaction id", "txn id", "trans id", "receipt", "reference"], "One row per sale.";
    "batch_id", "Batch ID", Text, false, ["batch id", "batch number", "batch no", "batch"], "Rows with the same batch arrive as one deposit.";
    "gross", "Sales amount", Money, true, ["gross amount", "gross sales", "gross", "sales amount", "amount", "sales", "total"], "What customers paid.";
    "fee", "Fee", Money, false, ["fee", "fees", "discount fee", "processing fee"], "";
    "fixed_fee", "Per-item fee", Money, false, ["item fee", "per item fee", "fixed fee", "transaction fee"], "Added to the fee when the file lists it separately.";
    "net", "Net", Money, false, ["net", "net amount", "net deposit", "funded amount"], "";
    "tax", "Tax", Money, false, ["tax"], "";
    "tip", "Tip", Money, false, ["tip", "gratuity"], "";
    "payout_date", "Funding date", Date, false, ["funding date", "deposit date", "payout date"], "";
    "tender", "Tender", Text, false, ["tender", "tender type", "payment type"], "";
    "card_brand", "Card type", Text, false, ["card brand", "card type"], "";
    "location", "Location", Text, false, ["location", "terminal", "store"], "";
    "description", "Description", Text, false, ["description"], "";
    "currency", "Currency", Text, false, ["currency"], "";
];

/// The fields a source kind maps to. PDF kinds have none.
pub fn fields(kind: SourceKind) -> &'static [TargetField] {
    use SourceKind as K;
    match kind {
        K::BankCsv | K::CardCsv => BANK,
        K::SquareTransactions => SQUARE_TRANSACTIONS,
        K::SquareTransfers => SQUARE_TRANSFERS,
        K::SquareItems => SQUARE_ITEMS,
        K::StripeBalance => STRIPE_BALANCE,
        K::StripePayouts => STRIPE_PAYOUTS,
        K::StripePayments => STRIPE_PAYMENTS,
        K::StripeRefunds => STRIPE_REFUNDS,
        K::StripeDisputes => STRIPE_DISPUTES,
        K::Invoices => INVOICES,
        K::CustomerPayments => CUSTOMER_PAYMENTS,
        K::VendorBills => VENDOR_BILLS,
        K::VendorBillLines => VENDOR_BILL_LINES,
        K::VendorCredits => VENDOR_CREDITS,
        K::PurchaseOrders => PURCHASE_ORDERS,
        K::Receiving => RECEIVING,
        K::Products => PRODUCTS,
        K::Inventory => INVENTORY,
        K::Recipes => RECIPES,
        K::Generic | K::Unknown => GENERIC,
        K::PdfInvoice | K::PdfStatement | K::PdfContract => &[],
    }
}

/// Header groups that identify a kind. Each group is a set of alternatives; a file matches
/// the signature when every group has one of its headers.
pub fn signature(kind: SourceKind) -> &'static [&'static [&'static str]] {
    use SourceKind as K;
    match kind {
        K::SquareTransactions => &[
            &["transaction id"],
            &["total collected", "net total"],
            &["gross sales"],
            &["card", "card brand", "cash", "time zone"],
        ],
        K::SquareItems => &[&["item"], &["qty"], &["transaction id"], &["net sales"]],
        K::SquareTransfers => &[
            &["deposit id", "transfer id"],
            &["deposit date", "transfer date"],
            &["deposited", "net deposit", "amount"],
        ],
        K::StripeBalance => &[
            &["balance transaction id", "id"],
            &["net"],
            &["fee"],
            &["reporting category", "type"],
            &["created utc", "created"],
        ],
        K::StripePayments => &[
            &["id"],
            &["amount refunded"],
            &["status"],
            &["created date utc", "created utc", "created"],
            &["captured", "seller message", "converted amount", "fee"],
        ],
        K::StripePayouts => {
            &[&["id", "payout id"], &["arrival date utc", "arrival date"], &["amount"], &["status"]]
        }
        K::StripeRefunds => &[
            &["id", "refund id"],
            &["charge", "charge id"],
            &["amount"],
            &["created utc", "created date utc", "created"],
            &["reason"],
        ],
        K::StripeDisputes => &[
            &["id", "dispute id"],
            &[
                "evidence due by utc",
                "evidence due utc",
                "dispute evidence due utc",
                "evidence due by",
                "due by utc",
                "due by",
            ],
            &["status", "dispute status"],
        ],
        K::Invoices => &[
            &["invoice number", "invoice no", "invoice"],
            &["customer", "customer name", "client"],
            &["amount", "total", "invoice total"],
        ],
        K::CustomerPayments => &[
            &["payment date", "date received", "received on", "received"],
            &["customer", "customer name", "payer", "received from"],
            &["amount", "payment amount"],
        ],
        K::VendorBills => &[
            &["vendor", "vendor name", "supplier"],
            &["bill date", "invoice date", "due date"],
            &["amount", "total", "bill total", "amount due"],
        ],
        K::VendorBillLines => &[
            &["vendor", "vendor name", "supplier"],
            &["bill number", "bill no"],
            &["description", "item"],
            &["line total", "total"],
            &["quantity", "qty"],
        ],
        K::VendorCredits => &[
            &["vendor", "vendor name", "supplier"],
            &["credit number", "credit memo", "credit no", "credit date"],
            &["amount", "credit amount"],
        ],
        K::PurchaseOrders => &[
            &["po number", "po", "purchase order"],
            &["order date", "ordered", "ordered on"],
            &["description", "item"],
            &["quantity ordered", "quantity", "qty"],
        ],
        K::Receiving => &[
            &["receipt number", "receiving number", "receipt no", "grn", "receipt"],
            &["vendor", "supplier"],
            &["quantity received", "qty received", "received quantity", "quantity"],
        ],
        K::Products => &[&["sku"], &["product name", "name"], &["base unit", "unit"]],
        K::Inventory => &[
            &["count date", "counted on", "counted", "as of"],
            &["quantity on hand", "on hand", "quantity", "qty", "stock"],
        ],
        K::Recipes => &[
            &["item sold", "sold item", "menu item", "made item", "item sold code", "item sku"],
            &["ingredient", "ingredient name", "ingredient code", "ingredient sku"],
            &["quantity", "qty", "recipe quantity"],
        ],
        K::BankCsv => &[
            &[
                "date",
                "posted date",
                "posting date",
                "post date",
                "transaction date",
                "buchungstag",
                "booking date",
                "datum",
            ],
            &[
                "description",
                "transaction description",
                "details",
                "memo",
                "payee",
                "buchungstext",
                "verwendungszweck",
                "beschreibung",
            ],
            &["amount", "debit", "withdrawal", "betrag", "money out", "withdrawals"],
        ],
        K::CardCsv => &[
            &["transaction date", "trans date", "date"],
            &["post date", "posted date", "posting date", "card number", "card no"],
            &["description", "merchant"],
            &["amount", "debit", "charge"],
        ],
        K::Generic => &[
            &["batch number", "batch no", "batch id", "batch date", "settle date", "batch"],
            &["gross", "gross amount", "gross sales", "sales amount", "sales", "amount"],
        ],
        K::PdfInvoice | K::PdfStatement | K::PdfContract | K::Unknown => &[],
    }
}

pub const CSV_KINDS: &[SourceKind] = &[
    SourceKind::SquareTransactions,
    SourceKind::SquareItems,
    SourceKind::SquareTransfers,
    SourceKind::StripeBalance,
    SourceKind::StripePayments,
    SourceKind::StripePayouts,
    SourceKind::StripeRefunds,
    SourceKind::StripeDisputes,
    SourceKind::VendorBillLines,
    SourceKind::VendorCredits,
    SourceKind::PurchaseOrders,
    SourceKind::Receiving,
    SourceKind::VendorBills,
    SourceKind::CustomerPayments,
    SourceKind::Invoices,
    SourceKind::Inventory,
    SourceKind::Products,
    SourceKind::Recipes,
    SourceKind::Generic,
    SourceKind::CardCsv,
    SourceKind::BankCsv,
];

/// The wire and database name of a kind.
pub fn kind_name(kind: SourceKind) -> String {
    serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

pub fn kind_from_name(name: &str) -> SourceKind {
    serde_json::from_value(serde_json::Value::String(name.to_string()))
        .unwrap_or(SourceKind::Unknown)
}
