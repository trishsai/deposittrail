# Import formats

What DepositTrail reads, how it recognizes each file, and what it does when something is unclear.
Code: `crates/dt-core/src/ingest/`.

## Where the header names come from

Stripe publishes its report columns. Square does not publish a column reference, so the Square
names below come from community reports and have not been checked against a live account. Every
column can be remapped by hand, and a mapping can be saved as a template.

| Export | Source |
|---|---|
| Stripe balance and payout reports | https://docs.stripe.com/reports/report-types/balance, https://docs.stripe.com/reports/payout-reconciliation |
| Stripe payments export (dashboard) | https://support.stripe.com/questions/exporting-payment-data; header list seen in https://github.com/davdiv/comptesperance/pull/40 |
| Square transactions | https://community.squareup.com/t5/General-Discussion/Exporting-ALL-data-from-reports/td-p/651428, https://github.com/ksfraser/FA_ImportSquareUp |
| Square transfers and deposits | https://squareup.com/help/us/en/article/3813-view-and-correlate-deposits |
| Square reports in general | https://squareup.com/help/us/en/article/8362-print-export-or-email-your-reports |

Stripe payouts, refunds and disputes exports, and the bank, billing and stock layouts, use common
column names rather than one published specification.

## Reading a file

- Text encodings: UTF-8 (with or without a byte order mark), UTF-16, Windows-1252.
- Delimiters: comma, semicolon, tab, vertical bar. Quoted fields may contain new lines.
- Rows above the header are skipped. Summary and total lines are skipped.
- Line endings: LF, CRLF and a lone CR read the same. A row number is the 1-based line of the
  original file on which the record starts, header and preamble lines included.
- Numbers: `1,234.56`, `1.234,56`, currency signs, parentheses and trailing minus. Money is held
  as whole minor units.
- Dates: year first, month names, or numeric. If every date in a file could be read both as
  day/month and month/day, the rows wait for review until an order is chosen. Stripe times in UTC
  are converted to the business time zone.
- Spreadsheet files (`.xlsx`) are refused; save as CSV first. Limits: CSV 512 MB, PDF 40 MB and
  50 pages. UTF-16 files are limited to 64 MB.

## What happens to each row

| Outcome | Meaning |
|---|---|
| accepted | A record was created. It points back to the file, row and original text. |
| needs review | Something is ambiguous or unsure. No record is created. |
| rejected | The row could not be read. The reason is kept. |
| duplicate | The same record was already imported. |
| skipped | Not a record, for example a total line. |

The same file (SHA-256) cannot be imported twice unless the first import is undone. Overlapping
exports are matched row by row on the values that identify a record; identical rows within one
file are counted by position, so two real identical payments both survive. Vendor bills with a
differently written number are kept, so duplicate detection can flag them.

Card numbers that pass the Luhn check and have a card network prefix are masked, and account
numbers cut to their last four digits, before anything is written. A PDF cannot be rewritten, so
one that shows a full card number is refused.

Card sales create a `charge` balance entry and fee rows. Fees are not taken from the Stripe
disputes export, only from balance data, so a dispute fee is counted once. Payouts come from
transfer, payout and balance files; when a file has no arrival date, the next weekday is assumed.

## Undo

Undo removes what that import created. It is refused when a later import builds on it, or when an
approval, promise, reminder, piece of evidence or hand-set category depends on its records. Arrival
dates and statuses that a Stripe payouts export added to an existing payout stay.

## Templates

A saved template stores the column mapping and options with the file's header names. It is applied
when the headers match exactly or closely (70 percent or more), and the preview says when the
layout has changed. A processor's own daily file imports this way as the "generic" type.

## PDF documents

Text is read with its position on the page. A page with no text is read with the operating
system's text recognition (macOS Vision, Windows.Media.Ocr). Page images are drawn by the
operating system.

Every value has a page, a region, the original text and a confidence. A record is created when the
values it needs are certain (0.9 or above) or confirmed. Recognized (scanned) text is never
certain enough on its own. Correcting a value updates the record.

| Document | Fields | Creates |
|---|---|---|
| Invoice or bill | vendor, customer, number, issued, due, total, tax, po_number, line_item | vendor bill and lines, or a customer invoice when the business is the sender |
| Processor statement | processor, period_end, gross_volume, total_fees, fee_line | processor fees dated at the period end |
| Processor contract | processor, rate_percent, fixed_fee, monthly_fee, dispute_fee, effective_date | fields only, for the fee check |

