-- DepositTrail schema, version 1. See docs/SCHEMA.md.
-- Conventions: money is INTEGER minor units (*_minor) with a currency; dates are 'YYYY-MM-DD';
-- timestamps are RFC 3339; rates are parts per million (*_ppm); sub-cent unit prices and
-- quantities are millionths (*_micro). Ids are never reused (AUTOINCREMENT).

CREATE TABLE businesses (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    timezone TEXT NOT NULL,
    as_of_date TEXT CHECK (as_of_date IS NULL OR as_of_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    is_sample INTEGER NOT NULL DEFAULT 0 CHECK (is_sample IN (0,1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE locations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    external_ref TEXT,
    UNIQUE (business_id, name)
) STRICT;

CREATE TABLE accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    location_id INTEGER REFERENCES locations(id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('checking','savings','credit_card','processor','cash','loan')),
    name TEXT NOT NULL,
    institution TEXT,
    last4 TEXT CHECK (last4 IS NULL OR length(last4) <= 4),
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1)),
    UNIQUE (business_id, name)
) STRICT;

CREATE TABLE categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    key TEXT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('expense','income','transfer')),
    colour_key TEXT NOT NULL,
    custom_colour TEXT CHECK (custom_colour IS NULL OR custom_colour GLOB '#[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]'),
    is_custom INTEGER NOT NULL DEFAULT 0 CHECK (is_custom IN (0,1)),
    sort_order INTEGER NOT NULL DEFAULT 100,
    UNIQUE (business_id, name)
) STRICT;
CREATE UNIQUE INDEX ix_categories_business_id_key ON categories (business_id, key) WHERE key IS NOT NULL;

CREATE TABLE processors (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    name TEXT NOT NULL,
    account_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    payout_lag_days INTEGER,
    UNIQUE (business_id, key)
) STRICT;

-- Imported originals. stored_path is relative to the data directory.
CREATE TABLE source_files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
    media_type TEXT NOT NULL,
    detected_source TEXT,
    encoding TEXT,
    delimiter TEXT,
    page_count INTEGER,
    stored_path TEXT,
    imported_at TEXT NOT NULL,
    UNIQUE (business_id, sha256)
) STRICT;

CREATE TABLE import_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    source_kind TEXT NOT NULL,
    header_signature TEXT,
    mapping_json TEXT NOT NULL CHECK (mapping_json IS NULL OR json_valid(mapping_json)),
    options_json TEXT NOT NULL DEFAULT '{}' CHECK (options_json IS NULL OR json_valid(options_json)),
    builtin INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0,1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_import_templates_business_id_source_kind ON import_templates (business_id, source_kind);
CREATE INDEX ix_import_templates_header_signature ON import_templates (header_signature);

CREATE TABLE import_batches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    source_file_id INTEGER NOT NULL REFERENCES source_files(id) ON DELETE CASCADE,
    template_id INTEGER REFERENCES import_templates(id) ON DELETE SET NULL,
    source_kind TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('preview','committed','undone','failed')),
    account_id INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
    processor_id INTEGER REFERENCES processors(id) ON DELETE SET NULL,
    rows_total INTEGER NOT NULL DEFAULT 0,
    accepted INTEGER NOT NULL DEFAULT 0,
    rejected INTEGER NOT NULL DEFAULT 0,
    needs_review INTEGER NOT NULL DEFAULT 0,
    duplicate INTEGER NOT NULL DEFAULT 0,
    mapping_json TEXT CHECK (mapping_json IS NULL OR json_valid(mapping_json)),
    options_json TEXT CHECK (options_json IS NULL OR json_valid(options_json)),
    created_at TEXT NOT NULL,
    committed_at TEXT,
    undone_at TEXT
) STRICT;
CREATE INDEX ix_import_batches_business_id_id ON import_batches (business_id, id);
CREATE INDEX ix_import_batches_source_file_id ON import_batches (source_file_id);

-- Original text of every row, never rewritten. Deleting a batch's rows undoes the import.
CREATE TABLE source_rows (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    source_file_id INTEGER NOT NULL REFERENCES source_files(id) ON DELETE CASCADE,
    import_batch_id INTEGER NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
    row_number INTEGER NOT NULL CHECK (row_number >= 1),
    sheet TEXT,
    page INTEGER,
    region_json TEXT CHECK (region_json IS NULL OR json_valid(region_json)),
    raw_json TEXT NOT NULL CHECK (raw_json IS NULL OR json_valid(raw_json)),
    row_hash TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('accepted','rejected','needs_review','duplicate','skipped')),
    reason_code TEXT,
    reason TEXT
) STRICT;
CREATE INDEX ix_source_rows_import_batch_id_outcome_row_number ON source_rows (import_batch_id, outcome, row_number);
CREATE INDEX ix_source_rows_source_file_id_row_number ON source_rows (source_file_id, row_number);
CREATE INDEX ix_source_rows_business_id_row_hash ON source_rows (business_id, row_hash);

