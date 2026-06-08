-- Approved read-only views. The AI investigator may query only objects named v_*.
-- Every view carries business_id and, where a row came from a file, source_row_id.

CREATE VIEW v_sources AS
SELECT r.id AS source_row_id, r.business_id, f.id AS file_id, f.name AS file_name,
       r.row_number, r.sheet, r.page, r.region_json, r.outcome, r.import_batch_id
FROM source_rows r JOIN source_files f ON f.id = r.source_file_id;

CREATE VIEW v_bank_transactions AS
SELECT t.id, t.business_id, t.account_id, a.name AS account_name, t.posted_on, t.amount_minor,
       t.currency, t.description_raw, t.counterparty_raw, t.counterparty_norm, t.reference,
       t.category_id, c.name AS category_name, t.vendor_id, t.customer_id, t.source_row_id
FROM bank_transactions t
JOIN accounts a ON a.id = t.account_id
LEFT JOIN categories c ON c.id = t.category_id;

CREATE VIEW v_sales AS
SELECT s.id, s.business_id, s.location_id, s.processor_id, p.name AS processor_name,
       s.external_id, s.sold_at, s.sold_date, s.gross_minor, s.discount_minor, s.tax_minor,
       s.tip_minor, s.total_minor, s.currency, s.tender, s.channel, s.status,
       s.payout_external_id, s.customer_id, s.source_row_id
FROM sales s LEFT JOIN processors p ON p.id = s.processor_id;

CREATE VIEW v_processor_fees AS
SELECT f.id, f.business_id, f.processor_id, p.name AS processor_name, f.fee_kind,
       f.original_name, f.amount_minor, f.currency, f.basis_minor, f.charged_on, f.sale_id,
       f.payout_id, f.source_row_id
FROM processor_fees f JOIN processors p ON p.id = f.processor_id;

CREATE VIEW v_payouts AS
SELECT o.id, o.business_id, o.processor_id, p.name AS processor_name, o.external_id,
       o.created_on, o.arrival_on, o.amount_minor, o.currency, o.status, o.source_row_id
FROM payouts o JOIN processors p ON p.id = o.processor_id;

CREATE VIEW v_payout_components AS
SELECT id, business_id, payout_id, balance_entry_id, kind, amount_minor, source_row_id
FROM payout_components;

CREATE VIEW v_refunds AS
SELECT id, business_id, sale_id, processor_id, payout_id, external_id, refunded_date,
       amount_minor, currency, reason, source_row_id
FROM refunds;

CREATE VIEW v_chargebacks AS
SELECT id, business_id, processor_id, sale_id, invoice_id, payout_id, external_id, opened_on,
       due_on, amount_minor, fee_minor, currency, reason, status, source_row_id
FROM chargebacks;

CREATE VIEW v_invoices AS
SELECT i.id, i.business_id, i.customer_id, c.name AS customer_name, i.number, i.issued_on,
       i.due_on, i.amount_minor,
       COALESCE((SELECT SUM(a.amount_minor) FROM invoice_allocations a
                 WHERE a.invoice_id = i.id), 0) AS paid_minor,
       i.amount_minor - COALESCE((SELECT SUM(a.amount_minor) FROM invoice_allocations a
                 WHERE a.invoice_id = i.id), 0) AS open_minor,
       i.currency, i.status, i.source_row_id
FROM customer_invoices i JOIN customers c ON c.id = i.customer_id;

CREATE VIEW v_customer_payments AS
SELECT id, business_id, customer_id, received_on, amount_minor, currency, method, reference,
       payer_name_raw, bank_transaction_id, source_row_id
FROM customer_payments;

CREATE VIEW v_bills AS
SELECT b.id, b.business_id, b.vendor_id, v.name AS vendor_name, b.number, b.issued_on, b.due_on,
       b.amount_minor,
       COALESCE((SELECT SUM(p.amount_minor) FROM vendor_bill_payments p
                 WHERE p.bill_id = b.id), 0) AS paid_minor,
       b.currency, b.status, b.category_id, b.po_id, b.source_row_id
FROM vendor_bills b JOIN vendors v ON v.id = b.vendor_id;

CREATE VIEW v_bill_lines AS
SELECT id, business_id, bill_id, line_no, kind, description, product_id, quantity_micro, unit,
       pack_size_micro, unit_price_micro, total_minor, source_row_id
FROM vendor_bill_lines;

CREATE VIEW v_vendor_credits AS
SELECT id, business_id, vendor_id, number, issued_on, amount_minor, applied_minor, currency,
       reason, applied_bill_id, status, source_row_id
FROM vendor_credits;

CREATE VIEW v_product_costs AS
SELECT h.id, h.business_id, h.product_id, p.name AS product_name, h.vendor_id, h.effective_on,
       h.unit_cost_micro, h.base_unit, h.source_row_id
FROM product_cost_history h JOIN products p ON p.id = h.product_id;

CREATE VIEW v_match_groups AS
SELECT id, business_id, kind, status, confidence_ppm, rank, method, reasons_json,
       difference_minor, currency, anchor_kind, anchor_id
FROM match_groups;

CREATE VIEW v_match_members AS
SELECT business_id, match_group_id, record_kind, record_id, role, amount_minor
FROM match_members;

CREATE VIEW v_exceptions AS
SELECT id, business_id, kind, title, summary, severity, priority_score, cash_impact_minor,
       currency, due_on, status, note, snooze_until, subject_kind, subject_id, category_id
FROM exception_cases;

CREATE VIEW v_recurring AS
SELECT id, business_id, display_name, category_id, cadence, typical_minor, last_minor, currency,
       last_seen_on, next_expected_on, contract_renews_on, classification
FROM recurring_series;

CREATE VIEW v_chargeback_evidence AS
SELECT id, business_id, chargeback_id, kind, title, record_kind, record_id, attached_at
FROM chargeback_evidence;