Statement lines for per-transaction fees are marked duplicate when the same month already has
per-sale fees.

## Fields and header names

Headers are compared in lower case with punctuation turned into spaces. Close spellings are
suggested with a lower confidence.

### Bank

| Field | Required | Headers recognized |
|---|---|---|
| `posted_on` | yes | date, posted date, posting date, post date, transaction date, trans date, buchungstag, booking date, value date, datum, fecha |
| `description` | yes | description, transaction description, details, memo, narrative, payee, name, buchungstext, verwendungszweck, beschreibung, particulars |
| `amount` |  | amount, transaction amount, betrag, value, amt |
| `debit` |  | debit, withdrawal, withdrawals, debit amount, money out, paid out, charge |
| `credit` |  | credit, deposit, deposits, credit amount, money in, paid in, payment |
| `balance` |  | balance, running balance, running bal, ledger balance, available balance, saldo |
| `reference` |  | reference, reference number, ref, ref number, transaction id, fitid, confirmation number, referenz |
| `check_number` |  | check number, check no, check, check number, check or slip |
| `txn_type` |  | type, transaction type, trans type |
| `counterparty` |  | counterparty, merchant, merchant name, payer, beneficiary |
| `currency` |  | currency, currency code, waehrung |
| `account_number` |  | account, account number, account no, acct, card number, card no |
| `category` |  | category |

### Square transactions

| Field | Required | Headers recognized |
|---|---|---|
| `date` | yes | date, transaction date |
| `time` |  | time |
| `gross_sales` |  | gross sales |
| `discounts` |  | discounts, discount |
| `service_charges` |  | service charges |
| `gift_card_sales` |  | gift card sales, gift card load |
| `tax` |  | tax |
| `tip` |  | tip, tips |
| `partial_refunds` |  | partial refunds |
| `total_collected` | yes | total collected, total, gross amount |
| `card` |  | card |
| `cash` |  | cash |
| `fees` |  | fees, processing fees, fee |
| `net_total` |  | net total, net |
| `transaction_id` | yes | transaction id |
| `payment_id` |  | payment id |
| `card_brand` |  | card brand |
| `deposit_id` |  | deposit id, transfer id |
| `event_type` |  | event type, transaction type |
| `status` |  | transaction status, status |
| `location` |  | location |
| `customer` |  | customer name, customer |
| `description` |  | description, details |
| `channel` |  | source |

### Square transfers

| Field | Required | Headers recognized |
|---|---|---|
| `deposit_date` | yes | deposit date, transfer date, sent date, date |
| `arrival_date` |  | arrival date, expected deposit date, estimated arrival, estimated arrival date |
| `deposit_id` | yes | deposit id, transfer id |
| `transaction_id` |  | transaction id, payment id |
| `type` |  | type |
| `collected` |  | collected, total collected, gross |
| `fees` |  | fees, fee |
| `deposited` | yes | deposited, net deposit, net amount, amount, net total |
| `status` |  | status |
| `currency` |  | currency |

### Square items

| Field | Required | Headers recognized |
|---|---|---|
| `date` | yes | date |
| `item` | yes | item, item name |
| `quantity` | yes | qty, quantity |
| `sku` |  | sku |
| `gross_sales` |  | gross sales |
| `net_sales` | yes | net sales, total |
| `transaction_id` | yes | transaction id |
| `payment_id` |  | payment id |
| `category` |  | category |

### Stripe balance

| Field | Required | Headers recognized |
|---|---|---|
| `id` | yes | balance transaction id, id |
| `type` | yes | reporting category, type |
| `source` |  | source id, charge id, source |
| `gross` | yes | gross, amount |
| `fee` |  | fee |
| `net` | yes | net |
| `currency` |  | currency |
| `created` | yes | created utc, created, created date utc |
| `available_on` |  | available on utc, available on |
| `payout_id` |  | automatic payout id, transfer, payout id |
| `payout_date` |  | automatic payout effective at utc, transfer date utc, automatic payout effective at |
| `description` |  | description |
| `card_brand` |  | card brand |

### Stripe payouts

