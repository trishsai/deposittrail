//! `expected-facts.json`: statements about the generator's ledger that the product must agree
//! with. Money is integer cents. Nothing here comes from the engine being tested.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::base::{Day, d, share};
use crate::export::{INGREDIENTS, RECIPES};
use crate::ledger::*;

fn ratio_ppm(part: i64, whole: i64) -> Option<i64> {
    // Rounded half up; no rate without any volume.
    let doubled = (i128::from(part) * 2_000_000).checked_div(i128::from(whole))?;
    Some(((doubled + 1) / 2) as i64)
}

fn transfer(l: &Ledger, date: Day) -> Value {
    let id = format!("SQD-{}", date.iso().replace('-', ""));
    l.transfers.iter().find(|t| t.id == id).map_or(Value::Null, payout)
}

fn payout(p: &Payout) -> Value {
    json!({
        "id": p.id, "activity_date": p.activity.iso(), "sent_on": p.sent.iso(),
        "expected_on": p.expected.iso(), "deposited_on": p.landed.map(Day::iso),
        "gross_minor": p.gross, "refunds_minor": p.refunds, "fees_minor": p.fees,
        "amount_minor": p.amount,
    })
}

fn payout_map(l: &Ledger) -> Value {
    let list = |processor: &str, payouts: &[Payout]| -> Vec<Value> {
        payouts
            .iter()
            .map(|p| {
                let mut v = payout(p);
                v["processor"] = json!(processor);
                v
            })
            .collect()
    };
    let mut all = list("square", &l.transfers);
    all.extend(list("stripe", &l.payouts));
    all.extend(list("harborline", &l.batches));
    Value::Array(all)
}

fn fees(l: &Ledger) -> Value {
    let fees = l.fees();
    let volume = l.volume();
    let mut out = BTreeMap::new();
    for processor in ["square", "stripe", "harborline"] {
        let mut months = BTreeMap::new();
        for ((p, month), cents) in volume.iter().filter(|((p, _), _)| *p == processor) {
            let _ = p;
            let names: BTreeMap<&str, i64> = fees
                .iter()
                .filter(|((q, m, _), _)| *q == processor && m == month)
                .map(|((_, _, n), c)| (*n, *c))
                .collect();
            let total: i64 = names.values().sum();
            months.insert(
                month.clone(),
                json!({
                    "card_volume_minor": cents, "by_name_minor": names, "total_fees_minor": total,
                    "effective_rate_ppm": ratio_ppm(total, *cents),
                }),
            );
        }
        out.insert(processor, months);
    }
    json!(out)
}

/// Bank money in and out per month for checking and savings, leaving out transfers between the
/// owner's own accounts (including card payments). The repeated export row counts once.
fn monthly(l: &Ledger) -> Value {
    let mut out: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for t in l.checking.iter().chain(&l.savings).filter(|t| t.category != "transfer") {
        let m = out.entry(t.date.month()).or_default();
        if t.amount > 0 { m.0 += t.amount } else { m.1 -= t.amount }
    }
    json!(
        out.into_iter()
            .map(|(month, (i, o))| json!({
                "month": month, "in_minor": i, "out_minor": o, "net_minor": i - o,
            }))
            .collect::<Vec<_>>()
    )
}

/// Spending per month: bank and card outflows that are not transfers, plus the fees Square,
/// Stripe and Harborline kept out of the money they sent (dated when charged).
fn categories(l: &Ledger) -> Value {
    let mut out: BTreeMap<String, BTreeMap<&str, i64>> = BTreeMap::new();
    for t in l.checking.iter().chain(&l.card).filter(|t| t.category != "transfer" && t.amount < 0) {
        *out.entry(t.date.month()).or_default().entry(t.category).or_insert(0) -= t.amount;
    }
    for ((_, month, name), cents) in l.fees() {
        if name != "Monthly service fee" && name != "Network access fee" {
            *out.entry(month).or_default().entry("fees").or_insert(0) += cents;
        }
    }
    json!(out)
}

