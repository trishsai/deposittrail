-- Package E: payment-delay assumptions, indexes for the home screen and lists, full-text search.

ALTER TABLE forecast_assumptions ADD COLUMN delay_days INTEGER;

-- Covering index for period totals and list counts over large bank histories.
CREATE INDEX ix_bank_transactions_e_cover
    ON bank_transactions (business_id, posted_on, amount_minor, account_id, category_id, currency);
CREATE INDEX ix_bank_transactions_e_description
    ON bank_transactions (business_id, description_raw);
-- Balances are rebuilt from each account's rows after a stated balance.
CREATE INDEX ix_bank_transactions_e_account_amount
    ON bank_transactions (account_id, posted_on, amount_minor);
CREATE INDEX ix_match_groups_e_difference
    ON match_groups (business_id) WHERE difference_minor <> 0;
CREATE INDEX ix_processor_balance_entries_e_unpaid
    ON processor_balance_entries (business_id, occurred_date)
    WHERE payout_id IS NULL AND payout_external_id IS NULL;
-- The forecast's weekday sales baseline reads a few weeks of one processor's activity.
CREATE INDEX ix_processor_balance_entries_e_baseline
    ON processor_balance_entries (business_id, processor_id, entry_type, occurred_date,
                                  currency, net_minor);
CREATE INDEX ix_exception_cases_e_rank
    ON exception_cases (business_id, status, priority_score);

-- One index per record kind; rowid is the record id.
CREATE VIRTUAL TABLE fts_bank_transactions USING fts5(text);
CREATE VIRTUAL TABLE fts_invoices USING fts5(text);
CREATE VIRTUAL TABLE fts_bills USING fts5(text);
CREATE VIRTUAL TABLE fts_vendors USING fts5(text);
CREATE VIRTUAL TABLE fts_customers USING fts5(text);
CREATE VIRTUAL TABLE fts_files USING fts5(text);
-- Deleted text must not linger in the index.
INSERT INTO fts_bank_transactions (fts_bank_transactions, rank) VALUES ('secure-delete', 1);
INSERT INTO fts_invoices (fts_invoices, rank) VALUES ('secure-delete', 1);
INSERT INTO fts_bills (fts_bills, rank) VALUES ('secure-delete', 1);
INSERT INTO fts_vendors (fts_vendors, rank) VALUES ('secure-delete', 1);
INSERT INTO fts_customers (fts_customers, rank) VALUES ('secure-delete', 1);
INSERT INTO fts_files (fts_files, rank) VALUES ('secure-delete', 1);

INSERT INTO fts_bank_transactions (rowid, text)
    SELECT id, description_raw || ' ' || ifnull(counterparty_raw, '') || ' ' || ifnull(reference, '')
    FROM bank_transactions;
CREATE TRIGGER fts_bank_transactions_ai AFTER INSERT ON bank_transactions BEGIN
    INSERT INTO fts_bank_transactions (rowid, text) VALUES (new.id,
        new.description_raw || ' ' || ifnull(new.counterparty_raw, '') || ' ' || ifnull(new.reference, ''));
END;
CREATE TRIGGER fts_bank_transactions_ad AFTER DELETE ON bank_transactions BEGIN
    DELETE FROM fts_bank_transactions WHERE rowid = old.id;
END;
CREATE TRIGGER fts_bank_transactions_au
AFTER UPDATE OF description_raw, counterparty_raw, reference ON bank_transactions BEGIN
    DELETE FROM fts_bank_transactions WHERE rowid = old.id;
    INSERT INTO fts_bank_transactions (rowid, text) VALUES (new.id,
        new.description_raw || ' ' || ifnull(new.counterparty_raw, '') || ' ' || ifnull(new.reference, ''));
END;

INSERT INTO fts_invoices (rowid, text)
    SELECT i.id, i.number || ' ' || c.name || ' ' || ifnull(i.notes, '')
    FROM customer_invoices i JOIN customers c ON c.id = i.customer_id;
CREATE TRIGGER fts_invoices_ai AFTER INSERT ON customer_invoices BEGIN
    INSERT INTO fts_invoices (rowid, text) SELECT new.id,
        new.number || ' ' || name || ' ' || ifnull(new.notes, '') FROM customers WHERE id = new.customer_id;