| Field | Required | Headers recognized |
|---|---|---|
| `id` | yes | id, payout id |
| `amount` | yes | amount, gross, net |
| `currency` |  | currency |
| `arrival_date` | yes | arrival date utc, arrival date, expected arrival date, effective at utc, date |
| `created` |  | created utc, created, created date utc |
| `status` |  | status |
| `description` |  | description, statement descriptor |

### Stripe payments

| Field | Required | Headers recognized |
|---|---|---|
| `id` | yes | id |
| `created` | yes | created date utc, created utc, created |
| `amount` | yes | amount |
| `amount_refunded` |  | amount refunded |
| `currency` |  | currency |
| `fee` |  | fee |
| `status` | yes | status |
| `description` |  | description |
| `payout_id` |  | transfer |
| `customer` |  | customer description, customer name, customer email |
| `card_brand` |  | card brand |
| `invoice_number` |  | invoice number |

### Stripe refunds

| Field | Required | Headers recognized |
|---|---|---|
| `id` | yes | id, refund id |
| `charge` |  | charge, charge id, source |
| `amount` | yes | amount |
| `currency` |  | currency |
| `created` | yes | created utc, created date utc, created |
| `reason` |  | reason |
| `status` |  | status |

### Stripe disputes

| Field | Required | Headers recognized |
|---|---|---|
| `id` | yes | id, dispute id |
| `charge` |  | charge, charge id |
| `amount` | yes | amount, disputed amount |
| `fee` |  | fee, dispute fee |
| `currency` |  | currency |
| `reason` |  | reason, dispute reason |
| `status` | yes | status, dispute status |
| `created` | yes | created utc, created, dispute date utc |
| `due` |  | evidence due by utc, evidence due utc, dispute evidence due utc, evidence due by, due by utc, due by |
| `invoice_number` |  | invoice number, invoice |

### Invoices

| Field | Required | Headers recognized |
|---|---|---|
| `number` | yes | invoice number, invoice no, invoice, number, doc number, num |
| `customer` | yes | customer, customer name, client, bill to |
| `issued` | yes | invoice date, issue date, issued, issued on, date |
| `due` |  | due date, due, due on |
| `amount` | yes | amount, total, invoice total, total amount |
| `tax` |  | tax, sales tax |
| `status` |  | status |
| `amount_paid` |  | amount paid, paid |
| `currency` |  | currency |
| `notes` |  | notes, memo |

### Customer payments

| Field | Required | Headers recognized |
|---|---|---|
| `received` | yes | payment date, date received, received, received on, date |
| `customer` | yes | customer, customer name, payer, received from |
| `amount` | yes | amount, payment amount |
| `method` |  | method, payment method |
| `reference` |  | reference, ref, check number |
| `invoice_number` |  | invoice number, invoice, applied to |
| `currency` |  | currency |

### Vendor bills

| Field | Required | Headers recognized |
|---|---|---|
| `vendor` | yes | vendor, vendor name, supplier, payee |
| `number` |  | bill number, bill no, invoice number, invoice no, number |
| `issued` | yes | bill date, invoice date, issue date, issued, date |
| `received` |  | received date, received, received on |
| `due` |  | due date, due, due on |
| `amount` | yes | amount, total, bill total, amount due |
| `tax` |  | tax |
| `surcharge` |  | surcharge, surcharges, fuel surcharge |
| `category` |  | category |
| `status` |  | status |
| `po_number` |  | po number, po, purchase order |
| `currency` |  | currency |

### Vendor bill lines

| Field | Required | Headers recognized |
|---|---|---|
| `vendor` | yes | vendor, vendor name, supplier |
| `number` | yes | bill number, bill no, invoice number |
| `line_no` |  | line, line no, line number |
| `kind` |  | kind, line type, type |
| `description` | yes | description, item, product |
| `sku` |  | sku, item code |
| `quantity` |  | quantity, qty |
| `unit` |  | unit, uom |
| `pack_size` |  | pack size, size |
| `pack_unit` |  | pack unit, size unit |
| `unit_price` |  | unit price, price, rate |
| `total` | yes | line total, total, amount |

### Vendor credits

| Field | Required | Headers recognized |
|---|---|---|
| `vendor` | yes | vendor, vendor name, supplier |
| `number` |  | credit number, credit memo, credit no, number |
| `issued` | yes | credit date, issue date, date |
| `amount` | yes | amount, credit amount, total |
| `reason` |  | reason, memo, description |
| `applied_bill` |  | applied to bill, applied bill, applied to |
| `currency` |  | currency |