CREATE TABLE pdf_fields (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    source_file_id INTEGER NOT NULL REFERENCES source_files(id) ON DELETE CASCADE,
    source_row_id INTEGER REFERENCES source_rows(id) ON DELETE SET NULL,
    page INTEGER NOT NULL,
    field TEXT NOT NULL,
    raw_text TEXT NOT NULL,
    value_json TEXT CHECK (value_json IS NULL OR json_valid(value_json)),
    region_json TEXT CHECK (region_json IS NULL OR json_valid(region_json)),
    confidence_ppm INTEGER NOT NULL CHECK (confidence_ppm BETWEEN 0 AND 1000000),
    method TEXT NOT NULL CHECK (method IN ('text','ocr')),
    status TEXT NOT NULL DEFAULT 'unconfirmed' CHECK (status IN ('unconfirmed','confirmed','corrected','rejected')),
    confirmed_at TEXT,
    target_kind TEXT,
    target_id INTEGER,
    affects TEXT
) STRICT;
CREATE INDEX ix_pdf_fields_source_file_id_page ON pdf_fields (source_file_id, page);
CREATE INDEX ix_pdf_fields_business_id_status ON pdf_fields (business_id, status);
CREATE INDEX ix_pdf_fields_target_kind_target_id ON pdf_fields (target_kind, target_id);

CREATE TABLE customers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    email TEXT,
    phone TEXT,
    notes TEXT,
    UNIQUE (business_id, normalized_name)
) STRICT;

CREATE TABLE customer_aliases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    customer_id INTEGER NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    normalized_alias TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('user','learned','import')),
    match_rule_id INTEGER REFERENCES match_rules(id) ON DELETE SET NULL,
    UNIQUE (business_id, normalized_alias)
) STRICT;
CREATE INDEX ix_customer_aliases_customer_id ON customer_aliases (customer_id);

CREATE TABLE vendors (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    terms_days INTEGER,
    notes TEXT,
    UNIQUE (business_id, normalized_name)
) STRICT;

CREATE TABLE vendor_aliases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    vendor_id INTEGER NOT NULL REFERENCES vendors(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    normalized_alias TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('user','learned','import')),
    match_rule_id INTEGER REFERENCES match_rules(id) ON DELETE SET NULL,
    UNIQUE (business_id, normalized_alias)
) STRICT;
CREATE INDEX ix_vendor_aliases_vendor_id ON vendor_aliases (vendor_id);

CREATE TABLE products (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    sku TEXT,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    base_unit TEXT,
    source_row_id INTEGER REFERENCES source_rows(id) ON DELETE SET NULL
) STRICT;
CREATE INDEX ix_products_business_id_sku ON products (business_id, sku);
CREATE INDEX ix_products_business_id_normalized_name ON products (business_id, normalized_name);

-- total = gross - discount + tax + tip
CREATE TABLE sales (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    location_id INTEGER REFERENCES locations(id) ON DELETE SET NULL,
    processor_id INTEGER REFERENCES processors(id) ON DELETE SET NULL,
    customer_id INTEGER REFERENCES customers(id) ON DELETE SET NULL,
    external_id TEXT NOT NULL,
    sold_at TEXT NOT NULL,
    sold_date TEXT NOT NULL CHECK (sold_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    gross_minor INTEGER NOT NULL,
    discount_minor INTEGER NOT NULL DEFAULT 0,
    tax_minor INTEGER NOT NULL DEFAULT 0,
    tip_minor INTEGER NOT NULL DEFAULT 0,
    total_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    tender TEXT NOT NULL CHECK (tender IN ('card','cash','ach','check','other')),
    card_brand TEXT,
    channel TEXT,
    status TEXT NOT NULL DEFAULT 'completed' CHECK (status IN ('completed','refunded','partially_refunded','voided')),
    order_ref TEXT,
    payout_external_id TEXT,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, processor_id, external_id)
) STRICT;
CREATE INDEX ix_sales_business_id_sold_date_id ON sales (business_id, sold_date, id);
CREATE INDEX ix_sales_processor_id_sold_date ON sales (processor_id, sold_date);
CREATE INDEX ix_sales_customer_id ON sales (customer_id);
CREATE INDEX ix_sales_business_id_payout_external_id ON sales (business_id, payout_external_id);
CREATE INDEX ix_sales_source_row_id ON sales (source_row_id);

CREATE TABLE sale_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    description TEXT NOT NULL,
    quantity_micro INTEGER NOT NULL,
    unit_price_minor INTEGER,
    total_minor INTEGER NOT NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_sale_items_sale_id ON sale_items (sale_id);
CREATE INDEX ix_sale_items_product_id ON sale_items (product_id);
CREATE INDEX ix_sale_items_source_row_id ON sale_items (source_row_id);

CREATE TABLE payouts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    processor_id INTEGER NOT NULL REFERENCES processors(id) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    created_on TEXT NOT NULL CHECK (created_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    arrival_on TEXT CHECK (arrival_on IS NULL OR arrival_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    status TEXT NOT NULL CHECK (status IN ('pending','in_transit','paid','failed','canceled')),
    bank_reference TEXT,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, processor_id, external_id)
) STRICT;
CREATE INDEX ix_payouts_business_id_created_on_id ON payouts (business_id, created_on, id);
CREATE INDEX ix_payouts_business_id_status ON payouts (business_id, status);
CREATE INDEX ix_payouts_source_row_id ON payouts (source_row_id);

