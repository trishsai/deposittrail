#!/usr/bin/env python3
"""Re-add the sample business's raw CSV files and compare with expected-facts.json.

Standard library only; it shares no code with the generator or the product.
Usage: python3 scripts/verify_sample.py [sample-data directory]
"""

import csv
import io
import json
import re
import sys
from collections import Counter, defaultdict
from datetime import date, datetime, timedelta
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).parent.parent / "sample-data")
FACTS = json.loads((ROOT / "expected-facts.json").read_text(encoding="utf-8"))
AS_OF = date.fromisoformat(FACTS["as_of"])
failures, passes = [], 0


def check(label, got, want):
    global passes
    if got == want:
        passes += 1
    else:
        failures.append(f"{label}: files give {got!r}, facts say {want!r}")


def cents(text):
    text = text.strip().replace("$", "").replace(",", "")
    return int((Decimal(text or "0") * 100).to_integral_value())


def pct(amount, rate):
    return int((Decimal(amount) * Decimal(rate)).to_integral_value(ROUND_HALF_UP))


def table(path, encoding="utf-8", delimiter=",", header_starts=None):
    lines = (ROOT / path).read_bytes().decode(encoding)
    rows = list(csv.reader(io.StringIO(lines, newline=""), delimiter=delimiter))
    start = 0
    if header_starts:
        start = next(i for i, r in enumerate(rows) if r and r[0] == header_starts)
    head = rows[start]
    return head, rows[start + 1:]


def records(path, **kw):
    head, rows = table(path, **kw)
    return [dict(zip(head, r)) for r in rows]


def us(text):
    return datetime.strptime(text, "%m/%d/%Y").date()


# ---- Bank, savings, card -------------------------------------------------------------

head, raw = table("bank/checking-4417.csv")
bank, malformed, repeated, previous, balance = [], 0, [], None, None
for row in raw:
    if len(row) != len(head):
        malformed += 1
        continue
    r = dict(zip(head, row))
    if row == previous:
        repeated.append(r)
        continue
    previous = row
    amount = cents(r["Credit"]) - cents(r["Debit"])
    if balance is not None:
        check(f"running balance {r['Post Date']} {r['Description']}", balance + amount, cents(r["Balance"]))
    else:
        check("opening balance", cents(r["Balance"]) - amount, FACTS["balances"]["checking_opening_minor"])
    balance = cents(r["Balance"])
    bank.append((us(r["Post Date"]), r["Description"], amount))
check("checking balance", balance, FACTS["balances"]["checking_minor"])
s16 = FACTS["scenarios"]["S16"]
check("malformed rows", malformed, s16["checking_malformed_rows"])
check("repeated rows", len(repeated), s16["checking_repeated_rows"])
check("repeated row text", repeated[0]["Description"], s16["repeated_row"]["text"])

savings_raw = (ROOT / "bank/savings-9082.csv").read_bytes()
try:
    savings_raw.decode("utf-8")
    check("savings encoding", "utf-8", "windows-1252")
except UnicodeDecodeError:
    check("savings encoding", "windows-1252", "windows-1252")


def euro(text):
    return cents(text.replace(".", "").replace(",", "."))


savings, balance = [], None
for r in records("bank/savings-9082.csv", encoding="cp1252", delimiter=";"):
    when = datetime.strptime(r["Date"], "%d/%m/%Y").date()
    amount = euro(r["Amount"])
    if balance is not None:
        check(f"savings running balance {r['Date']}", balance + amount, euro(r["Balance"]))
    balance = euro(r["Balance"])
    savings.append((when, r["Description"], amount))
check("savings balance", balance, FACTS["balances"]["savings_minor"])
check("cash available", balance + FACTS["balances"]["checking_minor"], FACTS["balances"]["cash_available_minor"])

card = [
    (date.fromisoformat(r["Transaction Date"]), r["Description"], cents(r["Credit"]) - cents(r["Debit"]))
    for r in records("bank/card-3306.csv")
]
check("card owed", -sum(a for _, _, a in card), FACTS["balances"]["card_owed_minor"])

# ---- Square --------------------------------------------------------------------------

