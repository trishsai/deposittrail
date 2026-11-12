# Feature status

Every feature asked for in the product brief.

- **Done**: the operation was called on a freshly loaded sample business and behaved as
  described, or a named test covers it; where the owner needs a screen, the interface calls it.
- **Partial**: part of it is missing, or part of it could not be checked.
- **Not built**: it is not there.

The check on the sample used the development bridge on macOS. Screens were opened in WebKit and
Chromium with the sample loaded, at 1440 by 900 and 980 by 640, in both themes. Test names are
functions in the file given.

## Desktop app

| Feature | Status | Note | Proof |
|---|---|---|---|
| Local app: Tauri, Rust, SQLite, Svelte; no Python, Docker, server or account | Done | One command, `call`, carries every operation to the engine. | `app/src-tauri/src/lib.rs` |
| Mac and Windows installers | Done | The workflow builds both, installs them on GitHub's machines (Apple silicon, Intel and Windows) and uses the app there. Windows was not tried on anyone's own computer. See [packaging](PACKAGING.md). | `.github/workflows/build.yml` |
| Signed and notarized installers | Not built | The Mac app is signed ad hoc, the Windows installer not at all. | `app/src-tauri/tauri.conf.json` |
| Large tables stay responsive | Done | Lists are paged in the engine and only the rows on screen are drawn. With 500,000 bank rows the list opens in 0.2 s and scrolls at the display's 60 frames a second. | [performance](PERFORMANCE.md) |
| Measured start-up time, memory and interaction speed | Done | In full on one Mac, in part on GitHub's Windows machine. The home screen slows with very large histories: about 4 s with 500,000 bank rows. | [performance](PERFORMANCE.md) |

## Data foundation and import

| Feature | Status | Note | Proof |
|---|---|---|---|
| Versioned schema with migrations and constraints | Done | Listed table by table in [SCHEMA.md](SCHEMA.md). | `crates/dt-core/tests/foundation.rs` |
| Every record traces to its file, page and row, with the original text kept | Done | Records and figures return their source rows. | `crates/dt-core/tests/ingest.rs` `bank_amounts_signs_and_provenance` |
| Money held as whole minor units | Done | No floating point column holds money. | `crates/dt-core/migrations/0001_schema.sql` |
| Detect, preview, map, correct, then import | Done | An unfamiliar file was inspected, mapped by hand, previewed and committed. | `crates/dt-core/tests/ingest.rs` `preview_matches_commit_and_saves_nothing` |
| Encodings, delimiters, date and number formats | Done | Unclear day and month order waits for the owner. | `crates/dt-core/tests/ingest.rs` `savings_export_semicolons_windows_1252_day_first` |
| Accepted, rejected and to-review rows shown | Done | Each rejected row carries a reason. | `app/src/lib/files/ReviewSheet.svelte` |
| Fix, use or leave out a row that did not get in | Done | Any column can be typed, also those a short row lacks. The file's own text stays beside the correction, and each decision can be undone. | `crates/dt-core/tests/ingest.rs` `a_rejected_or_held_row_can_be_fixed_skipped_taken_and_undone` |
| Duplicates, safe re-import and undo | Done | The same file is refused; undo removes only that import; an import stopped or cut off by a crash leaves nothing. | `crates/dt-core/tests/ingest.rs` |
| Reusable template for a local bank or POS export | Done | The sample's kiosk terminal is mapped once and reused. | `crates/dt-core/tests/ingest.rs` `an_unfamiliar_layout_imports_through_a_saved_template` |
| Bank, invoice, bill, credit, order, receiving, product and stock files | Done | All are in the sample and import. | `crates/dt-core/tests/ingest.rs` `payables_stock_and_receivables_import` |
| Square sales, items, transfers and fees | Partial | Imports the sample's files. Square publishes no column list, so no header is confirmed against a real export. | [import formats](IMPORT_FORMATS.md) |
| Stripe balance, payouts, refunds, disputes and fees | Partial | Balance columns follow Stripe's report; the other layouts are not confirmed against real exports. | [import formats](IMPORT_FORMATS.md) |
| PDF invoices, processor statements and contracts, checked beside the page | Done | Values carry a page region and can be confirmed or corrected. | `crates/dt-core/tests/ingest_pdf.rs` |
| On-device text recognition of scans | Done | The sample's scanned bill is read on macOS, and on GitHub's Windows machine, with the same amounts. | `crates/dt-core/src/ingest/ocr.rs` |

## Home screen and exceptions