-- net = gross - fee
CREATE TABLE processor_balance_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    processor_id INTEGER NOT NULL REFERENCES processors(id) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    entry_type TEXT NOT NULL CHECK (entry_type IN ('charge','refund','fee','adjustment','payout','dispute','dispute_reversal','reserve','transfer','other')),
    occurred_at TEXT NOT NULL,
    occurred_date TEXT NOT NULL CHECK (occurred_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    gross_minor INTEGER NOT NULL,
    fee_minor INTEGER NOT NULL DEFAULT 0,
    net_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    sale_id INTEGER REFERENCES sales(id) ON DELETE SET NULL,
    payout_id INTEGER REFERENCES payouts(id) ON DELETE SET NULL,
    payout_external_id TEXT,
    description TEXT,
    card_brand TEXT,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, processor_id, external_id, entry_type)
) STRICT;
CREATE INDEX ix_processor_balance_entries_business_id_occurred_date_id ON processor_balance_entries (business_id, occurred_date, id);
CREATE INDEX ix_processor_balance_entries_payout_id ON processor_balance_entries (payout_id);
CREATE INDEX ix_processor_balance_entries_sale_id ON processor_balance_entries (sale_id);
CREATE INDEX ix_processor_balance_entries_business_id_payout_external_id ON processor_balance_entries (business_id, payout_external_id);
CREATE INDEX ix_processor_balance_entries_source_row_id ON processor_balance_entries (source_row_id);