sales = records("square/transactions.csv")
by_deposit, fees, volume = defaultdict(int), defaultdict(Counter), Counter()
refunds_on = Counter()
tips = tax = 0
for r in sales:
    total, fee = cents(r["Total Collected"]), -cents(r["Fees"])
    check(f"Square sum {r['Transaction ID']}",
          cents(r["Net Sales"]) + cents(r["Tax"]) + cents(r["Tip"]), total)
    check(f"Square net {r['Transaction ID']}", total - fee, cents(r["Net Total"]))
    if r["Event Type"] == "Refund":
        refunds_on[r["Date"]] += -total
        continue
    tips += cents(r["Tip"])
    tax += cents(r["Tax"])
    if cents(r["Card"]):
        check(f"Square fee {r['Transaction ID']}", pct(total, "0.026") + 15, fee)
        by_deposit[r["Deposit ID"]] += total - fee
        fees["square", r["Date"][:7]]["Processing fee"] += fee
        volume["square", r["Date"][:7]] += total
for day, amount in refunds_on.items():
    by_deposit["SQD-" + day.replace("-", "")] -= amount
s02 = FACTS["scenarios"]["S02"]
check("refund", refunds_on[s02["refunded_on"]], s02["refund_minor"])
check("tips", tips, s02["tips_minor"])
check("tax", tax, s02["tax_minor"])

items = defaultdict(int)
for r in records("square/items.csv"):
    items[r["Transaction ID"]] += cents(r["Net Sales"])
for r in sales:
    if r["Event Type"] == "Payment":
        check(f"items of {r['Transaction ID']}", items[r["Transaction ID"]], cents(r["Net Sales"]))

deposits = Counter((d, a) for d, t, a in bank if t.startswith("SQUARE INC"))
missing, twice = [], []
for t in records("square/transfers.csv"):
    net = cents(t["Net Total"])
    check(f"transfer {t['Deposit ID']}", by_deposit[t["Deposit ID"]], net)
    arrival = date.fromisoformat(t["Estimated Arrival Date"])
    if arrival > AS_OF:
        continue
    if deposits[arrival, net]:
        deposits[arrival, net] -= 1
    else:
        missing.append((t["Deposit ID"], net))
twice = [(d.isoformat(), a) for (d, a), n in deposits.items() for _ in range(n)]
s04, s14 = FACTS["scenarios"]["S04"], FACTS["scenarios"]["S14"]
check("missing transfers", missing, [(s04["transfer"]["id"], s04["net_minor"])])
check("missing net in range", 190000 <= s04["net_minor"] <= 240000, True)
check("extra Square deposits", twice, [(s14["repeated_on"], s14["amount_minor"])])

# ---- Stripe --------------------------------------------------------------------------

stripe_net = defaultdict(int)
for r in records("stripe/balance.csv"):
    gross, fee = cents(r["gross"]), cents(r["fee"])
    month, kind = r["created_utc"][:7], r["reporting_category"]
    check(f"Stripe net {r['balance_transaction_id']}", gross - fee, cents(r["net"]))
    if kind == "charge":
        check(f"Stripe fee {r['balance_transaction_id']}", pct(gross, "0.029") + 30, fee)
        volume["stripe", month] += gross
    if fee:
        fees["stripe", month]["Dispute fee" if kind == "dispute" else "Processing fee"] += fee
    if r["automatic_payout_id"]:
        stripe_net[r["automatic_payout_id"]] += gross - fee
deposits = Counter((d, a) for d, t, a in bank if t.startswith("STRIPE"))
in_transit = []
for p in records("stripe/payouts.csv"):
    amount = cents(p["Amount"])
    check(f"payout {p['id']}", stripe_net[p["id"]], amount)
    arrival = date.fromisoformat(p["Arrival Date (UTC)"][:10])
    if p["Status"] == "paid":
        check(f"payout {p['id']} in bank", deposits[arrival, amount] > 0, True)
        deposits[arrival, amount] -= 1
    else:
        in_transit.append((p["id"], amount))
    if p["id"] == "po_1JSB20261211":
        check("late payout created", p["Created (UTC)"][:10], "2026-12-11")
        check("late payout arrival", arrival.isoformat(), "2026-12-16")
check("unexplained Stripe deposits", sum(deposits.values()), 0)
dispute = next(r for r in records("stripe/disputes.csv") if r["Status"] == "needs_response")
s12 = FACTS["scenarios"]["S12"]
check("dispute", (dispute["id"], cents(dispute["Amount"]), cents(dispute["Fee"]), dispute["Evidence Due By (UTC)"][:10]),
      (s12["dispute_id"], s12["amount_minor"], s12["fee_minor"], s12["evidence_due_on"]))

