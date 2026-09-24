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
  rasters), `exports/`, `safety/` (copies made before a restore), `sample/` (generated sample
  files). Owner-only permissions on macOS. Only `pages/` and `exports/` are
  ever served to the interface.

## How figures stay traceable

Every figure has a `ref` (open a record) or a `drill` (`{op, args}`, normally `rows_query` with
a `RowSet`). The page `total` of a drill equals the figure. Each row lists `SourceRef`s, built
with `shared::source_refs`. The module that computes a figure also returns its rows.

Missing data is `Avail::not_available` with what to import, never zero.

## Where things are

Paths are under `crates/dt-core/src/` unless they start with `crates/` or `app/`.

| Part | Files |
|---|---|
| Import, PDF, text recognition, templates | `ingest/` |
| Sample business | `crates/dt-sample/`, `sample.rs` |
| Matching, rules, exceptions | `matching.rs` and `matching/`, `rules.rs`, `exceptions.rs` and `exceptions/` |
| Fees, receivables, payables, recipes, recurring charges, disputes, categories | `fees.rs`, `receivables.rs`, `payables.rs`, `recipes.rs`, `recurring.rs`, `chargebacks.rs`, `categories.rs` |
| Cash, home screen, brief, transactions and search | `cash/`, `dashboard.rs`, `brief.rs`, `transactions.rs` |
| Investigator | `agent/` |
| Backup, export, deletion | `portability/` |
| Wire types and the operation list | `api/types/`, `api/ops/mod.rs` |
| Interface | `app/src/` (`sections/` by screen, `lib/` shared) |
| Desktop shell | `app/src-tauri/` |
| Tools | `crates/dt-bridge` (development only), `crates/dt-cli` |

After an import or its undo, `pipeline::after_import` applies category rules, detects recurring
charges, matches and rebuilds the exception queue. Each step is safe to run again. Undo first
calls `matching::forget_records` for the records it is about to delete.

## Changing things

- A schema change is a new file in `crates/dt-core/migrations/` (next number) plus one line in
  `migrations.rs`. Never edit a migration that has shipped.
- A new operation is one line in `api/ops/mod.rs` and a row in [API.md](API.md).
- After changing wire types run `UPDATE_TYPES=1 cargo test -p dt-core --test contract` and
  commit `app/src/lib/api/types.ts`.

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

Account numbers are stored as last four digits and card numbers are redacted on import. The content security policy allows no remote origin; the only permissions are the
app's own four commands and basic window controls. The live database is not encrypted by the
app: it relies on FileVault or BitLocker. Backups are passphrase-encrypted.
