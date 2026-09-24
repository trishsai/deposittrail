# API

`dispatch(ctx, op, args)`. In TypeScript: `call('op', args)` from `app/src/lib/api/client.ts`;
types in `types.ts` next to it. The bridge takes `POST /call {"op","args"}` and answers with the
result, or `{"code","message"}` with status 400, 404, 409, 500, 501 or 503.

Money is `{minor, currency}`; in sentences a negative amount uses the minus sign U+2212, in
exported files `-`. Sentences and titles write dates in words; machine fields use `YYYY-MM-DD`.
Rates and shares are parts per million (29,000 ppm = 2.9%).
The same data gives the same answer every time: source links are listed in source row order. The command line tool runs the same
operations: `dt-cli call <data folder> <op> [json]`.

## Computed figures

These definitions are the contract. Change them here first. "Confirmed match" means a match
group with status `auto_confirmed` or `approved`. "Previous period" is the period of the same
kind immediately before (previous month, previous quarter, or the same number of days). When a
period is still running it is compared as period-to-date against the full previous one, and the
label must say so.

### Home screen

- **Cash available.** Sum, over active checking, savings and cash accounts, of each account's
  latest stated balance dated on or before `as_of`. Credit cards and loans are excluded. The
  figure's date is the oldest of the balances used. With no stated balance: the owner's
  `opening_balance` assumption plus later transactions, otherwise not available.
- **Coming in.** (a) payouts not failed or canceled with no confirmed deposit match, plus
  (b) processor charges, net of fees and refunds, not yet in any payout, plus (c) the open
  amount of invoices that are not void or disputed. `count` is the number of rows;
  `next_date` is the earliest expected date on or after `as_of`.
- **Due soon.** Window 14 days. Unpaid part of bills (not void, disputed or marked as a copy) due on or before
  `as_of + 14`, overdue included, plus known commitments and expected recurring charges in the
  window. A recurring charge that matches a listed bill is counted once.
- **Deposit states.** A deposit is money in on an active checking, savings or cash account that
  is not a move between the business's own accounts. It is exactly one of `confirmed` (a
  confirmed match, or explained by its kind: a cash deposit at a branch, interest, a loan
  advance), `suggested` (a proposed match waits for the owner) or `unexplained` (nothing
  found). One view, `v_deposit_status`, decides; `DepositStatus` carries the three counts and
  totals and is returned by `dashboard_get`, `unmatched_list` (bank deposits) and
  `routes_list`. The three amounts add up to all deposits; a difference left on a confirmed
  match is counted in `unexplained`. Without a period it covers every imported deposit.
- **Unexplained.** The `unexplained` tally above. A payout that has not arrived is not money in
  the bank: the headline and the queue report it.
- **To review.** `open_exceptions_count` on the dashboard equals `exceptions_list.total_count`.
  `priority_items` is only the first few.
- **Queue for deposits.** Cash, interest and loan money raise nothing. Two or more deposits
  from one payer that need the same decision are one item with their count and total.
- **Explained value %.** Over deposits posted in the period and on or before `as_of`: `total` is
  their sum; `explained` is each confirmed deposit's amount less its difference.
  `value = floor(explained / total × 1,000,000)`. No deposits: not available. `open_count` is
  the number of deposits not fully explained, suggestions included; its drill is
  `open_deposits`.
- **Effective fee rate.** All processor fees charged in the period (percentage, fixed, monthly,
  dispute, instant payout, adjustments and other, less fees returned) divided by card volume:
  the gross of processor `charge` entries dated in the period, before refunds, including tax and
  tips. Cash, check and bank-transfer sales are excluded. Disputed amounts are not fees.
  Rounded half away from zero. Zero volume: no rate. A processor with card volume but no fee
  records for the period (its statement is not issued yet) is left out of both the fees and the
  volume, never counted as free.
- **Cash movement.** Calendar months ending with the month of `as_of`: 3, 6 or 12 buckets.
  `in` and `out` are positive sums of bank transactions on checking, savings and cash accounts,
  excluding transfers between own accounts; `net = in − out`.
- **Money out by category.** Bank and card outflows (not transfers, so paying the card is not
  counted twice) plus processor fees withheld from payouts under Fees, less refunds received in
  an expense category. `share = amount / total`; `change = (current − previous) / previous`,
  absent when previous is zero; `sparkline` is the last six periods.