### Purchase orders

| Field | Required | Headers recognized |
|---|---|---|
| `po_number` | yes | po number, po no, po, purchase order |
| `vendor` | yes | vendor, vendor name, supplier |
| `ordered` | yes | order date, ordered, ordered on, date |
| `expected` |  | expected date, expected, expected on, delivery date |
| `line_no` |  | line, line no |
| `sku` |  | sku, item code |
| `description` | yes | description, item, product |
| `quantity` | yes | quantity ordered, quantity, qty, ordered qty |
| `unit` |  | unit, uom |
| `pack_size` |  | pack size |
| `unit_price` |  | unit price, price |
| `total` |  | line total, total, amount |
| `currency` |  | currency |

### Receiving

| Field | Required | Headers recognized |
|---|---|---|
| `number` | yes | receipt number, receiving number, receipt no, receipt, grn |
| `vendor` | yes | vendor, vendor name, supplier |
| `po_number` |  | po number, po, purchase order |
| `received` | yes | received date, date received, received on, date |
| `line_no` |  | line, line no |
| `sku` |  | sku, item code |
| `description` | yes | description, item, product |
| `quantity` | yes | quantity received, qty received, received quantity, quantity, qty |
| `unit` |  | unit, uom |
| `pack_size` |  | pack size |

### Products

| Field | Required | Headers recognized |
|---|---|---|
| `sku` |  | sku, item code |
| `name` | yes | product name, name, product, item |
| `base_unit` |  | base unit, unit, uom |

### Inventory

| Field | Required | Headers recognized |
|---|---|---|
| `counted_on` | yes | count date, counted on, counted, as of, date |
| `sku` |  | sku, item code |
| `name` |  | product name, name, product, item |
| `quantity` | yes | quantity on hand, on hand, quantity, qty, stock |
| `unit` |  | unit, uom |
| `location` |  | location |

### Recipes

Optional. One row for each ingredient of each item sold. The item and the ingredient are
products that are already imported, given by name or item code.

| Field | Required | Headers recognized |
|---|---|---|
| `item` | one of these two | item sold, sold item, menu item, made item |
| `item_sku` | one of these two | item sold code, item code, item sku |
| `ingredient` | one of these two | ingredient, ingredient name |
| `ingredient_sku` | one of these two | ingredient code, ingredient sku |
| `quantity` | yes | quantity, qty, recipe quantity |
| `unit` | yes | unit, uom |
| `makes` |  | makes, yield, servings |

`makes` is how many sold items the quantity makes, 1 when empty. The quantity is stored for one
item in the ingredient's own unit (its unit in the product list, else in the latest count), in
millionths. Units that can be turned into one another: mg, g, kg, oz, lb; ml, l, tsp, tbsp,
fl oz, cup, pt, qt, gal (US); each and dozen. `oz` is a weight; liquid ounces are `fl oz`. An
ingredient can have a recipe of its own (dough, then bread); its recipe is for one of its own
unit.

A row is rejected, with the reason, when a product does not exist, the quantity or `makes` is not
a number above zero, the unit cannot be turned into the ingredient's, or the line would make a
loop. A second line for the same item and ingredient is held for review when its figures differ.

### Generic

| Field | Required | Headers recognized |
|---|---|---|
| `date` | yes | date, transaction date, sale date, batch date, settle date, business date |
| `transaction_id` |  | transaction id, txn id, trans id, receipt, reference |
| `batch_id` |  | batch id, batch number, batch no, batch |
| `gross` | yes | gross amount, gross sales, gross, sales amount, amount, sales, total |
| `fee` |  | fee, fees, discount fee, processing fee |
| `fixed_fee` |  | item fee, per item fee, fixed fee, transaction fee (added to `fee` when listed separately) |
| `net` |  | net, net amount, net deposit, funded amount |
| `tax` |  | tax |
| `tip` |  | tip, gratuity |
| `payout_date` |  | funding date, deposit date, payout date |
| `tender` |  | tender, tender type, payment type |
| `card_brand` |  | card brand, card type |
| `location` |  | location, terminal, store |
| `description` |  | description |
| `currency` |  | currency |
