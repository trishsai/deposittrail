# Architecture

```
app/ (Svelte 5, only formats)        crates/dt-cli (headless)
      │ call(op, args)                        │
      ├── Tauri: app/src-tauri `call` ────────┤
      └── browser: crates/dt-bridge (dev) ────┤
                                              ▼
                    dt_core::api::dispatch(ctx, op, args)
                                              ▼
              domain modules ── SQLite (WAL) ── data directory
                     ▲
        crates/dt-sample (writes fictional source files only)
```

- All money logic is in `dt-core`. The interface never adds, subtracts or derives an amount.
- `dispatch` is the only surface. Tauri adds native dialogs, file reveal and the `dtfile:`
  scheme (page images). The bridge is for development and tests and is never bundled.
- Wire types live in `dt-core/src/api/types`; `app/src/lib/api/types.ts` is generated from them
  and a test fails when it is stale. The registry `api/ops/mod.rs` already lists every op.
- One writer connection and a small pool of read-only connections (`db.rs`).
- Long work is a job (`jobs.rs`): start returns `job_id`, `job_get` polls.
- `business::as_of` is the only source of "today". Analysis takes `as_of` as a parameter.
- Data directory: `deposittrail.sqlite`, `files/` (imported originals), `pages/` (PDF
  rasters), `exports/`. Owner-only permissions on macOS. Only `pages/` and `exports/` are
  ever served to the interface.

## How figures stay traceable

Every figure has a `ref` (open a record) or a `drill` (`{op, args}`, normally `rows_query` with
a `RowSet`). The page `total` of a drill equals the figure. Each row lists `SourceRef`s, built
with `shared::source_refs`. The module that computes a figure also returns its rows.

Missing data is `Avail::not_available` with what to import, never zero.

## Calls between packages

| Call | Caller | Implementer |
|---|---|---|
| `pipeline::after_import(ctx, business)` | A (commit, undo), B | runs the four below |
| `categories::apply_rules(conn, business)` | pipeline | D |
| `recurring::detect(conn, business)` | pipeline | D |
| `matching::run(conn, business)` | pipeline | C |
| `exceptions::regenerate(conn, business)` | pipeline | C |
| `matching::forget_records(conn, business, refs)` | A (undo, before deleting) | C |
| `ingest::import_file(ctx, business, path, kind, options)` | B, `dt-cli` | A |
| `{matching,fees,categories,receivables,payables,recurring}::rows(conn, req)` | `transactions::rows_query` (E) | C, D |

`after_import` skips steps that are not implemented, so packages can land in any order.

## Module ownership

Paths are under `crates/dt-core/src/` unless they start with `crates/` or `app/`.

| Package | Files it owns |
|---|---|
| A: ingestion, PDF, OCR, templates | `ingest/{mod,detect,csv,mapping,normalize,pdf,ocr,profiles}.rs`, `api/types/imports.rs`, `crates/dt-core/tests/ingest*.rs` |
| B: sample business | `crates/dt-sample/**`, `sample.rs`, `crates/dt-core/tests/sample*.rs` |
| C: matching, exceptions, rules, money-in | `matching.rs`, `exceptions.rs`, `rules.rs`, `api/types/money_in.rs`, `crates/dt-core/tests/matching*.rs` |
| D: fees, receivables, payables, recurring, chargebacks, categories | `fees.rs`, `receivables.rs`, `payables.rs`, `recurring.rs`, `chargebacks.rs`, `categories.rs`, `api/types/{fees,receivables,payables,recurring,chargebacks,categories}.rs`, `crates/dt-core/tests/{fees,receivables,payables,recurring,chargebacks,categories}*.rs` |
| E: cash, dashboard, brief, bridge, transactions and search | `cash/*.rs`, `dashboard.rs`, `brief.rs`, `transactions.rs`, `api/types/{cash,dashboard,transactions}.rs`, `crates/dt-core/tests/{cash,dashboard,transactions}*.rs` |
| F: agent, portability, settings, security | `agent/*.rs`, `portability/*.rs`, `audit.rs`, `settings.rs`, `api/types/agent.rs`, `app/src-tauri/**`, `crates/dt-core/tests/{agent,portability}*.rs` |
| Interface | `app/src/**` except `app/src/lib/api/`, `app/public`, `app/index.html` |
| Shared (architect) | `lib.rs`, `error.rs`, `money.rs`, `dates.rs`, `db.rs`, `migrations.rs`, `jobs.rs`, `context.rs`, `shared.rs`, `pipeline.rs`, `business.rs`, `api/{mod.rs,ops/,types/{mod,common,business}.rs}`, `app/src/lib/api/client.ts`, `crates/dt-core/tests/{contract,foundation}.rs`, `crates/dt-bridge`, `crates/dt-cli` |

### Rules for working in parallel

- Shared files take small additive edits only.
- Schema changes are a new file in `migrations/` (next number) plus one line in
  `migrations.rs`. Say so before taking a number. Never edit 0001 or 0002 once data exists
  that you want to keep.
- After changing types run `UPDATE_TYPES=1 cargo test -p dt-core --test contract` and commit
  `types.ts` with your types file. The generator reads everyone's types, so if another package
  has uncommitted type changes, the next regeneration settles it.
- All packages share the `dt-core` crate: do not leave it failing to compile.
- Add dependencies with `cargo add -p <crate>`; `csv`, `encoding_rs`, `strsim`, `ureq`,
  `argon2`, `chacha20poly1305`, `zip` and `getrandom` are already pinned in the workspace
  (`name.workspace = true`).

## Things that are easy to get wrong

- Imported records require `source_row_id`. Deleting a batch's `source_rows` cascades to its
  records. Customers, vendors, products and accounts are not removed that way.
- `source_files` is unique on (business, sha256): re-importing after an undo reuses the row.
- A processor's card sales must produce a `charge` balance entry and any fee rows; the fee rate
  divides by those entries.
- `match_members`, citations and exception subjects point at records by (kind, id) without a
  foreign key. Ids are never reused.
- `Db::write` must not be nested, and `JobHandle::progress` writes.
- Opening a data directory marks unfinished jobs as interrupted, so do not point the CLI at a
  directory the app is using during an import.

## Security

Account numbers are stored as last four digits and card numbers are redacted on import
(package A). The content security policy allows no remote origin; the only permissions are the
app's own four commands and basic window controls. The live database is not encrypted by the
app: it relies on FileVault or BitLocker. Backups are passphrase-encrypted (package F).