- **Priority items.** Open exceptions ranked by `priority_score` =
  severity (urgent 3000, soon 2000, watch 1000) + time (`max(0, 500 − 25 × days until due)`)
  + size (`min(400, 400 × cash impact / cash available)`). Urgent: affects cash within 2 days,
  or takes the projected balance below the buffer within 7. Soon: within 14 days. Otherwise
  watch. `score_explanation` is the reason in words; `score_detail` states the three parts.
- **Headline.** Built from the facts above by fixed rules, in this order: projected shortfall,
  missing payout, unexplained deposits, bills due, otherwise accounted for. `reason_codes` name
  the rules that fired. It never says everything is accounted for while data is missing.
  `short` says the same in at most 34 characters. The first incoming route is the one the
  headline is about (missing first, then late, then nearest expected); `label` names each route
  in plain words, with no processor id.
- **Freshness.** `bank_through` is the latest bank transaction date; `stale_days` is the number
  of days from it to `as_of`.

### Drills

A `Drill` opens onto rows whose `total` equals the figure it came with. Where the figure is not
itself the sum of rows, the field that is comes with it: `ExplainedGauge.open` (`total` less
`explained`), `CollisionWeek.net` (`expected_in` less `obligations`), `PriceChange.bills_total`,
`Surcharge.charged_total` and `RecurringSummary.charged_total`. A settled bill or invoice shows
its full amount and says it is paid.

- **Accounts behind cash.** `CashAvailable.accounts_label` and `Outlook.accounts_label` name
  the accounts each adds up; the outlook leaves savings out.
- **Recurring.** `kind` is `subscription` or `obligation` (payroll, rent, taxes, loans,
  suppliers). `monthly_total` adds subscriptions only; `obligations_total` the rest.
- **Price changes.** `before` is the last bill at the old price, `after` the first at the new
  one; `first_bill` is the `before` bill. `calculation` is a sentence.
- **Fee history.** One entry per calendar month with fee records; a month without any is
  left out, not zero.
- **Data size.** Database, stored file copies and backups still where the app wrote them.

### Imports

- `ImportPreview` `normalized` values are in the file's column order, formatted for reading;
  `raw` is the file's own text.
- A rejected or held row can be accepted, skipped or fixed. The row's cells are never changed:
  the decision and corrected values are stored apart, logged and undone with `import_rows_undo`.

### Exceptions

Payout defaults: delayed when one business day past `arrival_on` without a deposit; missing
after three.

### Cash

- **Expected balance** for a day: opening balance plus all confirmed and estimated items up to
  and including it. **Low balance**: the same without estimated money in.
- **Customer payment date estimate**: due date plus the customer's median days late over paid
  invoices (at least three), otherwise the due date; a recorded open promise wins. Each is an
  `estimate` with the basis stated.
- **Spending accounts.** The forecast and calendar start from checking and cash accounts.
  Savings is a reserve and is used only when there is no other account; `opening_note` on the
  outlook says when money was left out.
- **What is not projected.** A payout three or more business days late; an overdue invoice with
  neither a recorded promise nor an owner-set delay; the part of an invoice that a deposit
  waiting for confirmation already covers.
- **Card charges** expected to recur leave checking on the card's payment day (moved to Monday
  from a weekend), not on the day they are charged. The balance owed on a card is one payment.
- **Collision week** (Monday to Sunday, `as_of` onward): at least two obligations fall due,
  money out exceeds expected money in, and the low balance drops below the buffer (setting
  `cash.buffer_minor`, default 0) during the week.
- **Bridge**: `start_cash + Σ steps.amount = end_cash` exactly, with any remainder as its own
  step.
- **Scenario**: an estimate from stated assumptions, not a guaranteed balance.

### Money in

- **Route arithmetic**: every line contributes `sign × amount`; the lines sum exactly to
  `bank_amount` (to the payout amount when there is no deposit yet). Any gap is an explicit
  `unexplained` line, and `explained + unexplained = bank_amount`.
- **Confidence** is a ranking aid in ppm with its reasons listed; it is not a probability. Only
  a unique, arithmetically exact match under an explicit rule confirms itself.

### Money out

- **Effective unit price**: line total divided by quantity × pack size, in millionths of a major
  unit per base unit.