# ---- Harborline ----------------------------------------------------------------------

batches = defaultdict(int)
for path in sorted((ROOT / "harborline").glob("batches-*.csv")):
    for r in records(f"harborline/{path.name}", header_starts="TERM ID"):
        amount, disc, item = cents(r["TXN AMT"]), cents(r["DISC AMT"]), cents(r["ITEM FEE"])
        month = us(r["TXN DT"]).strftime("%Y-%m")
        rate = Decimal(r["DISC RT"].rstrip("%")) / 100
        check(f"Harborline rate {month}", rate, Decimal("0.0295" if month >= "2026-11" else "0.0275"))
        check(f"Harborline fee {r['AUTH CD']}", (pct(amount, rate), 10), (disc, item))
        check(f"Harborline net {r['AUTH CD']}", amount - disc - item, cents(r["NET AMT"]))
        batches[r["BATCH NO"], us(r["SETTLE DT"])] += amount - disc - item
        fees["harborline", month]["Discount fee"] += disc
        fees["harborline", month]["Per-item fee"] += item
        volume["harborline", month] += amount
in_bank = {t.rsplit(" ", 1)[1]: (d, a) for d, t, a in bank if t.startswith("HARBORLINE MSI BATCH")}
for (batch, settle), net in batches.items():
    if settle <= AS_OF:
        check(f"batch {batch} deposit", in_bank.get(batch), (settle, net))
for when, text, amount in bank:
    if text == "HARBORLINE MSI FEES":
        month = (when.replace(day=1) - timedelta(days=1)).strftime("%Y-%m")
        extra = {"Monthly service fee": 1000}
        if month == "2026-11":
            extra["Network access fee"] = 2495
        check(f"Harborline monthly fees {month}", -amount, sum(extra.values()))
        fees["harborline", month].update(extra)

for processor, months in FACTS["fees"].items():
    for month, want in months.items():
        names = {k: v for k, v in fees[processor, month].items() if v}
        total, base = sum(names.values()), volume[processor, month]
        check(f"fees {processor} {month}", names, want["by_name_minor"])
        check(f"volume {processor} {month}", base, want["card_volume_minor"])
        check(f"rate {processor} {month}", pct(total * 1_000_000, Decimal(1) / base), want["effective_rate_ppm"])

# ---- Monthly cash and spending -------------------------------------------------------

OWN = re.compile(r"ONLINE TRANSFER|BUSINESS VISA PAYMENT|^Transfer (from|to) checking|PAYMENT RECEIVED")
monthly = defaultdict(lambda: [0, 0])
for when, text, amount in bank + savings:
    if not OWN.search(text):
        monthly[when.strftime("%Y-%m")][0 if amount > 0 else 1] += abs(amount)
check("monthly cash", [(m, i, o, i - o) for m, (i, o) in sorted(monthly.items())],
      [(m["month"], m["in_minor"], m["out_minor"], m["net_minor"]) for m in FACTS["monthly_cash"]])

for month, categories in FACTS["category_spend_minor"].items():
    spent = sum(-a for d, t, a in bank + card if a < 0 and d.strftime("%Y-%m") == month and not OWN.search(t))
    withheld = sum(sum(v for k, v in names.items() if k not in ("Monthly service fee", "Network access fee"))
                   for (p, m), names in fees.items() if m == month)
    check(f"spending {month}", spent + withheld, sum(categories.values()))

# ---- Payout map ----------------------------------------------------------------------

for p in FACTS["payout_map"]:
    check(f"map {p['id']}", p["gross_minor"] - p["refunds_minor"] - p["fees_minor"], p["amount_minor"])
    if p["deposited_on"]:
        hit = (date.fromisoformat(p["deposited_on"]), p["amount_minor"]) in {(d, a) for d, _, a in bank}
        check(f"map {p['id']} deposit", hit, True)

# ---- Invoices, bills, purchasing -----------------------------------------------------

invoices = {r["Invoice Number"]: r for r in records("invoices/customer-invoices.csv")}
open_rows = {n: cents(r["Total"]) - cents(r["Amount Paid"]) for n, r in invoices.items() if r["Status"] != "Paid"}
buckets = Counter({k: 0 for k in ("not_due", "days_1_30", "days_31_60", "days_61_90", "over_90")})
for number, amount in open_rows.items():
    late = (AS_OF - us(invoices[number]["Due Date"])).days
    key = "not_due" if late <= 0 else "days_1_30" if late <= 30 else "days_31_60" if late <= 60 else "days_61_90" if late <= 90 else "over_90"
    buckets[key] += amount