fn bucket(days: i32) -> &'static str {
    match days {
        ..=0 => "not_due",
        1..=30 => "days_1_30",
        31..=60 => "days_31_60",
        61..=90 => "days_61_90",
        _ => "over_90",
    }
}

fn aging(open: &[(&Invoice, i64)]) -> Value {
    let mut buckets: BTreeMap<&str, i64> =
        ["not_due", "days_1_30", "days_31_60", "days_61_90", "over_90"].map(|k| (k, 0)).into();
    let rows: Vec<Value> = open
        .iter()
        .map(|(i, cents)| {
            let days = as_of().0 - i.due.0;
            *buckets.entry(bucket(days)).or_insert(0) += cents;
            json!({ "number": i.number, "customer": i.customer, "due_on": i.due.iso(),
                "open_minor": cents, "days_past_due": days.max(0) })
        })
        .collect();
    json!({ "total_minor": open.iter().map(|o| o.1).sum::<i64>(), "buckets_minor": buckets, "invoices": rows })
}

fn receivables(l: &Ledger) -> Value {
    let as_imported: Vec<(&Invoice, i64)> =
        l.invoices.iter().filter(|i| i.recorded_paid.is_none()).map(|i| (i, i.amount)).collect();
    // After the owner confirms what the bank shows. The $480 transfer stays undecided, so both
    // $480 invoices are still open here.
    let confirmed: Vec<(&Invoice, i64)> = l
        .invoices
        .iter()
        .filter(|i| i.recorded_paid.is_none() && i.amount > i.received())
        .map(|i| (i, i.amount - i.received()))
        .collect();
    json!({ "as_imported": aging(&as_imported), "after_confirming_matches": aging(&confirmed) })
}

fn recurring(l: &Ledger) -> Value {
    let series = |name: &str, account: &str, cadence: &str, needle: &[&str], next: Option<Day>| {
        let txns: Vec<&Txn> = l
            .checking
            .iter()
            .chain(&l.card)
            .filter(|t| {
                t.amount < 0
                    && needle.iter().any(|n| t.desc.starts_with(n))
                    && !t.desc.ends_with("TRIAL")
            })
            .collect();
        let mut txns: Vec<&Txn> = txns;
        txns.sort_by_key(|t| t.date);
        json!({
            "name": name, "account": account, "cadence": cadence, "occurrences": txns.len(),
            "first_on": txns.first().map(|t| t.date.iso()), "last_on": txns.last().map(|t| t.date.iso()),
            "last_amount_minor": txns.last().map(|t| -t.amount), "next_expected_on": next.map(Day::iso),
        })
    };
    let mut out = vec![
        series(
            "Loafly Scheduling",
            "card",
            "monthly",
            &["LOAFLY", "PAYPAL *LOAFLY"],
            Some(d(12, 31).plus(3)),
        ),
        series("ProofBox Timer", "card", "monthly", &["PROOFBOX TIMER"], Some(d(12, 28))),
        series(
            "Harborview Properties rent",
            "checking",
            "monthly",
            &["HARBORVIEW PROPERTIES"],
            Some(d(12, 31).plus(1)),
        ),
        series(
            "Payroll",
            "checking",
            "biweekly",
            &["JUNIPER ST BAKEHOUSE PAYROLL"],
            Some(d(12, 31)),
        ),
    ];
    for &(name, wording, acct, dom, _, _) in RECURRING {
        let account = if acct == Acct::Card { "card" } else { "checking" };
        let next = if dom > 17 { d(12, dom) } else { Day::new(2027, 1, dom) };
        out.push(series(name, account, "monthly", &[wording], Some(next)));
    }
    Value::Array(out)
}

/// Lowest expected checking balance in Dec 28 to Jan 3 and across the next six weeks.
pub struct Outlook {
    pub week_low: i64,
    pub week_low_on: Day,
    pub overall_low: i64,
    pub overall_low_on: Day,
}