- **Recurring monthly equivalent**: weekly × 52/12, biweekly × 26/12, monthly × 1, quarterly
  / 3, annual / 12, rounded half away from zero.
- **Aging buckets**: not yet due; 1–30, 31–60, 61–90 and over 90 days past `due_on`.

### Proposed money and copied bills

- An invoice with a strong proposed match (the only suggestion for its deposit) stays open but
  carries `awaiting_confirmation`; it raises one "confirm this deposit" item instead of a chase
  item, and any reminder drafted for it has a `warning`.
- A bill marked with `bill_mark_duplicate` stays listed, with `duplicate_of`, and counts in no
  total, forecast, match or check until `bill_unmark_duplicate`.

## Operations

Request and response names are the types in `types.ts`.

`promise_record` refuses a date before the invoice was issued; `contract_date_add` and a
`once` cash assumption refuse a date before today's `as_of`; `pdf_confirm_field` refuses a fee
below zero and a rate outside 0% to 100%.

### `business`

| Op | Request | Response | What it does |
|---|---|---|---|
| `data_size` | `Empty` | `DataSize` | Bytes and counts of the database, stored files and backups. |

| Op | Request | Response | What it does |
|---|---|---|---|
| `app_info` | `Empty` | `AppInfo` | Version, schema version, data directory and platform. |
| `licences_text` | `Empty` | `String` | Notices and license texts of the crates, npm packages and fonts shipped in the app. |
| `business_list` | `Empty` | `Vec<Business>` | All businesses. |
| `business_create` | `BusinessCreateReq` | `Business` | Create a business and seed its default categories. |
| `business_update` | `BusinessUpdateReq` | `Business` | Rename, change time zone or fix/clear the as-of date. |
| `business_get` | `BusinessIdReq` | `BusinessDetail` | Accounts, locations, processors, record counts and which data kinds exist. |

### `settings`

| Op | Request | Response | What it does |
|---|---|---|---|
| `settings_get` | `SettingsGetReq` | `Settings` | Effective settings (business values override global ones). |
| `settings_set` | `SettingsSetReq` | `Settings` | Set or remove one setting. |

### `jobs`

| Op | Request | Response | What it does |
|---|---|---|---|
| `job_get` | `JobIdReq` | `Job` | Poll a background job. |
| `job_cancel` | `JobIdReq` | `Ok` | Ask a running job to stop. |
| `job_list` | `JobListReq` | `Vec<Job>` | Recent jobs. |

### `audit`

| Op | Request | Response | What it does |
|---|---|---|---|
| `audit_list` | `AuditListReq` | `AuditPage` | Append-only audit trail, newest first. |

### `portability::delete`

| Op | Request | Response | What it does |
|---|---|---|---|
| `delete_business_data` | `DeleteBusinessReq` | `Ok` | Delete the business, its rows and its stored files; needs the exact name. Deleting the last sample business also removes the generated `sample/` folder. |

### `portability::export`

| Op | Request | Response | What it does |
|---|---|---|---|
| `export_business` | `ExportBusinessReq` | `ExportResult` | Zip of every table for one business plus original files. |

### `portability::backup`

| Op | Request | Response | What it does |
|---|---|---|---|
| `backup_create` | `BackupCreateReq` | `ExportResult` | Write an encrypted backup of all data. |
| `backup_inspect` | `BackupReadReq` | `BackupInfo` | Decrypt the header and describe a backup without restoring. |
| `backup_restore` | `BackupReadReq` | `BackupInfo` | Replace local data with a backup (current data is backed up first). |

`backup_create` needs a passphrase of at least 8 characters, or `unencrypted: true` with an
empty passphrase. `BackupInfo.encrypted` says which kind a file is, and `safety_copy` is where
`backup_restore` saved the data it replaced.

### `sample`

| Op | Request | Response | What it does |
|---|---|---|---|
| `load_sample` | `LoadSampleReq` | `JobRef` | Job: generate the sample files and import them. Result: LoadSampleResult. |
| `sample_tour` | `BusinessIdReq` | `Vec<TourScenario>` | Scenarios to verify, each with where to look. |

### `ingest`

