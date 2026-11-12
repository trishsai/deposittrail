# DepositTrail

A desktop app for Mac and Windows that follows a small business's money from each sale to the
bank, and shows what needs attention. It is for owners of local businesses who take cards,
invoice customers and pay suppliers, and are not accountants. Your records stay on your
computer. The [website](https://deposittrail.vercel.app) shows it in pictures, and the
[release](https://github.com/trishsai/deposittrail/releases/tag/v0.1.0) has an 82-second film.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.webp">
  <img alt="The home screen with the sample business: cash available, money on its way, bills due and items to review" src="docs/images/overview-light.webp">
</picture>

## What it answers

- How much cash do the latest bank records show?
- Which sales, payouts and invoices have not reached the bank?
- What makes up this deposit, to the cent?
- What must be paid soon, and which weeks are tight?
- What do the card processors really charge, and what changed?
- Which bills look doubled, which prices rose and which subscriptions cost more?
- What is missing to answer this card dispute?
- Can we pay this supplier on Friday? What if our biggest client pays two weeks late?

![The money trail of one deposit, from sales through fees to the bank](docs/images/money-trail.webp)

![Processor fees: effective rate, breakdown and changes](docs/images/fees.webp)

![The cash calendar and outlook, with a tight week](docs/images/cash.webp)

## Get it

Download from the [Releases page](https://github.com/trishsai/deposittrail/releases): a `.dmg`
for Mac (macOS 13 or later) or a setup `.exe` for Windows. Each has a `.sha256` file beside it.
The installers are not signed, so your system warns you the first time.

**Mac**

1. Open the `.dmg` and drag DepositTrail to Applications.
2. Open DepositTrail. macOS says it cannot check it. Close that message.
3. Open System Settings, then Privacy & Security. Scroll to Security, click **Open Anyway**
   beside DepositTrail and confirm.

**Windows**

1. Run the setup `.exe`.
2. If "Windows protected your PC" appears, click **More info**, then **Run anyway**.
3. Finish the setup and open DepositTrail from the Start menu.

## Try the sample business

On the welcome screen, choose the sample: a made-up bakery with a year of records and seventeen
planted problems. It imports 48 files, which can take up to a minute on a slow computer. The
tour shows where to look. More in [the sample business](docs/SAMPLE_BUSINESS.md).

## Build from source

Needs stable Rust (1.90 or later) and Node with npm.

```sh
cd app
npm ci
npm run tauri dev      # run the app
npm run tauri build    # build an installer for this computer
```

To run the interface in a browser for development, start the bridge from the repository root
with `cargo run -p dt-bridge -- --db target/bridge-data`, then `npm run dev` in `app/` and open
`localhost:1420`. The bridge is not part of the app; do not use it with real records.

## Check it

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/verify_sample.py
python3 scripts/check_docs.py
cd app && npm run check && npm run build && npx playwright install chromium webkit && npm test
```

See [testing](docs/TESTING.md).

## Feature status

A summary of [the full list](docs/FEATURES.md).

| Area | Status | What is missing or unchecked |
|---|---|---|
| Import (CSV and PDF) | Partial | Square and Stripe layouts not confirmed against real exports. |
| Home screen, brief and review queue | Done | |
| Money in: trail, matching, approval, undo | Done | |
| Processor fees and quotes | Done | |
| Cash calendar, outlook and questions | Done | |
| Customer invoices and reminders | Done | |
| Supplier bills, prices and reorder costs | Done | |
| Recurring charges and disputes | Done | |
| Investigations | Done | The local model is optional; it was run on a Mac, not on Windows. |
| Look, motion and accessibility | Partial | Not yet tried with a screen reader by a person. |
| Backup, export and deletion | Done | |
| Speed and memory | Done | Large histories were measured on a Mac only; see [performance](docs/PERFORMANCE.md). |
| Installers | Partial | Unsigned, and Windows not yet tried on a real computer; see [packaging](docs/PACKAGING.md). |

## Privacy

- No account, no server, no analytics, no update checks.
- Records and imported files stay in your user folder. Account and card numbers are cut to the
  last four digits.
- A local model, if you install one, is reached only on this computer.
- The working database is not encrypted: turn on FileVault or BitLocker.
- Backups are encrypted with your passphrase; exports are not.

Details in [privacy](docs/PRIVACY.md) and [security](SECURITY.md).

## Limits

- It is not accounting or tax software, and it does not move money or send email.
- It reads files you export; it does not connect to banks or processors.
- Figures are in the business's own currency; amounts in other currencies are not converted.
- Spreadsheet (`.xlsx`) files must be saved as CSV first.
- Forecasts and scenarios are estimates from stated assumptions.
- A match it proposes is yours to decide.

## Documentation

- [Feature status](docs/FEATURES.md)
- [Sample business](docs/SAMPLE_BUSINESS.md)
- [Import formats](docs/IMPORT_FORMATS.md)
- [Architecture](docs/ARCHITECTURE.md), [database schema](docs/SCHEMA.md), [API and figure definitions](docs/API.md)
- [Testing](docs/TESTING.md), [performance](docs/PERFORMANCE.md), [packaging](docs/PACKAGING.md), [design notes](docs/DESIGN.md)
- [Privacy](docs/PRIVACY.md), [security](SECURITY.md), [third-party software](THIRD_PARTY.md)
- [Contributing](CONTRIBUTING.md), [changelog](CHANGELOG.md)

## License

[MIT](LICENSE).
