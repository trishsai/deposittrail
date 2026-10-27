# Database schema

SQLite, STRICT tables, WAL, foreign keys on. The source of truth is
`crates/dt-core/migrations/`; a `schema_migrations` table records each step and its checksum.

## Conventions

- Money: `*_minor` INTEGER minor units with a `currency`. No floating point.
- Dates `YYYY-MM-DD` (checked); timestamps RFC 3339; rates `*_ppm`; quantities, pack sizes and
  sub-cent unit prices `*_micro` (millionths).
- `id` is AUTOINCREMENT, so ids are never reused.
- Every table except `businesses` carries `business_id`; deleting a business cascades.
- Imported records have a required `source_row_id` to `source_rows` (original text, row number,
  sheet or page, region) and from there to `source_files`. Undoing an import deletes the
  batch's rows, which cascades to the records.
- `audit_events` cannot be updated, and cannot be deleted while its business exists (triggers).
  It deliberately has no foreign key.
- `match_groups.proposal_key` and `exception_cases.fingerprint` make regeneration idempotent
  and preserve owner decisions.

## Tables

### Business

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `businesses` | name, currency, timezone, as_of_date, is_sample, created_at, updated_at |
| `locations` | name, external_ref |
| `accounts` | location_id, kind, name, institution, last4, currency, is_active |
| `categories` | key, name, kind, colour_key, custom_colour, is_custom, sort_order |
| `processors` | key, name, account_id, payout_lag_days |
| `settings` | key, value_json |
| `jobs` | kind, status, progress_current, progress_total, message, result_json, error, created_at, updated_at, finished_at |
| `audit_events` | at, actor, action, entity_kind, entity_id, detail_json |

### Import and traceability

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `source_files` | name, sha256, size_bytes, media_type, detected_source, encoding, delimiter, page_count, stored_path, imported_at |
| `source_rows` | source_file_id, import_batch_id, row_number, sheet, page, region_json, raw_json, row_hash, outcome, reason_code, reason |
| `import_batches` | source_file_id, template_id, source_kind, status, account_id, processor_id, rows_total, accepted, rejected, needs_review, duplicate, mapping_json, options_json, created_at, committed_at, undone_at |
| `import_templates` | name, source_kind, header_signature, mapping_json, options_json, builtin, created_at, updated_at |
| `pdf_fields` | source_file_id, source_row_id, page, field, raw_text, value_json, region_json, confidence_ppm, method, status, confirmed_at, target_kind, target_id, affects |

### Money in

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `sales` | location_id, processor_id, customer_id, external_id, sold_at, sold_date, gross_minor, discount_minor, tax_minor, tip_minor, total_minor, currency, tender, card_brand, channel, status, order_ref, payout_external_id, source_row_id |
| `sale_items` | sale_id, product_id, description, quantity_micro, unit_price_minor, total_minor, source_row_id |
| `processor_balance_entries` | processor_id, external_id, entry_type, occurred_at, occurred_date, gross_minor, fee_minor, net_minor, currency, sale_id, payout_id, payout_external_id, description, card_brand, source_row_id |
| `processor_fees` | processor_id, balance_entry_id, sale_id, payout_id, fee_kind, original_name, amount_minor, currency, basis_minor, charged_on, source_row_id |
| `payouts` | processor_id, external_id, created_on, arrival_on, amount_minor, currency, status, bank_reference, source_row_id |
| `payout_components` | payout_id, balance_entry_id, kind, amount_minor, source_row_id |
| `refunds` | sale_id, processor_id, payout_id, external_id, refunded_at, refunded_date, amount_minor, currency, reason, source_row_id |
| `chargebacks` | processor_id, sale_id, invoice_id, payout_id, external_id, opened_on, due_on, amount_minor, fee_minor, currency, reason, status, source_row_id |
| `chargeback_evidence` | chargeback_id, kind, title, record_kind, record_id, source_file_id, note, attached_at |
| `bank_transactions` | account_id, posted_on, posted_at, amount_minor, currency, description_raw, counterparty_raw, counterparty_norm, reference, check_number, txn_type, balance_after_minor, category_id, category_source, vendor_id, customer_id, dedupe_key, source_row_id |
| `account_balances` | account_id, as_of_date, balance_minor, currency, source_row_id |

### Customers

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `customers` | name, normalized_name, email, phone, notes |
| `customer_aliases` | customer_id, alias, normalized_alias, source, match_rule_id |
| `customer_invoices` | customer_id, number, issued_on, due_on, amount_minor, tax_minor, currency, status, notes, source_row_id |
| `customer_payments` | customer_id, received_on, amount_minor, currency, method, reference, payer_name_raw, processor_id, bank_transaction_id, source_row_id |
| `invoice_allocations` | invoice_id, payment_id, bank_transaction_id, match_group_id, amount_minor, created_at |
| `promises_to_pay` | customer_id, invoice_id, promised_on, amount_minor, recorded_at, status, note, resolved_on |
| `reminder_drafts` | invoice_id, customer_id, stage, subject, body, status, created_at, updated_at, exported_at |