| Op | Request | Response | What it does |
|---|---|---|---|
| `import_inspect` | `ImportInspectReq` | `Inspection` | Stage a file; detect type, encoding, delimiter, header; suggest mapping; flag duplicates. Writes no records. |
| `import_preview` | `ImportPlanReq` | `ImportPreview` | Apply a mapping without saving: normalized rows and accepted/rejected/needs-review with reasons. |
| `import_commit` | `ImportPlanReq` | `JobRef` | Job: save file, rows and records; then run pipeline::after_import. Result: ImportSummary. |
| `import_list` | `BusinessIdReq` | `Vec<ImportBatch>` | Import history. |
| `import_get` | `ImportGetReq` | `ImportDetail` | Row-level outcome of one batch, filterable and paginated. |
| `import_undo` | `ImportUndoReq` | `ImportUndoResult` | Remove everything one batch created. |
| `import_row_get` | `ImportRowReq` | `ImportRowDetail` | The file and row behind a source row. |
| `import_rows_resolve` | `RowResolveReq` | `RowResolveResult` | Accept, skip or fix rejected and held rows; says which were refused and why. |
| `import_rows_undo` | `RowUndoReq` | `RowUndoResult` | Reverse row decisions. |
| `template_list` | `BusinessIdReq` | `Vec<ImportTemplate>` | Saved and built-in mapping templates. |
| `template_save` | `TemplateSaveReq` | `ImportTemplate` | Create or update a mapping template. |
| `template_delete` | `IdReq` | `Ok` | Delete a user template. |

### `ingest::pdf`

| Op | Request | Response | What it does |
|---|---|---|---|
| `pdf_page` | `PdfPageReq` | `PdfPage` | Rasterise one page to pages/<file>/<n>.png and return its size. |
| `pdf_fields` | `PdfFieldsReq` | `Vec<PdfField>` | Extracted fields with their regions and confirmation state. |
| `pdf_confirm_field` | `PdfConfirmReq` | `PdfField` | Confirm, correct or reject a field; updates what depends on it. |

### `dashboard`

| Op | Request | Response | What it does |
|---|---|---|---|
| `dashboard_get` | `DashboardReq` | `Dashboard` | Everything on the home screen; see the computed-figure definitions. |

### `brief`

| Op | Request | Response | What it does |
|---|---|---|---|
| `brief_get` | `BriefReq` | `Brief` | Morning brief facts and rule text. With `use_model: true`, `ai_text` is three to five sentences by the local model, or null with `ai_note` saying why. A sentence is dropped if it has an amount, date, rate, count or name that is not in the facts, or advice that is not in them; fewer than two left means no `ai_text`. Waits at most 60 s and changes nothing. |

### `matching`

| Op | Request | Response | What it does |
|---|---|---|---|
| `routes_list` | `RoutesListReq` | `RouteList` | Money-in routes, newest first. |
| `route_get` | `RouteGetReq` | `RouteDetail` | Full trail for one payout, deposit, sale or match group. |
| `match_preview` | `MatchPreviewReq` | `MatchPreview` | What a correction would leave unaccounted and the rule it would save. Changes nothing. |
| `match_approve` | `MatchDecideReq` | `DecisionResult` | Owner approves a proposal; optionally learn a rule. |
| `match_reject` | `MatchDecideReq` | `DecisionResult` | Owner rejects a proposal; it is not proposed again. |
| `match_correct` | `MatchCorrectReq` | `DecisionResult` | Replace the members of a match with the owner's choice. |
| `match_split` | `MatchSplitReq` | `DecisionResult` | Split one match into several. |
| `decision_undo` | `DecisionUndoReq` | `DecisionResult` | Reverse a decision using its stored before-state. |
| `unmatched_list` | `UnmatchedReq` | `RowPage` | Records on one side with no confirmed match. For bank deposits: suggested and unexplained ones, with `deposit_status`. |

### `rules`

| Op | Request | Response | What it does |
|---|---|---|---|
| `match_rules_list` | `BusinessIdReq` | `Vec<MatchRule>` | Learned and explicit matching rules. |
| `match_rules_update` | `MatchRuleUpdateReq` | `MatchRule` | Edit a rule. |
| `match_rules_disable` | `MatchRuleDisableReq` | `MatchRule` | Disable or re-enable a rule. |

### `exceptions`