/// The card payment due Jan 10 is December's card spending.
pub fn january_card_payment(l: &Ledger) -> i64 {
    l.card
        .iter()
        .filter(|t| t.date.month() == "2026-12" && t.category != "transfer")
        .map(|t| -t.amount)
        .sum()
}

/// Walk the days after the as-of date. `fernhill_late_days` delays INV-1059.
pub fn outlook(l: &Ledger, fernhill_late_days: i32) -> Outlook {
    let out = l.obligations();
    let mut coming = l.expected_inflows();
    for c in &mut coming {
        if c.what.starts_with("INV-1059") {
            c.date = c.date.plus(fernhill_late_days);
        }
    }
    let mut balance = l.closing(Acct::Checking);
    let mut o = Outlook {
        week_low: i64::MAX,
        week_low_on: d(12, 28),
        overall_low: i64::MAX,
        overall_low_on: d(12, 28),
    };
    let card_day = d(12, 31).plus(11);
    let mut day = as_of().plus(1);
    while day <= d(12, 31).plus(28) {
        balance += coming.iter().filter(|c| c.date == day).map(|c| c.amount).sum::<i64>();
        balance -= out.iter().filter(|c| c.date == day).map(|c| c.amount).sum::<i64>();
        if day == card_day {
            balance -= january_card_payment(l);
        }
        if day >= d(12, 28) && day <= d(12, 31).plus(3) && balance < o.week_low {
            (o.week_low, o.week_low_on) = (balance, day);
        }
        if balance < o.overall_low {
            (o.overall_low, o.overall_low_on) = (balance, day);
        }
        day = day.plus(1);
    }
    o
}

fn forecast(l: &Ledger) -> Value {
    let due = |items: Vec<Due>| -> Vec<Value> {
        items.iter().map(|o| json!({ "date": o.date.iso(), "what": o.what, "amount_minor": o.amount, "kind": o.kind })).collect()
    };
    let view = |late: i32| {
        let o = outlook(l, late);
        json!({
            "fernhill_inv_1059_days_late": late,
            "week_low_minor": o.week_low, "week_low_on": o.week_low_on.iso(),
            "six_week_low_minor": o.overall_low, "six_week_low_on": o.overall_low_on.iso(),
        })
    };
    let overdue: Vec<Value> = l
        .invoices
        .iter()
        .filter(|i| i.due <= as_of() && i.amount > i.received())
        .map(|i| json!({ "number": i.number, "open_minor": i.amount - i.received(), "due_on": i.due.iso() }))
        .collect();
    json!({
        "account": "checking",
        "rules": [
            "Start from the checking balance on the as-of date.",
            "Count open invoices on their due date and payouts already on their way.",
            "Do not count the missing Square transfer, overdue invoices or sales not yet made.",
            "Card charges leave checking when the card is paid on Jan 10.",
        ],
        "opening_minor": l.closing(Acct::Checking),
        "obligations_through_jan_28": due(l.obligations()),
        "expected_inflows": due(l.expected_inflows()),
        "overdue_not_counted": overdue,
        "card_payment_2027_01_11_minor": january_card_payment(l),
        "expected_case": view(0),
        "fernhill_two_weeks_late": view(14),
    })
}

