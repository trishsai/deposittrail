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
```

[The check workflow](../.github/workflows/check.yml) runs the Rust and interface checks on
macOS and Windows, and the document check on one of them.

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
| `agent.rs` | The rule-based investigator, the read-only tools and owner approval. |
| `agent_model.rs` | The model's part against a stand-in runtime that answers as each test scripts, including answers a real model must not get away with. |
| `portability.rs`, `files_private.rs` | Backup, restore, export, deletion and file permissions. |
| `sample.rs`, `sample_business.rs` | The sample loader and tour, and the whole product on the sample through operations only. |
| `crates/dt-sample/src/tests.rs` | The same seed writes the same bytes, the committed sample files are current, and planted amounts add up. |
| `app/src-tauri/src/paths.rs` | The window can name only files you picked or dropped. |

Small unit tests also sit beside the code they cover.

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
| Operation timings | `cargo run --release -p dt-cli -- bench-synthetic <work folder>` | Free disk space. |
| Website | `cd site && npm ci && npm run build && npm run check` | Playwright's browsers. |

## What is not tested

- The screens. There are no automated interface tests: `npm run check` checks types only.
- Appearance, motion, reduced motion, keyboard use and window resizing.
- Installing and using the app by hand on Windows. The installer workflow only opens it on
  GitHub's machine.
- Real exports from Square, Stripe or a bank. The inputs are made for the tests.
- A real local model, in the normal test run.
- Text recognition quality beyond the sample's scan and the test pages.
- A security review by anyone outside the project.