want = FACTS["receivables"]["as_imported"]
check("aging", dict(buckets), want["buckets_minor"])
check("open invoices", sum(open_rows.values()), want["total_minor"])
s05 = FACTS["scenarios"]["S05"]
check("three invoices", sum(cents(invoices[i["number"]]["Total"]) for i in s05["invoices"]), s05["deposit_minor"])
check("Fernhill deposit", (date(2026, 12, 9), "FERNHILL HOSP GRP ACH", 341775) in bank, True)
check("ambiguous transfer", [n for n, v in open_rows.items() if v == 48000 and "Rowan" in invoices[n]["Customer"]],
      ["INV-1055", "INV-1057"])
check("T ROWAN", [(d.isoformat(), a) for d, t, a in bank if t == "T ROWAN"], [("2026-12-15", 48000)])
check("Alder part payment", (date(2026, 12, 2), "ALDER AND PINE CAFE ACH", 60000) in bank, True)

bills = {r["Bill Number"]: r for r in records("bills/vendor-bills.csv")}
lines = defaultdict(list)
for r in records("bills/vendor-bill-lines.csv"):
    lines[r["Bill Number"]].append(r)
for number, r in bills.items():
    check(f"bill {number}", sum(cents(x["Line Total"]) for x in lines[number]), cents(r["Amount"]))
check("duplicate candidate typed differently", cents(bills["CF 20931"]["Amount"]), 184600)
paid_twice = [d.isoformat() for d, t, a in bank if t.startswith("NORTHBANK") and a == -64280]
check("ND-7716 paid", paid_twice, FACTS["scenarios"]["S07b"]["bill"]["paid_on"])
flour = sorted(
    (us(bills[n]["Bill Date"]), cents(x["Unit Price"]), int(x["Pack Size"]))
    for n, xs in lines.items() for x in xs if x["SKU"] == "BF-BREAD")
check("flour price never changes", {p for _, p, _ in flour}, {2850})
check("old pack", {s for d, _, s in flour if d < date(2026, 10, 5)}, {50})
check("new pack", {s for d, _, s in flour if d >= date(2026, 10, 5)}, {44})
s08 = FACTS["scenarios"]["S08"]
check("unit cost change", pct(1_000_000 * (50 - 44), Decimal(1) / 44), s08["change_ppm"])
surcharge = sorted({us(bills[n]["Bill Date"]).strftime("%Y-%m") for n, xs in lines.items()
                    for x in xs if x["Line Type"] == "fuel_surcharge"})
check("first fuel surcharge", surcharge[0], s08["fuel_surcharge_first_month"])
po = {r["SKU"]: int(r["Quantity"]) for r in records("purchasing/purchase-orders.csv")}
got = {r["SKU"]: int(r["Quantity Received"]) for r in records("purchasing/receiving.csv")}
billed = {x["SKU"]: int(x["Quantity"]) for x in lines["CF 20931"]}
s15 = FACTS["scenarios"]["S15"]
check("three-way", (po["BF-BREAD"], got["BF-BREAD"], billed["BF-BREAD"]),
      (s15["ordered"], s15["received"], s15["billed"]))
credit = records("bills/vendor-credits.csv")[0]
check("credit", (credit["Credit Number"], cents(credit["Amount"]), credit["Applied To"]), ("CM-118", 21200, ""))

# ---- Recurring and forecast ----------------------------------------------------------

outflows = [(d, t, -a) for d, t, a in bank + card if a < 0]
loafly = sorted((d, t, a) for d, t, a in outflows if "LOAFLY" in t)
check("Loafly spellings", {t for _, t, _ in loafly}, set(FACTS["scenarios"]["S10"]["loafly"]["bank_spellings"]))
check("Loafly prices", [a for d, _, a in loafly if d >= date(2026, 10, 1)], [4900, 6400, 6400])
check("ProofBox", [a for _, t, a in sorted(outflows) if t.startswith("PROOFBOX")], [100, 1900, 1900])
steady = defaultdict(list)
for d, t, a in outflows:
    steady[t].append(a)