fn scenarios(l: &Ledger) -> Value {
    let inv = |numbers: &[&str]| -> Vec<Value> {
        l.invoices
            .iter()
            .filter(|i| numbers.contains(&i.number.as_str()))
            .map(|i| {
                json!({ "number": i.number, "customer": i.customer, "due_on": i.due.iso(),
                "amount_minor": i.amount, "received_minor": i.received() })
            })
            .collect()
    };
    let bill = |number: &str| {
        l.bills.iter().find(|b| b.number == number).map_or(Value::Null, |b| json!({
            "vendor": b.vendor, "number": b.number, "issued_on": b.issued.iso(), "due_on": b.due.iso(),
            "amount_minor": b.amount, "paid_on": b.paid.iter().map(|d| d.iso()).collect::<Vec<_>>(),
        }))
    };
    let refund = l.square_refunds.first().map(|r| (r, &l.sales[r.sale]));
    let normal = d(9, 15);
    let dup_amount =
        l.transfers.iter().find(|t| t.landed == Some(d(11, 6))).map_or(0, |t| t.amount);
    let delayed = l.payouts.iter().find(|p| p.id == "po_1JSB20261211").map_or(Value::Null, payout);
    let missing = l.transfers.iter().find(|t| t.activity == d(12, 12)).map_or(0, |t| t.amount);
    json!({
        "S01": { "square_transfer": transfer(l, normal),
            "stripe_payout": l.payouts.iter().find(|p| p.sent >= normal).map(payout) },
        "S02": refund.map(|(r, s)| json!({
            "refund_id": r.id, "refund_minor": s.total(), "refunded_on": r.date.iso(),
            "sale_id": s.id, "sale_date": s.date.iso(), "sale_paid_out_on": "2026-11-12",
            "netted_from": transfer(l, r.date),
            "tips_minor": l.sales.iter().map(|s| s.tip).sum::<i64>(),
            "tax_minor": l.sales.iter().map(|s| s.tax).sum::<i64>(),
        })),
        "S03": { "payout": delayed, "normal_arrival_on": "2026-12-14", "arrived_on": "2026-12-16" },
        "S04": { "transfer": transfer(l, d(12, 12)), "net_minor": missing, "in_bank": false },
        "S05": { "deposit_on": "2026-12-09", "deposit_minor": 341_775, "text": "FERNHILL HOSP GRP ACH",
            "invoices": inv(&["INV-1048", "INV-1051", "INV-1053"]) },
        "S06": { "invoices": inv(&["INV-1044", "INV-1039"]), "partial_payment_on": "2026-12-02",
            "partial_payment_minor": 60_000, "marigold_usual_days_late": 12,
            "promise": { "invoice": "INV-1039", "promised_on": "2026-12-11", "amount_minor": 246_000,
                "recorded_at": "2026-12-01", "kept": false } },
        "S07a": { "bill": bill("CF-20931"), "also_in_bill_list_as": "CF 20931",
            "files": ["pdf/cascade-flour-dec.pdf", "pdf/scan_0047.pdf", "bills/vendor-bills.csv"] },
        "S07b": { "bill": bill("ND-7716"), "extra_paid_minor": 64_280 },
        "S07c": { "vendor": "Cascade Flour Co.", "credit_number": "CM-118", "amount_minor": 21_200,
            "issued_on": "2026-10-28", "reason": "Damaged bags", "applied": false },
        "S08": { "sku": "BF-BREAD", "price_minor": 2_850, "old_pack_lb": 50, "new_pack_lb": 44,
            "old_unit_cost_micro_usd_per_lb": 570_000, "new_unit_cost_micro_usd_per_lb": 647_727,
            "change_ppm": 136_364, "last_old_bill_date": "2026-09-30", "first_new_from": "2026-10-05",
            "fuel_surcharge_minor": 1_800, "fuel_surcharge_first_month": "2026-11" },
        "S09": { "contract_rate_ppm": HARBOR_PPM, "contract_fixed_minor": HARBOR_FIXED,
            "contract_monthly_minor": HARBOR_MONTHLY, "november_rate_ppm": HARBOR_NEW_PPM,
            "new_fee_name": "Network access fee", "new_fee_minor": HARBOR_NETWORK,
            "new_fee_charged_on": "2026-12-03", "december_statement": null,
            "november_overcharge_minor": overcharge(l) },
        "S10": { "loafly": { "old_minor": 4_900, "new_minor": 6_400, "first_new_on": "2026-11-03",
                "bank_spellings": ["LOAFLY *SCHED", "LOAFLY SCHEDULING", "PAYPAL *LOAFLY"] },
            "proofbox": { "trial_on": "2026-10-14", "trial_minor": 100, "monthly_from": "2026-10-28",
                "monthly_minor": 1_900 },
            "other_steady_charges": RECURRING.len() },
        "S11": { "week_start": "2026-12-28", "week_end": "2027-01-03",
            "payroll": { "date": "2026-12-31", "amount_minor": 794_000 },
            "rent": { "date": "2027-01-01", "amount_minor": 320_000 },
            "bills": [bill("ND-7790"), bill("CF-20988"), bill("SR-2026DEC")],
            "invoices": inv(&["INV-1059", "INV-1062"]) },
        "S12": { "dispute_id": "dp_1JSB1208", "charge": "ch_3JSBCATER1103", "amount_minor": 38_600,
            "fee_minor": STRIPE_DISPUTE_FEE, "sale_on": "2026-11-03", "notice_on": "2026-12-08",
            "evidence_due_on": "2026-12-22", "reason": "product_not_received",
            "evidence_present": ["invoice", "receipt", "processor_notice"],
            "evidence_missing": ["delivery_proof"],
            "older_won": { "dispute_id": "dp_1JSB0603", "amount_minor": 12_400, "opened_on": "2026-06-03" } },
        "S13": { "deposit_on": "2026-12-15", "deposit_minor": 48_000, "text": "T ROWAN",
            "candidates": inv(&["INV-1055", "INV-1057"]), "must_stay_proposed": true },
        "S14": { "first_on": "2026-11-06", "repeated_on": "2026-11-09", "amount_minor": dup_amount },
        "S15": { "po": "PO-3312", "bill": "CF-20931", "receiving": "RCV-0887", "sku": "BF-BREAD",
            "ordered": 40, "received": 38, "billed": 40, "received_on": "2026-12-03",
            "unit_price_minor": 2_850, "billed_not_received_minor": 5_700 },
        "S16": { "savings_file": "bank/savings-9082.csv", "encoding": "windows-1252", "delimiter": ";",
            "date_order": "dmy", "number_style": "1.234,56",
            "checking_malformed_rows": 1, "checking_repeated_rows": 1,
            "repeated_row": l.checking.iter().find(|t| t.repeated_in_file).map(|t| json!({
                "date": t.date.iso(), "text": t.desc, "amount_minor": t.amount })) },
        "S17": { "file": "pdf/northbank-nd-7790.pdf", "bill": bill("ND-7790"), "needs": "ocr" },
    })
}

