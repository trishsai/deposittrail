# Testing

## Run everything

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/verify_sample.py
python3 scripts/check_docs.py
python3 scripts/third_party.py --check
cd app && npm ci && npm run check && npm run format:check && npm run build
cd app && npx playwright install chromium webkit && npm test
```

[The check workflow](../.github/workflows/check.yml) runs the Rust and interface checks on
macOS and Windows, the document check on one of them, and the interface tests in WebKit on macOS
and in Chromium on Windows.

The first build takes several minutes. `cargo test` needs no network and no local model.

## What each suite proves

Files are in `crates/dt-core/tests/` unless a path is given.

| Suite | What it proves |
|---|---|
| `contract.rs` | Every operation dispatches, and the TypeScript types match the Rust types. |
| `foundation.rs` | The schema, businesses, settings, the activity log and jobs. |
| `ingest.rs`, `ingest_numbers.rs` | Each CSV layout, encodings, dates and numbers, rejected rows, repeat imports, templates, undo and masking. Expected values are worked out from the input beside them, or built from known parts for random inputs. |
| `ingest_pdf.rs` | Text positions, fields, confirmation, page pictures and text recognition of a scan. |
| `matching.rs`, `matching_properties.rs` | Matching, grouped and split money, ambiguity, decisions, rules and exceptions, worked out by hand. Random cases check that no cent is created or lost and that undo restores the earlier state. |
| `dashboard.rs` | Every home-screen figure by hand, and the rows behind each. |
| `cash.rs` | Forecast, calendar, scenarios, can-we-pay and the cash bridge. |
| `fees.rs`, `payables.rs`, `receivables.rs`, `recurring.rs`, `chargebacks.rs`, `categories.rs`, `categories_smoke.rs`, `transactions.rs` | The named part of the product, mostly on the planted scenarios. |
| `recipes.rs` | Recipe files, how much of an ingredient is used, and its cost in each item sold. |
| `engine_corrections.rs` | Faults found in review, each kept as a case with the figures worked out by hand. |
| `agent.rs` | The rule-based investigator, the read-only tools and owner approval. |
| `agent_plan.rs`, `agent_questions.rs`, `agent_sample.rs` | How a plain question is understood, that near misses go to the right answer or are declined, the figures in the answers, and the brief's questions on the sample. |
| `agent_model.rs`, `brief_model.rs` | The model's part against a stand-in runtime that answers as each test scripts, including answers a real model must not get away with. |
| `portability.rs`, `files_private.rs` | Backup, restore, export, deletion and file permissions. |
| `sample.rs`, `sample_business.rs` | The sample loader and tour, and the whole product on the sample through operations only. |
| `stable_order.rs` | Two runs over the same data return the same bytes from every read-only operation. |
| `licences.rs` | The license texts of the packages travel with the app. |
| `crates/dt-cli/tests/call.rs` | The command line tool passes operations and errors through. |
| `crates/dt-sample/src/tests.rs` | The same seed writes the same bytes, the committed sample files are current, and planted amounts add up. |
| `app/src-tauri/src/paths.rs` | The window can name only files you picked or dropped. |

Small unit tests also sit beside the code they cover.

## Interface tests

Files are in `app/tests/`. `npm test` builds the interface and the bridge, serves them, and drives
the screens in Chromium and WebKit. Each test gets its own copy of a temporary database. Figures
are checked against `sample-data/expected-facts.json`, and a test fails on any page error,
console error or unexpected refusal from the engine. A stand-in answers as the local model; no
real model is started. `DT_BRIDGE=<path>` uses a bridge that is already built.

| File | What it proves |
|---|---|
| `first-run.spec.ts` | The sample loads with its own figures and each tour stop opens the right place. |
| `own-files.spec.ts` | Creating a business, correcting a column, importing, finding a rejected row and undoing. |
| `money-trail.spec.ts`, `review-queue.spec.ts` | Following, linking and approving money, undoing, and working the review queue. |
| `fees.spec.ts`, `cash.spec.ts` | The fee screen, what-ifs, "Can we pay this?" and the cash bridge. |
| `receivables.spec.ts`, `bills.spec.ts`, `recurring-disputes.spec.ts` | Reminders and promises, duplicate bills and categories, repeating charges and dispute packets. |
| `search.spec.ts`, `settings.spec.ts` | Search by keyboard; theme, color, backup, delete and restore. |
| `investigator.spec.ts` | The questions with no model, invented or reversed statements left out, instructions planted in a bank line, stopping, and a model that dies. |
| `rough.spec.ts` | An import stopped or cut off, hurried clicks, an empty business, extreme values and damaged files. A 200 MB file runs with `DT_BIG=1`. |
| `a11y.spec.ts` | Each section, and the sheets one press from it: names, one heading, focus in and back, everything reached by Tab, and nothing traveling with reduced motion. |

## The installed app

The files in `app/tests/installed/` use the app itself, not a browser. The
[installer workflow](PACKAGING.md) runs them on GitHub's Windows and Mac machines after installing
each installer: load the sample, open every section in light and dark, close the app, open it again
and find the records. The Windows one also asks a question and measures the time between frames.
Screen pictures are kept with each run.

## How the sample's figures are checked apart from the engine

1. The generator (`crates/dt-sample`) keeps its own ledger and writes
   `sample-data/expected-facts.json` from it. It does not use `dt-core`.
2. `scripts/verify_sample.py` reads the raw CSV files with the Python standard library, adds them
   up again and compares the results with those facts. It shares no code with the generator or
   the product.
3. `sample_business.rs` imports the files into the product and compares what the product says
   with the same facts.

The Python check covers the CSV files, not the contents of the PDF files.

## Runs by hand

| Run | Command | Needs |
|---|---|---|
| A real local model | `cargo test -p dt-core --test agent_real -- --ignored --nocapture` | Ollama, a model and several gigabytes of memory; see the file's header. |
| 50,000 transaction matching time | `cargo test --release -p dt-core --test matching_properties -- --ignored --nocapture` | |
| Recurring detection time | `cargo test --release -p dt-core --test recurring_timing -- --ignored --nocapture` | |
| 200,000 row import | `cargo test --release -p dt-core --test ingest -- --ignored --nocapture` | |
| The desktop app's start, memory and frames | `python3 scripts/perf/run.py build`, then `measure` ([how](PERFORMANCE.md)) | A Mac and 3 GB free. |
| Operation timings | `cargo run --release -p dt-cli -- bench-synthetic <work folder>` | Free disk space. |
| Website | `cd site && npm ci && npm run build && npm run check` | Playwright's browsers. |

## What is not tested

- File dialogs, dropping files and printing in the installed app, by a script. They were tried by
  hand on a Mac where [packaging](PACKAGING.md) says so.
- Appearance. Pictures of every section and sheet were reviewed by eye in both themes and at
  several window sizes, but no test fails when one changes.
- Sheets opened from inside another sheet, and use with a screen reader by a person.
- Installing and using the app by hand on a real Windows computer.
- Real exports from Square, Stripe or a bank. The inputs are made for the tests.
- A real local model, in the normal test run.
- Text recognition quality beyond the sample's scan and the test pages.
- A security review by anyone outside the project.