| Op | Request | Response | What it does |
|---|---|---|---|
| `exceptions_list` | `ExceptionsListReq` | `ExceptionList` | Exception queue, ranked by score. |
| `exception_get` | `IdReq` | `ExceptionDetail` | One exception with evidence, actions and history. |
| `exception_resolve` | `NoteReq` | `ExceptionSummary` | Mark resolved. |
| `exception_dismiss` | `NoteReq` | `ExceptionSummary` | Dismiss; stays dismissed across regeneration. |
| `exception_snooze` | `SnoozeReq` | `ExceptionSummary` | Hide until a date. |
| `exception_note` | `NoteReq` | `ExceptionSummary` | Set the owner's note. |
| `exception_reopen` | `IdReq` | `ExceptionSummary` | Return to open. |

### `fees`

| Op | Request | Response | What it does |
|---|---|---|---|
| `fees_overview` | `FeesReq` | `Avail<FeesOverview>` | Effective rate, totals, history and per-processor summary. |
| `fees_components` | `FeesReq` | `Vec<FeeComponent>` | Fees broken down by kind. |
| `fees_history` | `FeeHistoryReq` | `Vec<FeeHistoryMonth>` | Fees by month and kind, 1 to 36 months (12 by default). |
| `fees_line_items` | `FeeLineItemsReq` | `RowPage` | Individual fee rows. |
| `fees_new_names` | `FeesReq` | `Vec<NewFeeName>` | Fee names first seen in the period. |
| `fees_unusual_increases` | `FeesReq` | `Vec<FeeIncrease>` | Fees that rose beyond the stated rule. |
| `fees_contract_get` | `ContractGetReq` | `Option<Contract>` | Expected rates for a processor. |
| `fees_contract_set` | `ContractSetReq` | `Contract` | Save expected rates. |
| `fees_contract_compare` | `FeesReq` | `Avail<ContractComparison>` | Expected against observed charges, with calculations. |
| `fees_contract_pdf_fields` | `ContractPdfReq` | `Vec<PdfField>` | Rates read from an imported contract PDF, to confirm. |
| `fees_offers_list` | `BusinessIdReq` | `Vec<Offer>` | Competing quotes entered by the owner. |
| `fees_offer_save` | `OfferSaveReq` | `Offer` | Create or update a quote. |
| `fees_offer_delete` | `IdReq` | `Ok` | Delete a quote. |
| `fees_offers_compare` | `OffersCompareReq` | `Avail<OfferComparison>` | Estimate quotes against the actual transaction mix. |
| `fees_review_export` | `FeeExportReq` | `ExportResult` | Source-backed fee review to send to the processor. |

### `cash::calendar`

| Op | Request | Response | What it does |
|---|---|---|---|
| `cash_calendar` | `CashCalendarReq` | `CashCalendar` | Expected money in and out by day, with collision weeks. |
| `cash_week_get` | `WeekGetReq` | `WeekDetail` | Every item behind one week. |

### `cash::forecast`

| Op | Request | Response | What it does |
|---|---|---|---|
| `cash_outlook` | `OutlookReq` | `Avail<Outlook>` | Daily expected and low balance with assumptions. |
| `cash_assumptions_list` | `BusinessIdReq` | `Vec<Assumption>` | Stored and history-derived assumptions with provenance. |
| `cash_assumption_save` | `AssumptionSaveReq` | `Assumption` | Create or update an assumption. |
| `cash_assumption_delete` | `IdReq` | `Ok` | Delete a stored assumption. |

### `cash::scenario`

| Op | Request | Response | What it does |
|---|---|---|---|
| `cash_scenario_apply` | `ScenarioApplyReq` | `Avail<ScenarioResult>` | Baseline against adjusted outlook. Stores nothing. |
| `cash_scenario_save` | `ScenarioSaveReq` | `Scenario` | Save named adjustments. |
| `cash_scenarios_list` | `BusinessIdReq` | `Vec<Scenario>` | Saved scenarios. |
| `cash_scenario_delete` | `IdReq` | `ScenarioDeleted` | Delete a saved what-if. The audit log keeps its name and adjustments, so it can be saved again. |
| `cash_ask_can_pay` | `CanPayReq` | `CanPay` | Whether a payment on a date keeps the balance above zero and the owner's buffer. |

### `cash::bridge`

| Op | Request | Response | What it does |
|---|---|---|---|
| `cash_bridge` | `BridgeReq` | `Avail<Bridge>` | Why cash moved: start balance plus signed steps equals end balance. |