/// What Harborline charged in November above the contract rate, plus the new fee.
fn overcharge(l: &Ledger) -> i64 {
    l.harbor
        .iter()
        .filter(|t| t.date.month() == "2026-11")
        .map(|t| t.discount() - share(t.amount, HARBOR_PPM))
        .sum::<i64>()
        + HARBOR_NETWORK
}

/// Ingredient use over the eight weeks to today, and what restores four weeks of stock. Use is
/// what the items sold and the recipes explain, or what was bought when that is over half as much
/// again: the bakery also sells to shops and cafes, whose orders list no items. Millionths of the
/// unit the stock is counted in.
fn reorder(l: &Ledger) -> Value {
    let (from, to) = (d(10, 23), d(12, 17));
    // Sold in the period, by SKU, in whole items.
    let mut wanted: BTreeMap<&str, i128> = BTreeMap::new();
    for sale in l.sales.iter().filter(|s| s.date >= from && s.date <= to) {
        for &(item, qty) in &sale.items {
            *wanted.entry(MENU[item].sku).or_default() += i128::from(qty) * 1_000_000;
        }
    }
    // Menu items that go into other menu items come last in this order, so one pass over each
    // item's recipe is enough once everything that uses it has been added.
    let order = ["JSB-502", "JSB-402", "JSB-401"].into_iter().chain(
        MENU.iter().map(|i| i.sku).filter(|s| !["JSB-502", "JSB-402", "JSB-401"].contains(s)),
    );
    for item in order {
        let made = wanted.get(item).copied().unwrap_or(0);
        for &(_, ingredient, quantity, unit, makes) in RECIPES.iter().filter(|r| r.0 == item) {
            // Ounces are counted in pounds.
            let over = i128::from(makes) * if unit == "oz" { 16 } else { 1 };
            let each = (quantity.parse::<i128>().unwrap_or(0) * 1_000_000 + over / 2) / over;
            *wanted.entry(ingredient).or_default() += (made * each + 500_000) / 1_000_000;
        }
    }
    let rows: BTreeMap<&str, Value> = INGREDIENTS
        .iter()
        .map(|&(sku, _, unit, on_hand)| {
            let used = wanted.get(sku).copied().unwrap_or(0);
            let deliveries: Vec<i64> = l
                .bills
                .iter()
                .filter(|b| b.in_list && b.issued >= from && b.issued <= to)
                .flat_map(|b| b.lines.iter().filter(|x| x.sku == sku).map(|x| x.qty * x.pack))
                .collect();
            let bought = i128::from(deliveries.iter().sum::<i64>()) * 1_000_000;
            let by_buying = used > 0 && deliveries.len() > 1 && bought * 2 > used * 3;
            let weekly = (if by_buying { bought } else { used } + 4) / 8;
            let short = (weekly * 4 - i128::from(on_hand) * 1_000_000).max(0);
            let row = json!({ "unit": unit, "on_hand_micro": on_hand * 1_000_000,
                "used_8_weeks_micro": used as i64, "bought_8_weeks_micro": bought as i64,
                "from_purchases": by_buying, "weekly_use_micro": weekly as i64,
                "suggested_quantity_micro": ((short + 999_999) / 1_000_000 * 1_000_000) as i64 });
            (sku, row)
        })
        .collect();
    json!({ "from": from.iso(), "to": to.iso(), "ingredients": rows })
}