check("steady recurring charges at least eight",
      sum(1 for v in steady.values() if len(v) >= 11 and len(set(v)) == 1) >= 8, True)

forecast = FACTS["forecast"]
listed = {r["what"]: r["amount_minor"] for r in forecast["obligations_through_jan_28"]}
for number, r in bills.items():
    if r["Status"] == "Open":
        check(f"open bill {number} is an obligation",
              listed.get(f"{r['Vendor']} {number.replace('CF ', 'CF-')}"), cents(r["Amount"]))


def low(late_days):
    balance = FACTS["balances"]["checking_minor"]
    worst = None
    day = AS_OF + timedelta(days=1)
    while day <= date(2027, 1, 3):
        for item in forecast["expected_inflows"]:
            when = date.fromisoformat(item["date"])
            if item["what"].startswith("INV-1059"):
                when += timedelta(days=late_days)
            if when == day:
                balance += item["amount_minor"]
        balance -= sum(i["amount_minor"] for i in forecast["obligations_through_jan_28"] if i["date"] == day.isoformat())
        if day >= date(2026, 12, 28):
            worst = balance if worst is None else min(worst, balance)
        day += timedelta(days=1)
    return worst


check("week low", low(0), forecast["expected_case"]["week_low_minor"])
check("week low stays above zero", low(0) > 0, True)
check("week low if Fernhill is late", low(14), forecast["fernhill_two_weeks_late"]["week_low_minor"])
check("late case goes below zero", low(14) < 0, True)

# ---- Recipes: ingredient use over the eight weeks to today --------------------------

reorder = FACTS["reorder"]
start, end = date.fromisoformat(reorder["from"]), date.fromisoformat(reorder["to"])
micro = Decimal("0.000001")
recipes = defaultdict(list)
for r in records("catalog/recipes.csv"):
    each = Decimal(r["Quantity"]) / Decimal(r["Makes"]) / (16 if r["Unit"] == "oz" else 1)
    recipes[r["Item Code"]].append((r["Ingredient Code"], each.quantize(micro, ROUND_HALF_UP)))
sold = defaultdict(Decimal)
for r in records("square/items.csv"):
    if start <= date.fromisoformat(r["Date"]) <= end:
        sold[r["SKU"]] += Decimal(r["Qty"])
used = defaultdict(Decimal)


def use(sku, quantity):
    for ingredient, each in recipes.get(sku, []):
        used[ingredient] += quantity * each
        use(ingredient, quantity * each)


for sku, quantity in list(sold.items()):
    use(sku, quantity)
bill_dates = {r["Bill Number"]: us(r["Bill Date"]) if "/" in r["Bill Date"] else date.fromisoformat(r["Bill Date"])
              for r in records("bills/vendor-bills.csv")}
bought = defaultdict(Decimal)
deliveries = defaultdict(int)
for r in records("bills/vendor-bill-lines.csv"):
    if r["SKU"] and start <= bill_dates[r["Bill Number"]] <= end:
        bought[r["SKU"]] += Decimal(r["Quantity"]) * Decimal(r["Pack Size"] or "1")
        deliveries[r["SKU"]] += 1
for sku, row in reorder["ingredients"].items():
    want = Decimal(row["used_8_weeks_micro"]) * micro
    check(f"8 week use of {sku}", abs(used[sku] - want) < Decimal("0.001"), True)
    check(f"{sku} is not used faster than it is bought", used[sku] <= bought[sku], True)
    check(f"8 weeks of buying {sku}", bought[sku], Decimal(row["bought_8_weeks_micro"]) * micro)
    by_buying = used[sku] > 0 and deliveries[sku] > 1 and bought[sku] * 2 > used[sku] * 3
    check(f"{sku} goes by what was bought", by_buying, row["from_purchases"])
    weekly = ((bought if by_buying else used)[sku] / 8).quantize(micro, ROUND_HALF_UP)
    check(f"weekly use of {sku}", abs(weekly - Decimal(row["weekly_use_micro"]) * micro) < Decimal("0.001"), True)
    short = max(weekly * 4 - Decimal(row["on_hand_micro"]) * micro, Decimal(0))
    check(f"suggested {sku}", int(short.to_integral_value("ROUND_CEILING")) * 1_000_000,
          row["suggested_quantity_micro"])

print(f"{passes} checks passed, {len(failures)} failed")
for f in failures[:30]:
    print("  FAIL", f)
sys.exit(1 if failures else 0)