### Money out

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `vendors` | name, normalized_name, category_id, terms_days, notes |
| `vendor_aliases` | vendor_id, alias, normalized_alias, source, match_rule_id |
| `vendor_bills` | vendor_id, number, number_norm, issued_on, received_on, due_on, amount_minor, tax_minor, surcharge_minor, currency, category_id, status, approved_at, po_id, source_row_id |
| `vendor_bill_lines` | bill_id, line_no, kind, description, product_id, sku, quantity_micro, unit, pack_size_micro, pack_unit, unit_price_micro, total_minor, source_row_id |
| `vendor_bill_payments` | bill_id, bank_transaction_id, paid_on, amount_minor, match_group_id |
| `vendor_credits` | vendor_id, number, issued_on, amount_minor, currency, reason, applied_bill_id, applied_minor, status, source_row_id |
| `purchase_orders` | vendor_id, number, ordered_on, expected_on, total_minor, currency, source_row_id |
| `purchase_order_lines` | po_id, line_no, product_id, sku, description, quantity_micro, unit, pack_size_micro, unit_price_micro, total_minor, source_row_id |
| `receiving_records` | vendor_id, po_id, number, received_on, source_row_id |
| `receiving_lines` | receiving_id, line_no, po_line_id, product_id, sku, description, quantity_micro, unit, pack_size_micro, source_row_id |
| `products` | sku, name, normalized_name, base_unit, source_row_id |
| `product_cost_history` | product_id, vendor_id, bill_line_id, effective_on, unit_cost_micro, base_unit, source_row_id |
| `inventory_snapshots` | product_id, location_id, counted_on, quantity_micro, unit, source_row_id |
| `recipe_lines` (0090) | item_product_id, ingredient_product_id, quantity_micro (for one sold item), unit, source_row_id; one line for each item and ingredient |
| `recurring_series` | merchant_key, display_name, category_id, vendor_id, cadence, interval_days, typical_minor, last_minor, currency, last_seen_on, next_expected_on, contract_renews_on, classification, note, detection_reason, confidence_ppm, created_at |
| `recurring_occurrences` | series_id, bank_transaction_id, occurred_on, amount_minor |
| `category_rules` | category_id, field, pattern, match_type, priority, enabled, source, created_at |

### Matching and exceptions

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `match_groups` | kind, status, confidence_ppm, rank, method, reasons_json, difference_minor, currency, anchor_kind, anchor_id, match_rule_id, proposal_key, created_at, decided_at |
| `match_members` | match_group_id, record_kind, record_id, role, amount_minor |
| `match_rules` | name, kind, criteria_json, action_json, enabled, learned_from_decision_id, times_applied, created_at, updated_at |
| `exception_cases` | kind, title, summary, severity, priority_score, priority_inputs_json, cash_impact_minor, currency, due_on, status, note, snooze_until, fingerprint, subject_kind, subject_id, category_id, first_seen_at, last_seen_at, resolved_at, resolution |
| `exception_events` | exception_id, action, note, at |
| `approval_decisions` | action, subject_kind, subject_id, state, proposed_by, investigation_id, args_json, before_json, after_json, note, created_at, decided_at, undone_at, undoes_id |
| `match_status_marks` (0030) | record_kind, record_id, original_status: the status an invoice or bill had before a confirmed match changed it |
| `bill_duplicate_marks` (0070) | bill_id (unique), duplicate_of, note, marked_at: the owner's word that one bill is a copy of another |
| `row_corrections` (0081) | source_row_id, action, cells_json, previous_outcome, previous_reason_code, previous_reason, previous_hash, previous_raw_json, actor, created_at, undone_at: the owner's decision about a rejected or held row. The row's own text is never replaced |
| `v_deposit_status` (0080, view) | id, account_id, posted_on, amount_minor, currency, description_raw, source_row_id, state (confirmed, suggested or unexplained), explained_by, difference_minor: the one definition of a deposit's state |

### Planning and fees

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `forecast_assumptions` | scenario_id, kind, label, amount_minor, rate_ppm, cadence, anchor_date, end_date, customer_id, vendor_id, category_id, certainty, provenance, basis, source_row_id, enabled, delay_days (0050) |
| `forecast_scenarios` | name, adjustments_json, created_at, updated_at |
| `processor_contracts` | processor_id, label, effective_from, effective_to, source_file_id, created_at |
| `processor_expected_rates` | contract_id, fee_kind, rate_ppm, fixed_minor, monthly_minor, channel, notes |
| `processor_offers` | name, provider, terms_json, assumptions_json, created_at, updated_at |

### Investigations