| Feature | Status | Note | Proof |
|---|---|---|---|
| Cash available, money coming, bills due, unexplained money, what to review first | Done | Each figure opens the rows that add up to it. | `crates/dt-core/tests/dashboard.rs` `every_figure_matches_hand_work_and_its_rows` |
| One priority order; resolve, dismiss, snooze, note, reopen | Done | The score states its three parts. | `app/src/sections/moneyin/ExceptionSheet.svelte` |
| Morning brief from the records | Done | Facts and wording are written by rules. | `crates/dt-core/tests/dashboard.rs` `brief_states_the_same_facts_with_rows` |
| Brief worded by the local model when there is one | Done | Three to five sentences, each checked against the brief's facts, else the rule wording and why. Run with Ollama and `qwen3.5:4b` on a Mac. | `crates/dt-core/tests/agent_real.rs` |
| Missing data is said, not shown as zero | Done | | `crates/dt-core/tests/dashboard.rs` `empty_business_shows_unavailable_states` |

## Money in

| Feature | Status | Note | Proof |
|---|---|---|---|
| Money trail from sale or invoice to bank deposit | Done | Arithmetic, source rows, timeline, missing links and confidence. | `app/src/sections/moneyin/Trail.svelte` |
| Grouped, split, partial, many-invoice, late, refunded and disputed money | Done | | `crates/dt-core/tests/matching.rs` |
| Ambiguous matches ranked and left for the owner | Done | The sample's $480 "T ROWAN" stays a proposal. | `crates/dt-core/tests/matching.rs` `an_ambiguous_transfer_waits_for_the_owner` |
| Approve, reject, correct, split and undo, all recorded | Done | | `crates/dt-core/tests/matching.rs` `correct_and_split_keep_every_cent_and_undo_exactly` |
| Rules learned only from approvals, editable and switchable | Done | | `app/src/sections/moneyin/RulesSheet.svelte` |
| Queue for missing and delayed payouts, unmatched transfers, differences, duplicate deposits, refunds, chargebacks and processor mismatches | Done | | `crates/dt-core/tests/matching.rs` `late_payouts_are_delayed_then_missing_by_business_days` |

## Processor fees

| Feature | Status | Note | Proof |
|---|---|---|---|
| Effective rate with its definition, breakdown and history | Done | | `crates/dt-core/tests/fees.rs` |
| New fee names and unusual increases | Done | Finds Harborline's new $24.95 fee and higher rate. | `crates/dt-core/tests/fees.rs` `s09_rate_new_fee_and_contract_difference` |
| Expected rates typed in or read from a contract PDF, compared with charges | Done | | `app/src/sections/fees/ContractSheet.svelte` |
| Compare a competing quote on the real transaction mix | Done | No market rates are built in. | `crates/dt-core/tests/fees.rs` `offers_are_priced_on_the_real_mix_and_exports_are_self_contained` |
| Export a fee review | Done | One HTML file. | `app/src/sections/fees/ReviewSheet.svelte` |

## Cash timing

| Feature | Status | Note | Proof |
|---|---|---|---|
| Calendar of money in and out, confirmed or estimated | Done | | `app/src/sections/cash/Cash.svelte` |
| Collision weeks | Done | | `crates/dt-core/tests/cash.rs` `collision_weeks_run_monday_to_sunday` |
| Outlook with stated, editable assumptions | Done | A scenario, not a promised balance. | `crates/dt-core/tests/cash.rs` `outlook_matches_the_hand_worked_balances` |
| Can we pay this bill on a date, a late customer, costs rising | Done | Asked in forms on the cash screen, or in plain words in an investigation. A question saves no scenario. | `crates/dt-core/tests/cash.rs` `can_we_pay_yes_tight_and_no`, `crates/dt-core/tests/agent_questions.rs` |
| Why sales are up but cash is tight | Done | Start balance plus signed steps equals the end balance. | `crates/dt-core/tests/cash.rs` `bridge_steps_sum_exactly_with_the_remainder_shown` |

## Receivables

| Feature | Status | Note | Proof |
|---|---|---|---|
| Open, partial, overdue and disputed invoices, aging and payment habits | Done | | `app/src/sections/receivables/Receivables.svelte` |
| Matching when the payer's name differs or no reference is given | Done | Suggested first, learned after approval. | `crates/dt-core/tests/matching.rs` `several_invoices_are_suggested_then_learned_from_the_approval` |
| Reminder drafts to edit and export; nothing is emailed | Done | | `crates/dt-core/tests/receivables.rs` `reminders_state_the_facts_and_only_ever_write_a_file` |
| Promises to pay, kept or broken, and the effect of late payment on cash | Done | | `crates/dt-core/tests/receivables.rs` `s06_partial_late_and_broken_promise` |

## Money out