END;
CREATE TRIGGER fts_invoices_ad AFTER DELETE ON customer_invoices BEGIN
    DELETE FROM fts_invoices WHERE rowid = old.id;
END;
CREATE TRIGGER fts_invoices_au AFTER UPDATE OF number, notes, customer_id ON customer_invoices BEGIN
    DELETE FROM fts_invoices WHERE rowid = old.id;
    INSERT INTO fts_invoices (rowid, text) SELECT new.id,
        new.number || ' ' || name || ' ' || ifnull(new.notes, '') FROM customers WHERE id = new.customer_id;
END;

INSERT INTO fts_bills (rowid, text)
    SELECT b.id, ifnull(b.number, '') || ' ' || ifnull(b.number_norm, '') || ' ' || v.name
    FROM vendor_bills b JOIN vendors v ON v.id = b.vendor_id;
CREATE TRIGGER fts_bills_ai AFTER INSERT ON vendor_bills BEGIN
    INSERT INTO fts_bills (rowid, text) SELECT new.id,
        ifnull(new.number, '') || ' ' || ifnull(new.number_norm, '') || ' ' || name
        FROM vendors WHERE id = new.vendor_id;
END;
CREATE TRIGGER fts_bills_ad AFTER DELETE ON vendor_bills BEGIN
    DELETE FROM fts_bills WHERE rowid = old.id;
END;
CREATE TRIGGER fts_bills_au AFTER UPDATE OF number, number_norm, vendor_id ON vendor_bills BEGIN
    DELETE FROM fts_bills WHERE rowid = old.id;
    INSERT INTO fts_bills (rowid, text) SELECT new.id,
        ifnull(new.number, '') || ' ' || ifnull(new.number_norm, '') || ' ' || name
        FROM vendors WHERE id = new.vendor_id;
END;

INSERT INTO fts_vendors (rowid, text) SELECT id, name FROM vendors;
CREATE TRIGGER fts_vendors_ai AFTER INSERT ON vendors BEGIN
    INSERT INTO fts_vendors (rowid, text) VALUES (new.id, new.name);
END;
CREATE TRIGGER fts_vendors_ad AFTER DELETE ON vendors BEGIN
    DELETE FROM fts_vendors WHERE rowid = old.id;
END;
CREATE TRIGGER fts_vendors_au AFTER UPDATE OF name ON vendors BEGIN
    DELETE FROM fts_vendors WHERE rowid = old.id;
    INSERT INTO fts_vendors (rowid, text) VALUES (new.id, new.name);
    UPDATE vendor_bills SET number = number WHERE vendor_id = new.id;
END;

INSERT INTO fts_customers (rowid, text) SELECT id, name || ' ' || ifnull(email, '') FROM customers;
CREATE TRIGGER fts_customers_ai AFTER INSERT ON customers BEGIN
    INSERT INTO fts_customers (rowid, text) VALUES (new.id, new.name || ' ' || ifnull(new.email, ''));
END;
CREATE TRIGGER fts_customers_ad AFTER DELETE ON customers BEGIN
    DELETE FROM fts_customers WHERE rowid = old.id;
END;
CREATE TRIGGER fts_customers_au AFTER UPDATE OF name, email ON customers BEGIN
    DELETE FROM fts_customers WHERE rowid = old.id;
    INSERT INTO fts_customers (rowid, text) VALUES (new.id, new.name || ' ' || ifnull(new.email, ''));
    UPDATE customer_invoices SET number = number WHERE customer_id = new.id;
END;

INSERT INTO fts_files (rowid, text) SELECT id, name FROM source_files;
CREATE TRIGGER fts_files_ai AFTER INSERT ON source_files BEGIN
    INSERT INTO fts_files (rowid, text) VALUES (new.id, new.name);
END;
CREATE TRIGGER fts_files_ad AFTER DELETE ON source_files BEGIN
    DELETE FROM fts_files WHERE rowid = old.id;
END;
CREATE TRIGGER fts_files_au AFTER UPDATE OF name ON source_files BEGIN
    DELETE FROM fts_files WHERE rowid = old.id;
    INSERT INTO fts_files (rowid, text) VALUES (new.id, new.name);
END;