| Table | Columns (besides `id`, `business_id`) |
|---|---|
| `investigations` | question, context_kind, context_id, engine, model_name, status, answer, uncertainty_json, alternatives_json, missing_data_json, proposed_action_json, job_id, started_at, finished_at |
| `investigation_steps` | investigation_id, seq, kind, title, detail, tool, tool_args_json, result_summary, at |
| `investigation_findings` | investigation_id, seq, statement, confidence, amount_minor, currency |
| `investigation_citations` | investigation_id, finding_id, record_kind, record_id, source_row_id, label |

## Later migrations

The tables above include what these add.

| Migration | What it adds |
|---|---|
| `0030_match_status_marks` | `match_status_marks`. |
| `0050_cash_search` | `forecast_assumptions.delay_days`, indexes for the home screen and lists, and the full-text tables below, kept current by triggers, with secure delete on. |
| `0070_integration` | `bill_duplicate_marks`, an index on `sales (business_id, order_ref)` and two partial indexes on `source_rows` for the linking step after an import. |
| `0080_deposit_status` | The view `v_deposit_status`, the one definition of whether a deposit is confirmed, suggested or unexplained. |
| `0081_row_corrections` | `row_corrections`. |
| `0090_recipes` | `recipe_lines`. |

## Search and bookkeeping tables

Each search table is an FTS5 index with one `text` column; its row id is the record's id.

| Table | Columns |
|---|---|
| `fts_bank_transactions` | text: description, counterparty, reference |
| `fts_invoices` | text: number, customer name, notes |
| `fts_bills` | text: number, normalized number, vendor name |
| `fts_vendors` | text: name |
| `fts_customers` | text: name, email |
| `fts_files` | text: file name |
| `schema_migrations` | version, name, checksum, applied_at |

## Views for the AI investigator

Read-only investigation tools may query only these.

| View | Columns |
|---|---|
| `v_sources` | source_row_id, business_id, file_id, file_name, row_number, sheet, page, region_json, outcome, import_batch_id |
| `v_bank_transactions` | id, business_id, account_id, account_name, posted_on, amount_minor, currency, description_raw, counterparty_raw, counterparty_norm, reference, category_id, category_name, vendor_id, customer_id, source_row_id |
| `v_sales` | id, business_id, location_id, processor_id, processor_name, external_id, sold_at, sold_date, gross_minor, discount_minor, tax_minor, tip_minor, total_minor, currency, tender, channel, status, payout_external_id, customer_id, source_row_id |
| `v_processor_fees` | id, business_id, processor_id, processor_name, fee_kind, original_name, amount_minor, currency, basis_minor, charged_on, sale_id, payout_id, source_row_id |
| `v_payouts` | id, business_id, processor_id, processor_name, external_id, created_on, arrival_on, amount_minor, currency, status, source_row_id |
| `v_payout_components` | id, business_id, payout_id, balance_entry_id, kind, amount_minor, source_row_id |
| `v_refunds` | id, business_id, sale_id, processor_id, payout_id, external_id, refunded_date, amount_minor, currency, reason, source_row_id |
| `v_chargebacks` | id, business_id, processor_id, sale_id, invoice_id, payout_id, external_id, opened_on, due_on, amount_minor, fee_minor, currency, reason, status, source_row_id |
| `v_invoices` | id, business_id, customer_id, customer_name, number, issued_on, due_on, amount_minor, paid_minor, open_minor, currency, status, source_row_id |
| `v_customer_payments` | id, business_id, customer_id, received_on, amount_minor, currency, method, reference, payer_name_raw, bank_transaction_id, source_row_id |
| `v_bills` | id, business_id, vendor_id, vendor_name, number, issued_on, due_on, amount_minor, paid_minor, currency, status, category_id, po_id, source_row_id |
| `v_bill_lines` | id, business_id, bill_id, line_no, kind, description, product_id, quantity_micro, unit, pack_size_micro, unit_price_micro, total_minor, source_row_id |
| `v_vendor_credits` | id, business_id, vendor_id, number, issued_on, amount_minor, applied_minor, currency, reason, applied_bill_id, status, source_row_id |
| `v_product_costs` | id, business_id, product_id, product_name, vendor_id, effective_on, unit_cost_micro, base_unit, source_row_id |
| `v_match_groups` | id, business_id, kind, status, confidence_ppm, rank, method, reasons_json, difference_minor, currency, anchor_kind, anchor_id |
| `v_match_members` | business_id, match_group_id, record_kind, record_id, role, amount_minor |
| `v_exceptions` | id, business_id, kind, title, summary, severity, priority_score, cash_impact_minor, currency, due_on, status, note, snooze_until, subject_kind, subject_id, category_id |
| `v_recurring` | id, business_id, display_name, category_id, cadence, typical_minor, last_minor, currency, last_seen_on, next_expected_on, contract_renews_on, classification |
| `v_chargeback_evidence` | id, business_id, chargeback_id, kind, title, record_kind, record_id, attached_at |