| Feature | Status | Note | Proof |
|---|---|---|---|
| Bills from receipt to approval to bank payment | Done | Approving never pays. | `crates/dt-core/tests/payables.rs` `approval_is_recorded_reversible_and_does_not_pay` |
| Find duplicate bills, double payments, double card charges and unused credits | Done | | `crates/dt-core/tests/payables.rs` `s07a_one_invoice_in_three_files_is_one_duplicate_group` |
| Mark a bill as a copy so it stops counting | Done | The duplicate view keeps one bill and marks the others as copies; it can be undone. | `crates/dt-core/tests/payables.rs` `a_bill_marked_as_a_copy_stops_counting_until_the_mark_is_undone` |
| Purchase order, receiving and bill compared | Done | | `crates/dt-core/tests/payables.rs` `s15_three_way_difference_is_two_bags` |
| Unit price per base unit, pack-size changes and new surcharges | Done | On the sample only the planted flour rise is reported, and the new fuel surcharge is found. | `crates/dt-core/tests/engine_corrections.rs` `the_screens_say_only_what_the_records_support` |
| Supplier price changes on the products affected | Done | With an optional recipe file, each sold item shows its ingredient cost before and now. No cost where the bill's unit cannot be turned into the recipe's. No margin claims. | `crates/dt-core/tests/recipes.rs` `an_ingredient_made_from_a_recipe_is_followed_down` |
| Reorder cash view from stock and sales history | Done | Use of an ingredient is estimated from the recipe file and items sold, or from what was bought when sales explain too little of it. Waste and staff meals are not in the recipe estimate. | `crates/dt-core/tests/recipes.rs` `use_comes_from_items_sold_and_is_priced_by_the_unit_counted` |

## Recurring charges and disputes

| Feature | Status | Note | Proof |
|---|---|---|---|
| Find recurring charges, group name variants, flag increases and trials | Done | | `crates/dt-core/tests/recurring.rs` `s10_increase_variants_trial_and_next_dates` |
| Next charge, renewal calendar, contract dates, and owner's mark | Done | No claim about use of a product. | `app/src/sections/subscriptions/Subscriptions.svelte` |
| Chargeback case with evidence, missing items and deadline | Done | Delivery proof and messages are files you attach. | `crates/dt-core/tests/chargebacks.rs` `s12_evidence_deadline_and_what_is_missing` |
| Export an evidence packet | Done | A zip to submit by hand. | `crates/dt-core/tests/chargebacks.rs` `attaching_and_detaching_a_file_and_exporting_the_packet` |

## Investigations

| Feature | Status | Note | Proof |
|---|---|---|---|
| Evidence-led answers by built-in rules, with amounts, sources and a next step | Done | The brief's example questions were all answered without a model. | `crates/dt-core/tests/agent.rs`, `crates/dt-core/tests/agent_sample.rs` |
| Plain questions about paying, what-ifs, chasing, doubled bills, why cash is tight, what was spent, how long the cash lasts and what stock to order | Done | Understood by a fixed table of words, so unusual phrasing may not be. It then says so and gives examples. | `crates/dt-core/tests/agent_plan.rs`, `crates/dt-core/tests/agent_questions.rs` |
| Says what data is missing | Done | | `crates/dt-core/tests/agent.rs` `empty_data_says_what_to_import_instead_of_zero` |
| Read-only tools; a change needs approval and is logged | Done | | `crates/dt-core/tests/agent.rs` `tools_can_read_views_and_nothing_else` |
| Free local model on demand, checked against the records, then unloaded | Done | Run with Ollama and `qwen3.5:4b` on a Mac: started for the question, stopped mid-answer, started again and unloaded. Not run on Windows. | `crates/dt-core/tests/agent_real.rs` |

## Look and interaction

| Feature | Status | Note | Proof |
|---|---|---|---|
| Visual style and motion of the reference video | Done | Judged by eye, side by side with stills from the film. | [design notes](DESIGN.md) |
| Shared-element transitions from figure to evidence | Done | A sheet grows from the figure, card or row that opened it and returns to it. Stepped through frame by frame in WebKit. | `app/src/lib/design/motion.ts` |
| Category color carried through screens, and customizable | Done | Opening a category tints its chart, panel and rail marker in both themes. Status colors stay their own. | `app/src/sections/settings/CategoriesSheet.svelte` |
| Light and dark, reduced motion, keyboard use, resizing | Done | Every section and sheet was opened by keyboard; with reduced motion nothing travels; the smallest window scrolls as one column. | `app/src/lib/design/keyboard.ts` |
| Automated interface tests | Done | Chromium and WebKit, against the engine on a temporary database. The installed app is driven through every section by the installer workflow. | `app/tests/` |

## Data safety, sample, website

| Feature | Status | Note | Proof |
|---|---|---|---|
| Account and card numbers masked before storage | Done | | `crates/dt-core/tests/ingest.rs` `card_and_account_numbers_never_reach_disk` |
| Encrypted backup, restore, export and delete a business | Done | | `crates/dt-core/tests/portability.rs` |
| Sample business with every planted problem, loaded through the normal import | Done | 48 files. | `crates/dt-core/tests/sample_business.rs` |
| Sample tour | Done | Nineteen stops. | `app/src/lib/tour/Tour.svelte` |
| Figures checked apart from the engine | Done | See [testing](TESTING.md). | `scripts/verify_sample.py` |
| Public explanation website | Done | At [deposittrail.vercel.app](https://deposittrail.vercel.app), checked there in two browser engines at desktop and phone widths. | `site/README.md` |