-- amount is positive when it is a cost to the business, negative when returned.
CREATE TABLE processor_fees (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    processor_id INTEGER NOT NULL REFERENCES processors(id) ON DELETE CASCADE,
    balance_entry_id INTEGER REFERENCES processor_balance_entries(id) ON DELETE SET NULL,
    sale_id INTEGER REFERENCES sales(id) ON DELETE SET NULL,
    payout_id INTEGER REFERENCES payouts(id) ON DELETE SET NULL,
    fee_kind TEXT NOT NULL CHECK (fee_kind IN ('transaction_percent','transaction_fixed','transaction','monthly','dispute','adjustment','instant_payout','refund_fee_returned','other')),
    original_name TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    basis_minor INTEGER,
    charged_on TEXT NOT NULL CHECK (charged_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_processor_fees_business_id_processor_id_charged_on ON processor_fees (business_id, processor_id, charged_on);
CREATE INDEX ix_processor_fees_business_id_original_name_charged_on ON processor_fees (business_id, original_name, charged_on);
CREATE INDEX ix_processor_fees_payout_id ON processor_fees (payout_id);
CREATE INDEX ix_processor_fees_sale_id ON processor_fees (sale_id);
CREATE INDEX ix_processor_fees_source_row_id ON processor_fees (source_row_id);

-- Signed contributions; they should sum to payouts.amount_minor.
CREATE TABLE payout_components (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    payout_id INTEGER NOT NULL REFERENCES payouts(id) ON DELETE CASCADE,
    balance_entry_id INTEGER REFERENCES processor_balance_entries(id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('sale','tip','tax','refund','fee','chargeback','adjustment','reserve','other')),
    amount_minor INTEGER NOT NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_payout_components_payout_id ON payout_components (payout_id);
CREATE INDEX ix_payout_components_balance_entry_id ON payout_components (balance_entry_id);
CREATE INDEX ix_payout_components_source_row_id ON payout_components (source_row_id);

CREATE TABLE refunds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    sale_id INTEGER REFERENCES sales(id) ON DELETE SET NULL,
    processor_id INTEGER REFERENCES processors(id) ON DELETE SET NULL,
    payout_id INTEGER REFERENCES payouts(id) ON DELETE SET NULL,
    external_id TEXT NOT NULL,
    refunded_at TEXT NOT NULL,
    refunded_date TEXT NOT NULL CHECK (refunded_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL CHECK (amount_minor >= 0),
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    reason TEXT,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, processor_id, external_id)
) STRICT;
CREATE INDEX ix_refunds_business_id_refunded_date ON refunds (business_id, refunded_date);
CREATE INDEX ix_refunds_sale_id ON refunds (sale_id);
CREATE INDEX ix_refunds_payout_id ON refunds (payout_id);
CREATE INDEX ix_refunds_source_row_id ON refunds (source_row_id);

CREATE TABLE chargebacks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    processor_id INTEGER REFERENCES processors(id) ON DELETE SET NULL,
    sale_id INTEGER REFERENCES sales(id) ON DELETE SET NULL,
    invoice_id INTEGER REFERENCES customer_invoices(id) ON DELETE SET NULL,
    payout_id INTEGER REFERENCES payouts(id) ON DELETE SET NULL,
    external_id TEXT NOT NULL,
    opened_on TEXT NOT NULL CHECK (opened_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_on TEXT CHECK (due_on IS NULL OR due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    fee_minor INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    reason TEXT,
    status TEXT NOT NULL CHECK (status IN ('needs_response','under_review','won','lost','unknown')),
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, processor_id, external_id)
) STRICT;
CREATE INDEX ix_chargebacks_business_id_status_due_on ON chargebacks (business_id, status, due_on);
CREATE INDEX ix_chargebacks_sale_id ON chargebacks (sale_id);
CREATE INDEX ix_chargebacks_source_row_id ON chargebacks (source_row_id);

CREATE TABLE chargeback_evidence (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    chargeback_id INTEGER NOT NULL REFERENCES chargebacks(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('order','invoice','receipt','delivery_proof','customer_message','payment_record','processor_notice','other')),
    title TEXT NOT NULL,
    record_kind TEXT,
    record_id INTEGER,
    source_file_id INTEGER REFERENCES source_files(id) ON DELETE SET NULL,
    note TEXT,
    attached_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_chargeback_evidence_chargeback_id_kind ON chargeback_evidence (chargeback_id, kind);

CREATE TABLE customer_invoices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    customer_id INTEGER NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    number TEXT NOT NULL,
    issued_on TEXT NOT NULL CHECK (issued_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_on TEXT CHECK (due_on IS NULL OR due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    tax_minor INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','partial','paid','disputed','void')),
    notes TEXT,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, customer_id, number)
) STRICT;
CREATE INDEX ix_customer_invoices_business_id_status_due_on ON customer_invoices (business_id, status, due_on);
CREATE INDEX ix_customer_invoices_customer_id_issued_on ON customer_invoices (customer_id, issued_on);
CREATE INDEX ix_customer_invoices_business_id_number ON customer_invoices (business_id, number);
CREATE INDEX ix_customer_invoices_source_row_id ON customer_invoices (source_row_id);

-- amount is signed: positive is money in.
CREATE TABLE bank_transactions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    posted_on TEXT NOT NULL CHECK (posted_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    posted_at TEXT,
    amount_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    description_raw TEXT NOT NULL,
    counterparty_raw TEXT,
    counterparty_norm TEXT,
    reference TEXT,
    check_number TEXT,
    txn_type TEXT,
    balance_after_minor INTEGER,
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    category_source TEXT NOT NULL DEFAULT 'none' CHECK (category_source IN ('none','rule','user','import')),
    vendor_id INTEGER REFERENCES vendors(id) ON DELETE SET NULL,
    customer_id INTEGER REFERENCES customers(id) ON DELETE SET NULL,
    dedupe_key TEXT NOT NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, account_id, dedupe_key)
) STRICT;
CREATE INDEX ix_bank_transactions_business_id_posted_on_id ON bank_transactions (business_id, posted_on, id);
CREATE INDEX ix_bank_transactions_business_id_amount_minor ON bank_transactions (business_id, amount_minor);
CREATE INDEX ix_bank_transactions_account_id_posted_on ON bank_transactions (account_id, posted_on);
CREATE INDEX ix_bank_transactions_business_id_category_id_posted_on ON bank_transactions (business_id, category_id, posted_on);
CREATE INDEX ix_bank_transactions_business_id_counterparty_norm_posted_on ON bank_transactions (business_id, counterparty_norm, posted_on);
CREATE INDEX ix_bank_transactions_vendor_id ON bank_transactions (vendor_id);
CREATE INDEX ix_bank_transactions_customer_id ON bank_transactions (customer_id);
CREATE INDEX ix_bank_transactions_source_row_id ON bank_transactions (source_row_id);

-- End-of-day balance as stated by an imported file.
CREATE TABLE account_balances (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    as_of_date TEXT NOT NULL CHECK (as_of_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    balance_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (account_id, as_of_date)
) STRICT;
CREATE INDEX ix_account_balances_source_row_id ON account_balances (source_row_id);

CREATE TABLE customer_payments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    customer_id INTEGER REFERENCES customers(id) ON DELETE SET NULL,
    received_on TEXT NOT NULL CHECK (received_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    method TEXT,
    reference TEXT,
    payer_name_raw TEXT,
    processor_id INTEGER REFERENCES processors(id) ON DELETE SET NULL,
    bank_transaction_id INTEGER REFERENCES bank_transactions(id) ON DELETE SET NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_customer_payments_business_id_received_on ON customer_payments (business_id, received_on);
CREATE INDEX ix_customer_payments_customer_id_received_on ON customer_payments (customer_id, received_on);
CREATE INDEX ix_customer_payments_bank_transaction_id ON customer_payments (bank_transaction_id);
CREATE INDEX ix_customer_payments_source_row_id ON customer_payments (source_row_id);

CREATE TABLE invoice_allocations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    invoice_id INTEGER NOT NULL REFERENCES customer_invoices(id) ON DELETE CASCADE,
    payment_id INTEGER REFERENCES customer_payments(id) ON DELETE CASCADE,
    bank_transaction_id INTEGER REFERENCES bank_transactions(id) ON DELETE CASCADE,
    match_group_id INTEGER REFERENCES match_groups(id) ON DELETE CASCADE,
    amount_minor INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    CHECK (payment_id IS NOT NULL OR bank_transaction_id IS NOT NULL)
) STRICT;
CREATE INDEX ix_invoice_allocations_invoice_id ON invoice_allocations (invoice_id);
CREATE INDEX ix_invoice_allocations_payment_id ON invoice_allocations (payment_id);
CREATE INDEX ix_invoice_allocations_bank_transaction_id ON invoice_allocations (bank_transaction_id);
CREATE INDEX ix_invoice_allocations_match_group_id ON invoice_allocations (match_group_id);

CREATE TABLE purchase_orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    vendor_id INTEGER NOT NULL REFERENCES vendors(id) ON DELETE CASCADE,
    number TEXT NOT NULL,
    ordered_on TEXT NOT NULL CHECK (ordered_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    expected_on TEXT CHECK (expected_on IS NULL OR expected_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    total_minor INTEGER,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, vendor_id, number)
) STRICT;
CREATE INDEX ix_purchase_orders_source_row_id ON purchase_orders (source_row_id);

CREATE TABLE purchase_order_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    po_id INTEGER NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
    line_no INTEGER NOT NULL,
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    sku TEXT,
    description TEXT NOT NULL,
    quantity_micro INTEGER NOT NULL,
    unit TEXT,
    pack_size_micro INTEGER,
    unit_price_micro INTEGER,
    total_minor INTEGER,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (po_id, line_no)
) STRICT;
CREATE INDEX ix_purchase_order_lines_source_row_id ON purchase_order_lines (source_row_id);

-- Deliberately not unique on number: duplicates must be importable to be detected.
CREATE TABLE vendor_bills (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    vendor_id INTEGER NOT NULL REFERENCES vendors(id) ON DELETE CASCADE,
    number TEXT,
    number_norm TEXT,
    issued_on TEXT NOT NULL CHECK (issued_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    received_on TEXT CHECK (received_on IS NULL OR received_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due_on TEXT CHECK (due_on IS NULL OR due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    tax_minor INTEGER NOT NULL DEFAULT 0,
    surcharge_minor INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'received' CHECK (status IN ('received','approved','scheduled','partial','paid','void','disputed')),
    approved_at TEXT,
    po_id INTEGER REFERENCES purchase_orders(id) ON DELETE SET NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_vendor_bills_business_id_status_due_on ON vendor_bills (business_id, status, due_on);
CREATE INDEX ix_vendor_bills_vendor_id_issued_on ON vendor_bills (vendor_id, issued_on);
CREATE INDEX ix_vendor_bills_business_id_number_norm ON vendor_bills (business_id, number_norm);
CREATE INDEX ix_vendor_bills_business_id_amount_minor ON vendor_bills (business_id, amount_minor);
CREATE INDEX ix_vendor_bills_po_id ON vendor_bills (po_id);
CREATE INDEX ix_vendor_bills_source_row_id ON vendor_bills (source_row_id);

CREATE TABLE vendor_bill_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    bill_id INTEGER NOT NULL REFERENCES vendor_bills(id) ON DELETE CASCADE,
    line_no INTEGER NOT NULL,
    kind TEXT NOT NULL DEFAULT 'item' CHECK (kind IN ('item','tax','delivery','fuel_surcharge','surcharge','discount','other')),
    description TEXT NOT NULL,
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    sku TEXT,
    quantity_micro INTEGER,
    unit TEXT,
    pack_size_micro INTEGER,
    pack_unit TEXT,
    unit_price_micro INTEGER,
    total_minor INTEGER NOT NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (bill_id, line_no)
) STRICT;
CREATE INDEX ix_vendor_bill_lines_product_id ON vendor_bill_lines (product_id);
CREATE INDEX ix_vendor_bill_lines_source_row_id ON vendor_bill_lines (source_row_id);

CREATE TABLE vendor_bill_payments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    bill_id INTEGER NOT NULL REFERENCES vendor_bills(id) ON DELETE CASCADE,
    bank_transaction_id INTEGER NOT NULL REFERENCES bank_transactions(id) ON DELETE CASCADE,
    paid_on TEXT NOT NULL CHECK (paid_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    match_group_id INTEGER REFERENCES match_groups(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_vendor_bill_payments_bill_id ON vendor_bill_payments (bill_id);
CREATE INDEX ix_vendor_bill_payments_bank_transaction_id ON vendor_bill_payments (bank_transaction_id);
CREATE INDEX ix_vendor_bill_payments_match_group_id ON vendor_bill_payments (match_group_id);

CREATE TABLE vendor_credits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    vendor_id INTEGER NOT NULL REFERENCES vendors(id) ON DELETE CASCADE,
    number TEXT,
    issued_on TEXT NOT NULL CHECK (issued_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL CHECK (amount_minor >= 0),
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    reason TEXT,
    applied_bill_id INTEGER REFERENCES vendor_bills(id) ON DELETE SET NULL,
    applied_minor INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','partial','applied')),
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_vendor_credits_vendor_id_issued_on ON vendor_credits (vendor_id, issued_on);
CREATE INDEX ix_vendor_credits_business_id_status ON vendor_credits (business_id, status);
CREATE INDEX ix_vendor_credits_source_row_id ON vendor_credits (source_row_id);

CREATE TABLE receiving_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    vendor_id INTEGER NOT NULL REFERENCES vendors(id) ON DELETE CASCADE,
    po_id INTEGER REFERENCES purchase_orders(id) ON DELETE SET NULL,
    number TEXT NOT NULL,
    received_on TEXT NOT NULL CHECK (received_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, vendor_id, number)
) STRICT;
CREATE INDEX ix_receiving_records_po_id ON receiving_records (po_id);
CREATE INDEX ix_receiving_records_source_row_id ON receiving_records (source_row_id);

CREATE TABLE receiving_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    receiving_id INTEGER NOT NULL REFERENCES receiving_records(id) ON DELETE CASCADE,
    line_no INTEGER NOT NULL,
    po_line_id INTEGER REFERENCES purchase_order_lines(id) ON DELETE SET NULL,
    product_id INTEGER REFERENCES products(id) ON DELETE SET NULL,
    sku TEXT,
    description TEXT NOT NULL,
    quantity_micro INTEGER NOT NULL,
    unit TEXT,
    pack_size_micro INTEGER,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (receiving_id, line_no)
) STRICT;
CREATE INDEX ix_receiving_lines_po_line_id ON receiving_lines (po_line_id);
CREATE INDEX ix_receiving_lines_source_row_id ON receiving_lines (source_row_id);

-- Cost per base unit, so pack-size changes are comparable.
CREATE TABLE product_cost_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    vendor_id INTEGER REFERENCES vendors(id) ON DELETE SET NULL,
    bill_line_id INTEGER REFERENCES vendor_bill_lines(id) ON DELETE CASCADE,
    effective_on TEXT NOT NULL CHECK (effective_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    unit_cost_micro INTEGER NOT NULL,
    base_unit TEXT NOT NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_product_cost_history_product_id_effective_on ON product_cost_history (product_id, effective_on);
CREATE INDEX ix_product_cost_history_bill_line_id ON product_cost_history (bill_line_id);
CREATE INDEX ix_product_cost_history_source_row_id ON product_cost_history (source_row_id);

CREATE TABLE inventory_snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    location_id INTEGER REFERENCES locations(id) ON DELETE SET NULL,
    counted_on TEXT NOT NULL CHECK (counted_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    quantity_micro INTEGER NOT NULL,
    unit TEXT,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX ix_inventory_snapshots_product_id_counted_on ON inventory_snapshots (product_id, counted_on);
CREATE INDEX ix_inventory_snapshots_source_row_id ON inventory_snapshots (source_row_id);

CREATE TABLE match_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('payer_alias','vendor_alias','payout_reference','description_link','amount_tolerance','auto_confirm')),
    criteria_json TEXT NOT NULL CHECK (criteria_json IS NULL OR json_valid(criteria_json)),
    action_json TEXT NOT NULL CHECK (action_json IS NULL OR json_valid(action_json)),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    learned_from_decision_id INTEGER REFERENCES approval_decisions(id) ON DELETE SET NULL,
    times_applied INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_match_rules_business_id_enabled_kind ON match_rules (business_id, enabled, kind);

-- Many-to-many links. proposal_key is a stable hash of kind + members so reruns are idempotent.
CREATE TABLE match_groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('payout_deposit','sale_payout','invoice_payment','bill_payment','refund','chargeback','transfer')),
    status TEXT NOT NULL CHECK (status IN ('proposed','auto_confirmed','approved','rejected','superseded')),
    confidence_ppm INTEGER NOT NULL CHECK (confidence_ppm BETWEEN 0 AND 1000000),
    rank INTEGER NOT NULL DEFAULT 1,
    method TEXT NOT NULL,
    reasons_json TEXT NOT NULL DEFAULT '[]' CHECK (reasons_json IS NULL OR json_valid(reasons_json)),
    difference_minor INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    anchor_kind TEXT NOT NULL,
    anchor_id INTEGER NOT NULL,
    match_rule_id INTEGER REFERENCES match_rules(id) ON DELETE SET NULL,
    proposal_key TEXT NOT NULL,
    created_at TEXT NOT NULL,
    decided_at TEXT,
    UNIQUE (business_id, proposal_key)
) STRICT;
CREATE INDEX ix_match_groups_business_id_status_kind ON match_groups (business_id, status, kind);
CREATE INDEX ix_match_groups_anchor_kind_anchor_id ON match_groups (anchor_kind, anchor_id);

CREATE TABLE match_members (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    match_group_id INTEGER NOT NULL REFERENCES match_groups(id) ON DELETE CASCADE,
    record_kind TEXT NOT NULL,
    record_id INTEGER NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('target','source','component')),
    amount_minor INTEGER NOT NULL,
    UNIQUE (match_group_id, record_kind, record_id, role)
) STRICT;
CREATE INDEX ix_match_members_record_kind_record_id ON match_members (record_kind, record_id);

-- fingerprint keeps owner state (status, note) across regeneration.
CREATE TABLE exception_cases (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    summary TEXT NOT NULL,
    severity TEXT NOT NULL CHECK (severity IN ('urgent','soon','watch')),
    priority_score INTEGER NOT NULL DEFAULT 0,
    priority_inputs_json TEXT NOT NULL DEFAULT '{}' CHECK (priority_inputs_json IS NULL OR json_valid(priority_inputs_json)),
    cash_impact_minor INTEGER,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    due_on TEXT CHECK (due_on IS NULL OR due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','snoozed','dismissed','resolved')),
    note TEXT,
    snooze_until TEXT CHECK (snooze_until IS NULL OR snooze_until GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    fingerprint TEXT NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_id INTEGER NOT NULL,
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    first_seen_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    resolved_at TEXT,
    resolution TEXT,
    UNIQUE (business_id, fingerprint)
) STRICT;
CREATE INDEX ix_exception_cases_business_id_status_priority_score ON exception_cases (business_id, status, priority_score);
CREATE INDEX ix_exception_cases_business_id_kind ON exception_cases (business_id, kind);
CREATE INDEX ix_exception_cases_subject_kind_subject_id ON exception_cases (subject_kind, subject_id);

CREATE TABLE exception_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    exception_id INTEGER NOT NULL REFERENCES exception_cases(id) ON DELETE CASCADE,
    action TEXT NOT NULL,
    note TEXT,
    at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_exception_events_exception_id_id ON exception_events (exception_id, id);

CREATE TABLE promises_to_pay (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    customer_id INTEGER NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    invoice_id INTEGER REFERENCES customer_invoices(id) ON DELETE CASCADE,
    promised_on TEXT NOT NULL CHECK (promised_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER,
    recorded_at TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','kept','broken','canceled')),
    note TEXT,
    resolved_on TEXT CHECK (resolved_on IS NULL OR resolved_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')
) STRICT;
CREATE INDEX ix_promises_to_pay_business_id_status_promised_on ON promises_to_pay (business_id, status, promised_on);
CREATE INDEX ix_promises_to_pay_customer_id ON promises_to_pay (customer_id);
CREATE INDEX ix_promises_to_pay_invoice_id ON promises_to_pay (invoice_id);

CREATE TABLE reminder_drafts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    invoice_id INTEGER NOT NULL REFERENCES customer_invoices(id) ON DELETE CASCADE,
    customer_id INTEGER NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    stage TEXT NOT NULL CHECK (stage IN ('first','second','later')),
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','exported')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    exported_at TEXT
) STRICT;
CREATE INDEX ix_reminder_drafts_invoice_id ON reminder_drafts (invoice_id);
CREATE INDEX ix_reminder_drafts_customer_id ON reminder_drafts (customer_id);

CREATE TABLE recurring_series (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    merchant_key TEXT NOT NULL,
    display_name TEXT NOT NULL,
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    vendor_id INTEGER REFERENCES vendors(id) ON DELETE SET NULL,
    cadence TEXT NOT NULL CHECK (cadence IN ('weekly','biweekly','monthly','quarterly','annual','irregular')),
    interval_days INTEGER NOT NULL,
    typical_minor INTEGER NOT NULL,
    last_minor INTEGER NOT NULL,
    currency TEXT NOT NULL CHECK (length(currency) = 3),
    last_seen_on TEXT NOT NULL CHECK (last_seen_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    next_expected_on TEXT CHECK (next_expected_on IS NULL OR next_expected_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    contract_renews_on TEXT CHECK (contract_renews_on IS NULL OR contract_renews_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    classification TEXT NOT NULL DEFAULT 'unreviewed' CHECK (classification IN ('unreviewed','known','needed','canceled','investigate')),
    note TEXT,
    detection_reason TEXT NOT NULL,
    confidence_ppm INTEGER NOT NULL CHECK (confidence_ppm BETWEEN 0 AND 1000000),
    created_at TEXT NOT NULL,
    UNIQUE (business_id, merchant_key)
) STRICT;
CREATE INDEX ix_recurring_series_business_id_next_expected_on ON recurring_series (business_id, next_expected_on);

CREATE TABLE recurring_occurrences (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    series_id INTEGER NOT NULL REFERENCES recurring_series(id) ON DELETE CASCADE,
    bank_transaction_id INTEGER NOT NULL REFERENCES bank_transactions(id) ON DELETE CASCADE,
    occurred_on TEXT NOT NULL CHECK (occurred_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_minor INTEGER NOT NULL,
    UNIQUE (series_id, bank_transaction_id)
) STRICT;
CREATE INDEX ix_recurring_occurrences_bank_transaction_id ON recurring_occurrences (bank_transaction_id);
CREATE INDEX ix_recurring_occurrences_series_id_occurred_on ON recurring_occurrences (series_id, occurred_on);

CREATE TABLE category_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    field TEXT NOT NULL CHECK (field IN ('counterparty','description')),
    pattern TEXT NOT NULL,
    match_type TEXT NOT NULL CHECK (match_type IN ('contains','exact','prefix')),
    priority INTEGER NOT NULL DEFAULT 100,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    source TEXT NOT NULL CHECK (source IN ('user','learned','builtin')),
    created_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_category_rules_business_id_enabled_priority ON category_rules (business_id, enabled, priority);

CREATE TABLE forecast_scenarios (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    adjustments_json TEXT NOT NULL DEFAULT '[]' CHECK (adjustments_json IS NULL OR json_valid(adjustments_json)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (business_id, name)
) STRICT;

-- Includes known commitments such as payroll and rent. amount is signed: positive is money in.
CREATE TABLE forecast_assumptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    scenario_id INTEGER REFERENCES forecast_scenarios(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('recurring_outflow','expected_inflow','one_off','payment_delay','cost_change','opening_balance','payroll','rent')),
    label TEXT NOT NULL,
    amount_minor INTEGER,
    rate_ppm INTEGER,
    cadence TEXT,
    anchor_date TEXT CHECK (anchor_date IS NULL OR anchor_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    end_date TEXT CHECK (end_date IS NULL OR end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    customer_id INTEGER REFERENCES customers(id) ON DELETE SET NULL,
    vendor_id INTEGER REFERENCES vendors(id) ON DELETE SET NULL,
    category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    certainty TEXT NOT NULL CHECK (certainty IN ('confirmed','estimate')),
    provenance TEXT NOT NULL CHECK (provenance IN ('owner','history','import','contract')),
    basis TEXT NOT NULL,
    source_row_id INTEGER REFERENCES source_rows(id) ON DELETE SET NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1))
) STRICT;
CREATE INDEX ix_forecast_assumptions_business_id_scenario_id_enabled ON forecast_assumptions (business_id, scenario_id, enabled);

CREATE TABLE processor_contracts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    processor_id INTEGER NOT NULL REFERENCES processors(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    effective_from TEXT CHECK (effective_from IS NULL OR effective_from GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    effective_to TEXT CHECK (effective_to IS NULL OR effective_to GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    source_file_id INTEGER REFERENCES source_files(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_processor_contracts_processor_id_effective_from ON processor_contracts (processor_id, effective_from);

CREATE TABLE processor_expected_rates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    contract_id INTEGER NOT NULL REFERENCES processor_contracts(id) ON DELETE CASCADE,
    fee_kind TEXT NOT NULL,
    rate_ppm INTEGER,
    fixed_minor INTEGER,
    monthly_minor INTEGER,
    channel TEXT,
    notes TEXT
) STRICT;
CREATE INDEX ix_processor_expected_rates_contract_id ON processor_expected_rates (contract_id);

CREATE TABLE processor_offers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    provider TEXT,
    terms_json TEXT NOT NULL CHECK (terms_json IS NULL OR json_valid(terms_json)),
    assumptions_json TEXT NOT NULL DEFAULT '[]' CHECK (assumptions_json IS NULL OR json_valid(assumptions_json)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_processor_offers_business_id ON processor_offers (business_id);

CREATE TABLE investigations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    question TEXT NOT NULL,
    context_kind TEXT,
    context_id INTEGER,
    engine TEXT NOT NULL CHECK (engine IN ('model','rules')),
    model_name TEXT,
    status TEXT NOT NULL CHECK (status IN ('running','completed','failed','canceled')),
    answer TEXT,
    uncertainty_json TEXT NOT NULL DEFAULT '[]' CHECK (uncertainty_json IS NULL OR json_valid(uncertainty_json)),
    alternatives_json TEXT NOT NULL DEFAULT '[]' CHECK (alternatives_json IS NULL OR json_valid(alternatives_json)),
    missing_data_json TEXT NOT NULL DEFAULT '[]' CHECK (missing_data_json IS NULL OR json_valid(missing_data_json)),
    proposed_action_json TEXT CHECK (proposed_action_json IS NULL OR json_valid(proposed_action_json)),
    job_id INTEGER REFERENCES jobs(id) ON DELETE SET NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT
) STRICT;
CREATE INDEX ix_investigations_business_id_id ON investigations (business_id, id);

CREATE TABLE investigation_steps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    investigation_id INTEGER NOT NULL REFERENCES investigations(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('plan','tool','check','conclusion')),
    title TEXT NOT NULL,
    detail TEXT,
    tool TEXT,
    tool_args_json TEXT CHECK (tool_args_json IS NULL OR json_valid(tool_args_json)),
    result_summary TEXT,
    at TEXT NOT NULL,
    UNIQUE (investigation_id, seq)
) STRICT;

CREATE TABLE investigation_findings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    investigation_id INTEGER NOT NULL REFERENCES investigations(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    statement TEXT NOT NULL,
    confidence TEXT NOT NULL CHECK (confidence IN ('high','medium','low')),
    amount_minor INTEGER,
    currency TEXT,
    UNIQUE (investigation_id, seq)
) STRICT;

CREATE TABLE investigation_citations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    investigation_id INTEGER NOT NULL REFERENCES investigations(id) ON DELETE CASCADE,
    finding_id INTEGER REFERENCES investigation_findings(id) ON DELETE CASCADE,
    record_kind TEXT NOT NULL,
    record_id INTEGER NOT NULL,
    source_row_id INTEGER REFERENCES source_rows(id) ON DELETE SET NULL,
    label TEXT NOT NULL
) STRICT;
CREATE INDEX ix_investigation_citations_investigation_id ON investigation_citations (investigation_id);
CREATE INDEX ix_investigation_citations_finding_id ON investigation_citations (finding_id);
CREATE INDEX ix_investigation_citations_source_row_id ON investigation_citations (source_row_id);

-- before/after hold what undo needs to restore.
CREATE TABLE approval_decisions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    action TEXT NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_id INTEGER NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending','approved','rejected','undone')),
    proposed_by TEXT NOT NULL CHECK (proposed_by IN ('owner','agent','rule')),
    investigation_id INTEGER REFERENCES investigations(id) ON DELETE SET NULL,
    args_json TEXT NOT NULL DEFAULT '{}' CHECK (args_json IS NULL OR json_valid(args_json)),
    before_json TEXT CHECK (before_json IS NULL OR json_valid(before_json)),
    after_json TEXT CHECK (after_json IS NULL OR json_valid(after_json)),
    note TEXT,
    created_at TEXT NOT NULL,
    decided_at TEXT,
    undone_at TEXT,
    undoes_id INTEGER REFERENCES approval_decisions(id) ON DELETE SET NULL
) STRICT;
CREATE INDEX ix_approval_decisions_business_id_subject_kind_subject_id ON approval_decisions (business_id, subject_kind, subject_id);
CREATE INDEX ix_approval_decisions_business_id_state_id ON approval_decisions (business_id, state, id);

-- No foreign key: the record of a deletion outlives the business.
CREATE TABLE audit_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    business_id INTEGER,
    actor TEXT NOT NULL CHECK (actor IN ('owner','agent','rule','system')),
    action TEXT NOT NULL,
    entity_kind TEXT,
    entity_id INTEGER,
    detail_json TEXT NOT NULL DEFAULT '{}' CHECK (detail_json IS NULL OR json_valid(detail_json))
) STRICT;
CREATE INDEX ix_audit_events_business_id_id ON audit_events (business_id, id);
CREATE INDEX ix_audit_events_entity_kind_entity_id ON audit_events (entity_kind, entity_id);

CREATE TRIGGER audit_events_no_update BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit events are append-only'); END;
CREATE TRIGGER audit_events_no_delete BEFORE DELETE ON audit_events
WHEN OLD.business_id IS NULL OR EXISTS (SELECT 1 FROM businesses WHERE id = OLD.business_id)
BEGIN SELECT RAISE(ABORT, 'audit events are append-only'); END;

CREATE TABLE settings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER REFERENCES businesses(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value_json TEXT NOT NULL CHECK (value_json IS NULL OR json_valid(value_json))
) STRICT;
CREATE UNIQUE INDEX ix_settings_ifnull_business_id_0_key ON settings (ifnull(business_id, 0), key);

CREATE TABLE jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER REFERENCES businesses(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('queued','running','succeeded','failed','canceled','interrupted')),
    progress_current INTEGER NOT NULL DEFAULT 0,
    progress_total INTEGER,
    message TEXT,
    result_json TEXT CHECK (result_json IS NULL OR json_valid(result_json)),
    error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    finished_at TEXT
) STRICT;
CREATE INDEX ix_jobs_business_id_id ON jobs (business_id, id);
CREATE INDEX ix_jobs_status ON jobs (status);