### `receivables`

| Op | Request | Response | What it does |
|---|---|---|---|
| `receivables_overview` | `BusinessIdReq` | `Avail<ReceivablesOverview>` | Open, overdue, disputed and aging. |
| `customers_list` | `CustomersListReq` | `CustomerList` | Customers with balances. |
| `customer_get` | `IdReq` | `CustomerDetail` | Invoices, payments, payment pattern and promises. |
| `invoice_get` | `IdReq` | `InvoiceDetail` | One invoice with allocations and sources. |
| `reminder_draft` | `ReminderDraftReq` | `ReminderDraft` | Draft a polite reminder from invoice facts. Not saved, never sent. |
| `reminder_save` | `ReminderSaveReq` | `ReminderDraft` | Save the owner's edited draft. |
| `reminder_export` | `ReminderExportReq` | `ExportResult` | Write the draft to a file. |
| `promise_record` | `PromiseRecordReq` | `Promise` | Record a promise to pay. |
| `promise_update` | `PromiseUpdateReq` | `Promise` | Change or close a promise. |
| `late_payment_effect` | `LatePaymentReq` | `Avail<ScenarioResult>` | Effect of a late payment on the cash outlook. |

### `payables`

| Op | Request | Response | What it does |
|---|---|---|---|
| `bills_list` | `BillsListReq` | `BillList` | Vendor bills with flags. |
| `bill_get` | `IdReq` | `BillDetail` | Lines, payments, sources and fields. |
| `bill_approve` | `BillDecideReq` | `BillDecision` | Owner approves a bill for payment (does not pay). |
| `bill_unapprove` | `BillDecideReq` | `BillDecision` | Withdraw approval. |
| `bill_mark_duplicate` | `BillDuplicateReq` | `BillDecision` | Owner says a bill is a copy of another from the same vendor. Refused when a payment is matched to it. Logged. |
| `bill_unmark_duplicate` | `BillDecideReq` | `BillDecision` | The bill counts again. |
| `bill_duplicates` | `BusinessIdReq` | `Vec<DuplicateGroup>` | Probable duplicate bills, card charges and double payments. |
| `credits_outstanding` | `BusinessIdReq` | `Vec<CreditRow>` | Vendor credits not yet applied. |
| `bill_three_way` | `ThreeWayReq` | `Avail<ThreeWay>` | Purchase order, receiving and bill compared. |
| `price_changes` | `BusinessIdReq` | `Vec<PriceChange>` | Unit price changes per base unit, including pack-size changes. |
| `surcharges` | `BusinessIdReq` | `Vec<Surcharge>` | New or changed delivery, fuel and other surcharges. |
| `product_impact` | `ProductImpactReq` | `Avail<Vec<ProductImpact>>` | Supplier price changes by product. With a recipe file, `used_in` lists each sold item made with it: quantity per item and its ingredient cost before, now and the difference (millionths of money; absent when the bill's unit cannot be turned into the recipe's). |
| `reorder_view` | `BusinessIdReq` | `Avail<Vec<ReorderRow>>` | Stock cover and reorder cash, only from imported inventory and sales. With a recipe file, use also counts what went into the items sold, over 8 weeks, voided sales left out; it is an estimate without waste or staff meals. When bills show over one and a half times that was bought in at least 2 deliveries, use is what was bought divided by 8, and `basis` says so. The price is per counted unit, from the latest bill that says how much was in what it billed. |

### `recurring`

| Op | Request | Response | What it does |
|---|---|---|---|
| `recurring_list` | `RecurringListReq` | `RecurringList` | Detected recurring charges. |
| `recurring_get` | `IdReq` | `RecurringDetail` | Occurrences and why it was detected. |
| `recurring_classify` | `RecurringClassifyReq` | `RecurringSummary` | Mark known, needed, canceled or investigate. |
| `renewals_calendar` | `RenewalsReq` | `Vec<RenewalEntry>` | Expected charges and contract renewals in a range. |
| `contract_date_add` | `ContractDateReq` | `RecurringSummary` | Record a contract renewal date. |

### `chargebacks`

