# Sample business: Juniper Street Bakehouse

A made-up neighbourhood bakery with two counters (Juniper Street and Dockside Kiosk). Every
person, company and account number here is invented. Square and Stripe appear only as export
file formats and with their published standard rates. Harborline Merchant Services and all of
its fees are fictional.

"Today" is Thursday December 17, 2026. History starts December 15, 2025.

The files are written by `crates/dt-sample`. The same seed gives the same bytes:

```
cargo run -p dt-sample -- sample-data          # rewrite this folder
python3 scripts/verify_sample.py               # re-add the CSV files without any Rust
```

## Files

| File | What it is |
| --- | --- |
| `bank/checking-4417.csv` | Checking account. Contains one line of export noise and one row written twice |
| `bank/savings-9082.csv` | Savings account: semicolons, Windows-1252, day/month/year, `1.234,56` |
| `bank/card-3306.csv` | Business card |
| `square/transactions.csv`, `items.csv`, `transfers.csv` | Square sales, sales by item and transfers to the bank |
| `stripe/balance.csv`, `payouts.csv`, `refunds.csv`, `disputes.csv` | Stripe online and catering orders |
| `harborline/batches-YYYY-MM.csv` | Kiosk terminal, in its own layout. Map it once and save the template |
| `harborline/statement-YYYY-MM.pdf` | Monthly statements, December 2025 to November 2026. Their sales are the same ones as in the CSV; only the monthly fees are new |
| `harborline/pricing-schedule.pdf` | The agreed Harborline prices |
| `invoices/customer-invoices.csv` | Wholesale invoices, as the invoicing tool records them |
| `invoices/INV-*.pdf` | Two invoices as documents (not imported by the sample loader) |
| `bills/vendor-bills.csv`, `vendor-bill-lines.csv`, `vendor-credits.csv` | Supplier bills, their lines and one credit |
| `purchasing/purchase-orders.csv`, `receiving.csv` | What was ordered and what arrived |
| `catalog/products.csv`, `inventory-counts.csv` | Products and two stock counts |
| `catalog/recipes.csv` | What goes into each thing sold. Counter sales only account for part of what the bakery buys |
| `pdf/cascade-flour-dec.pdf`, `pdf/scan_0047.pdf` | The same supplier bill, saved twice |
| `pdf/northbank-nd-7790.pdf` | A scanned bill: a picture only, so it needs text recognition |
| `evidence/` | Invoice, receipt and notice for the open dispute. There is no proof of delivery |
| `malformed/` | Files that should be refused or flagged |
| `expected-facts.json` | What is true about all of the above, in whole cents |

Exports run through the morning of December 17, so there are no card sales dated that day.

## Scenarios

| ID | What to look for |
| --- | --- |
| S01 | Square and Stripe days that add up to the deposit exactly |
| S02 | Tips and tax inside Square days; a $48.60 refund on Nov 18 for a sale paid out on Nov 12 |
| S03 | A Stripe payout sent Dec 11 that reached the bank Dec 16 instead of Dec 14 |
| S04 | The Square transfer for Saturday Dec 12 that never reached the bank |
| S05 | Fernhill Hotel's $3,417.75 on Dec 9 pays INV-1048, INV-1051 and INV-1053 |
| S06 | Alder & Pine paid $600 of $1,180; Marigold's $2,460 is overdue and a promise was missed |
| S07a | Cascade bill CF-20931 arrives as two PDFs and as "CF 20931" in the bill list |
| S07b | Northbank bill ND-7716 ($642.80) paid on Nov 24 and again on Dec 1 |
| S07c | A $212 Cascade credit (CM-118) never used |
| S08 | Bread flour stays $28.50 a sack while the sack shrinks from 50 lb to 44 lb |
| S09 | Harborline charges 2.95% instead of 2.75% in November and adds a $24.95 fee |
| S10 | Loafly goes from $49 to $64; ProofBox turns a $1 trial into $19 a month |
| S11 | Payroll, rent, suppliers and sales tax all fall between Dec 28 and Jan 3 |
| S12 | A $386 dispute due Dec 22 with no proof of delivery, and an older one that was won |
| S13 | "T ROWAN" $480 fits two different invoices, so the owner has to choose |
| S14 | The Nov 6 Square deposit posted again on Nov 9 |
| S15 | 40 sacks ordered, 38 received, 40 billed |
| S16 | The messy bank files described above |
| S17 | The scanned Northbank bill for $1,418, due Dec 29 |

## How the forecast facts are worked out

The `forecast` section starts from the checking balance on Dec 17, counts open invoices on
their due date and payouts already on their way, and subtracts listed bills and regular
charges. It does **not** count the missing Square transfer, overdue invoices, money already in
the bank against invoices not yet marked paid, or sales not made yet. On those terms the lowest
balance is $600 in the week of Dec 28, and it goes below zero if Fernhill pays INV-1059 two
weeks late.

## Where the formats come from

- Square rate: <https://squareup.com/help/us/en/article/5068-learn-about-square-s-fees>
- Stripe rate and dispute fee: <https://stripe.com/us/payments/pricing>
- Stripe balance columns follow the itemized balance report:
  <https://docs.stripe.com/reports/report-types/balance>
- Square does not publish a column list for its exports, and Stripe's payout, refund and
  dispute dashboard exports were not confirmed against documentation. Those headers are our
  best reading of them and should be checked against real exports.
