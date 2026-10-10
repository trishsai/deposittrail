# The sample business

Juniper Street Bakehouse is a made-up bakery-café with two counters, Juniper Street and
Dockside Kiosk. Every person, company and account number in it is invented. Square and Stripe
appear only as export file formats and with their published standard rates. Harborline Merchant
Services and all of its fees are fictional.

It takes card sales through Square, online and catering orders through Stripe, and kiosk sales
through Harborline, and invoices cafés and a hotel. It has a checking account, a savings account
and a business card. "Today" is fixed at Thursday, December 17, 2026. History starts on
December 15, 2025.

## Open it

Choose the sample on the welcome screen. The app writes the files into its data folder and
imports them through the same steps your own files go through. This takes a while: there are 48
files. The tour in the app walks through the situations below.

## What is planted, and where to see it

| ID | What happened | Where in the app |
|---|---|---|
| S01 | Square and Stripe days that add up to the deposit exactly. Open the Sep 15 Square transfer. | Money in |
| S02 | Tips and tax inside Square days. A $48.60 refund on Nov 18 for a sale paid out on Nov 12 comes out of the later transfer. | Money in |
| S03 | A Stripe payout sent Dec 11 reached the bank on Dec 16, not Dec 14. | Money in |
| S04 | The Square transfer for Saturday Dec 12 ($2,148.42) is not in the bank. | Money in |
| S05 | Fernhill Hotel's $3,417.75 on Dec 9 pays INV-1048, INV-1051 and INV-1053. | Receivables |
| S06 | Alder & Pine paid $600 of $1,180. Marigold Market's $2,460 is overdue and a promise to pay on Dec 11 was missed. | Receivables |
| S07a | Cascade Flour bill CF-20931 arrives as two PDFs and as "CF 20931" in the bill list. | Money out |
| S07b | Northbank Dairy bill ND-7716 ($642.80) was paid on Nov 24 and again on Dec 1. | Money out |
| S07c | A $212 Cascade Flour credit, CM-118, was never used. | Money out |
| S08 | Bread flour stays $28.50 a sack while the sack shrinks from 50 lb to 44 lb. | Money out |
| S09 | Harborline charges 2.95% instead of 2.75% in November and adds a $24.95 fee. | Fee X-ray |
| S10 | Loafly goes from $49 to $64. ProofBox turns a $1 trial into $19 a month. | Subscriptions |
| S11 | Payroll, rent, suppliers and sales tax all fall between Dec 28 and Jan 3. | Cash calendar |
| S12 | A $386 dispute due Dec 22 has no proof of delivery. An older dispute was won. | Disputes |
| S13 | "T ROWAN" $480 fits two invoices, so you choose. | Money in |
| S14 | The Nov 6 Square deposit is posted again on Nov 9. | Money in |
| S15 | 40 sacks ordered, 38 received, 40 billed. | Money out |
| S16 | Messy bank files: semicolons, Windows-1252 and day-first dates in savings; a broken row and a repeated row in checking. | Records and imports |
| S17 | A scanned Northbank bill for $1,418, due Dec 29. It needs text recognition. | Money out |

## The files

They are in [`sample-data/`](../sample-data/README.md), which describes each one.
`sample-data/expected-facts.json` holds what is true about them, in whole cents.

If the computer has no text recognition, the loader skips the scanned bill and S17 is absent.

## The forecast figures

The forecast facts start from the checking balance on Dec 17, count open invoices on their due
date and payouts already on their way, and subtract listed bills and regular charges. They leave
out the missing Square transfer, overdue invoices, money already in the bank against invoices
not yet marked paid, and sales not yet made. On those terms the lowest balance is $600 in the
week of Dec 28, and it goes below zero if Fernhill pays INV-1059 two weeks late. The app's own
outlook uses different, stated assumptions (for example sales estimated from history), so its
figures differ.

## Generate the files again

```sh
cargo run -p dt-sample -- sample-data     # rewrite the folder
python3 scripts/verify_sample.py          # re-add the CSV files without any Rust
```

The same seed writes the same bytes, and a test fails if the committed files are out of date.
Another seed changes the everyday figures but not the planted situations:
`cargo run -p dt-sample -- <folder> <seed>`.