| Op | Request | Response | What it does |
|---|---|---|---|
| `chargebacks_list` | `ChargebacksListReq` | `Vec<ChargebackSummary>` | Disputes with deadline and evidence completion. |
| `chargeback_get` | `IdReq` | `ChargebackDetail` | Evidence checklist and related records. |
| `chargeback_evidence_attach` | `EvidenceAttachReq` | `ChargebackDetail` | Attach a record or file as evidence. |
| `chargeback_evidence_detach` | `EvidenceDetachReq` | `ChargebackDetail` | Remove attached evidence. |
| `chargeback_packet_export` | `PacketExportReq` | `ExportResult` | Organized evidence packet for manual submission. |

### `categories`

| Op | Request | Response | What it does |
|---|---|---|---|
| `categories_list` | `BusinessIdReq` | `Vec<Category>` | Categories with colors. |
| `category_create` | `CategoryCreateReq` | `Category` | Add a custom category. |
| `category_update` | `CategoryUpdateReq` | `Category` | Rename or recolor. |
| `spending_get` | `SpendingReq` | `Avail<Spending>` | Spending by category over a period. |
| `category_detail` | `CategoryDetailReq` | `CategoryDetail` | One category: trend, merchants and rows. |
| `category_assign` | `CategoryAssignReq` | `CategoryAssignResult` | Set the category of rows, optionally learning a rule. |
| `category_rules_list` | `BusinessIdReq` | `Vec<CategoryRule>` | Categorization rules. |
| `category_rule_save` | `CategoryRuleSaveReq` | `CategoryRule` | Create or update a rule. |
| `category_rule_delete` | `IdReq` | `Ok` | Delete a rule. |

### `transactions`

| Op | Request | Response | What it does |
|---|---|---|---|
| `transactions_list` | `TransactionsListReq` | `RowPage` | Bank transactions, keyset paginated, sorted and filtered. |
| `rows_query` | `RowsQueryReq` | `RowPage` | The exact rows behind any figure (see RowSet). |
| `rows_export` | `RowsExportReq` | `ExportResult` | The rows of any `RowSet` as a CSV file. |
| `search` | `SearchReq` | `SearchResults` | Search across all record kinds. |

### `agent`

| Op | Request | Response | What it does |
|---|---|---|---|
| `agent_status` | `Empty` | `AgentStatus` | Whether a local model runtime is installed, running and which models exist. |
| `investigation_start` | `InvestigationStartReq` | `InvestigationStarted` | Start an investigation job (model or rules). |
| `investigation_get` | `InvestigationIdReq` | `Investigation` | Steps, findings, citations, uncertainty and proposed action. |
| `investigation_list` | `BusinessIdReq` | `Vec<InvestigationSummary>` | Past investigations. |
| `suggested_questions` | `SuggestedQuestionsReq` | `Vec<SuggestedQuestion>` | Questions that fit a record or the business. |
| `action_propose` | `ActionProposeReq` | `Proposal` | Record a pending change; changes nothing. |
| `action_decide` | `ActionDecideReq` | `Proposal` | Owner approves (runs the op) or rejects. Logged. |
| `agent_release` | `Empty` | `AgentReleased` | Unload the model and stop the runtime if the app started it. |

An investigation reads the question to pick a line of inquiry: a shortfall, a missing payout,
where money came from, which invoices a transfer pays, fees, bills falling due, supplier prices,
chargeback evidence, subscriptions, whether a payment can be made, a what-if (a late customer,
a cost or sales change, a moved bill), which invoice to chase first, doubled bills and unused
credits, why cash is tight, what was spent, how long the cash lasts, or what stock needs ordering.
A question that matches none of these is answered with "I did not
understand that question", example questions and the review queue, and the local model is not
asked.

The local model's tools only read. Besides the views and record lookups it has `can_we_pay`,
`what_if`, `cash_bridge`, `invoice_priority`, `bill_duplicates`, `spending` and `stock`, which use
the same calculations as the screens. `what_if` saves no scenario. A sentence of the model's that says
the opposite of `can_we_pay`'s answer is removed.

`action_propose` accepts only these ops: `match_approve`, `match_reject`, `bill_approve`,
`bill_mark_duplicate`, `exception_note`, `exception_resolve`, `exception_snooze`, `recurring_classify`,
`category_assign` and `promise_record`. In the desktop app, `path` and `dest_path` arguments
must be files the owner chose in a file dialog or dropped on the window.