pub fn build(l: &Ledger, seed: u32) -> Value {
    let checking = l.closing(Acct::Checking);
    let savings = l.closing(Acct::Savings);
    json!({
        "business": crate::BUSINESS_NAME,
        "currency": "USD",
        "as_of": crate::AS_OF,
        "history_start": start().iso(),
        "seed": seed,
        "rates": {
            "square": { "rate_ppm": SQUARE_PPM, "fixed_minor": SQUARE_FIXED, "fees_returned_on_refund": false,
                "source": "https://squareup.com/help/us/en/article/5068-learn-about-square-s-fees" },
            "stripe": { "rate_ppm": STRIPE_PPM, "fixed_minor": STRIPE_FIXED, "dispute_fee_minor": STRIPE_DISPUTE_FEE,
                "source": "https://stripe.com/us/payments/pricing" },
            "harborline": { "fictional": true, "rate_ppm": HARBOR_PPM, "fixed_minor": HARBOR_FIXED },
        },
        "balances": {
            "checking_minor": checking, "savings_minor": savings,
            "cash_available_minor": checking + savings, "bank_through": crate::AS_OF,
            "checking_opening_minor": l.checking_opening, "savings_opening_minor": l.savings_opening,
            "card_owed_minor": -l.closing(Acct::Card),
        },
        "records": {
            "square_sales": l.sales.len(), "square_refunds": l.square_refunds.len(),
            "square_transfers": l.transfers.len(), "stripe_balance_rows": l.stripe.len(),
            "stripe_payouts": l.payouts.len(), "harborline_transactions": l.harbor.len(),
            "harborline_batches": l.batches.len(), "checking_transactions": l.checking.len(),
            "savings_transactions": l.savings.len(), "card_transactions": l.card.len(),
            "invoices": l.invoices.len(), "bills": l.bills.len(),
        },
        "scenarios": scenarios(l),
        "monthly_cash": monthly(l),
        "fees": fees(l),
        "payout_map": payout_map(l),
        "receivables": receivables(l),
        "category_spend_minor": categories(l),
        "recurring": recurring(l),
        "forecast": forecast(l),
        "reorder": reorder(l),
    })
}
