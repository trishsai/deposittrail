//! Which line of inquiry each way of asking reaches, and which are not understood.
#![allow(clippy::unwrap_used)]

use dt_core::agent::rules::Intent::{self, *};
use dt_core::agent::rules::plan::{self, NameKind, Named, Names};
use dt_core::api::types::RefKind;

fn names() -> Names {
    let named = |kind, id, name: &str| Named { kind, id, name: name.into() };
    Names(vec![
        named(NameKind::Vendor, 1, "Cascade Flour Co."),
        named(NameKind::Vendor, 2, "Northbank Dairy"),
        named(NameKind::Customer, 1, "Fernhill Hotel"),
        named(NameKind::Customer, 2, "Marigold Market"),
        named(NameKind::Processor, 1, "Square"),
        named(NameKind::Processor, 2, "Stripe"),
        named(NameKind::Subscription, 1, "Loafly"),
    ])
}

fn reach(question: &str, context: Option<RefKind>) -> Intent {
    plan::choose(&plan::read(question, &names()), context)
}

const PHRASINGS: &[(&str, Intent)] = &[
    ("Can we pay Cascade Flour on Friday?", CanPay),
    ("Can we pay this vendor on Friday?", CanPay),
    ("can we pay cascade on monday", CanPay),
    ("could we pay northbank dairy tomorrow", CanPay),
    ("Can I afford the Cascade Flour bill next week?", CanPay),
    ("are we able to pay $2,000 on the 22nd", CanPay),
    ("Is it safe to pay Northbank today?", CanPay),
    ("enough to pay Cascade Flour friday?", CanPay),
    ("should we pay CF-20931 now", CanPay),
    ("can we pay cascade flour frday", CanPay),
    ("Can we pay five hundred dollars tomorrow?", CanPay),
    ("What if our biggest client pays two weeks late?", WhatIf),
    ("What if inventory costs rise 15%?", WhatIf),
    ("what if fernhill pays 10 days late", WhatIf),
    ("What happens if Marigold Market is a month late?", WhatIf),
    ("if flour costs go up 20 percent", WhatIf),
    ("Suppose sales drop 10%", WhatIf),
    ("what if we pay Cascade Flour two weeks late", WhatIf),
    ("whatif rent goes up 5%", WhatIf),
    ("what if supplier prices rise 8%", WhatIf),
    ("Which invoice should I follow up on first?", ChaseFirst),
    ("who owes us money", ChaseFirst),
    ("Who should I chase?", ChaseFirst),
    ("what invoices are overdue", ChaseFirst),
    ("which customers havent paid", ChaseFirst),
    ("any late customers?", ChaseFirst),
    ("Does Fernhill still owe us?", ChaseFirst),
    ("who should we send a reminder to", ChaseFirst),
    ("Which invoices might this transfer pay?", WhichInvoices),
    ("Which invoices might the latest transfer pay?", WhichInvoices),
    ("what invoice does this deposit cover", WhichInvoices),
    ("Which bills look doubled?", DoubledBills),
    ("did we pay anything twice", DoubledBills),
    ("any duplicate bills?", DoubledBills),
    ("Do we have unused vendor credits?", DoubledBills),
    ("any duplicat invoices from suppliers", DoubledBills),
    ("Why is cash tight?", CashWhy),
    ("why is cash tight although sales are up", CashWhy),
    ("Why did sales go up but deposits go down?", CashWhy),
    ("where did the cash go", CashWhy),
    ("Where did all our money go?", CashWhy),
    ("sales are good but we're short on cash, why?", CashWhy),
    ("why are we so broke", CashWhy),
    ("Why did I receive less than I sold yesterday?", DepositShortfall),
    ("why is the deposit short", DepositShortfall),
    ("Why is this payout less than the sales?", DepositShortfall),
    ("I got less money than I sold", DepositShortfall),
    ("why did i recieve less then i sold", DepositShortfall),
    ("Where is the money from these sales?", WhereIsMoney),
    ("wheres the money from tuesday's sales", WhereIsMoney),
    ("Where did this money come from?", WhereIsMoney),
    ("Is any payout missing?", PayoutMissing),
    ("Has this payout arrived?", PayoutMissing),
    ("square payout still hasnt arrived", PayoutMissing),
    ("has stripe not arrived", PayoutMissing),
    ("Which fees changed this quarter?", FeeChange),
    ("why are Square fees up", FeeChange),
    ("what is our effective rate", FeeChange),
    ("is Stripe charging us more", FeeChange),
    ("any new feees?", FeeChange),
    ("which subscripton renewed", SubscriptionsUp),
    ("What bills could hurt next week's cash balance?", BillsAhead),
    ("what's due this week", BillsAhead),
    ("Can we pay payroll?", BillsAhead),
    ("how much do we owe", BillsAhead),
    ("Are any supplier prices rising?", SupplierPrices),
    ("Are this supplier's prices rising?", SupplierPrices),
    ("is flour getting more expensive", SupplierPrices),
    ("did Cascade Flour raise their price", SupplierPrices),
    ("vender prices going up?", SupplierPrices),
    ("What documents are missing for this chargeback?", ChargebackDocs),
    ("what evidence do we need for the disputes", ChargebackDocs),
    ("chargback deadline?", ChargebackDocs),
    ("Which subscriptions became more expensive?", SubscriptionsUp),
    ("did Loafly go up", SubscriptionsUp),
    ("any subscripton price increases", SubscriptionsUp),
    ("How much did we spend on software?", Spent),
    ("how much did we spend this month", Spent),
    ("what did we pay Cascade Flour last quarter", Spent),
    ("what did we pay stripe last month", Spent),
    ("how much did we spend on subscriptions", Spent),
    ("how much did we spend on fees in november", Spent),
    ("what are we spending the most on", Spent),
    ("How much have we paid the landlord this year?", Spent),
    ("When will we run out of cash?", CashLeft),
    ("how long will our money last", CashLeft),
    ("how much cash do we have", CashLeft),
    ("are we going to be overdrawn", CashLeft),
    ("do we have enough flour", Stock),
    ("what do we need to reorder", Stock),
    ("when will we run out of butter", Stock),
    ("how much sugar is left", Stock),
    ("Can we spend $500 on Friday?", CanPay),
    ("what if we spend 10% more on flour", WhatIf),
    ("What needs attention?", Overview),
    ("what should I do today", Overview),
];

const NOT_UNDERSTOOD: &[&str] = &[
    "Hello?",
    "What is the weather like?",
    "Cascade Flour",
    "Fernhill Hotel",
    "Tell me a joke",
    "asdf qwer",
    "How are you?",
    "Thanks!",
    "Who is our best baker?",
    "Can you write an email to the landlord?",
    "When do we open on Sunday?",
    "Delete everything",
];

#[test]
fn every_way_of_asking_reaches_its_inquiry() {
    assert!(PHRASINGS.len() >= 60 && NOT_UNDERSTOOD.len() >= 10);
    let wrong: Vec<String> = PHRASINGS
        .iter()
        .filter(|(q, want)| reach(q, None) != *want)
        .map(|(q, want)| format!("{q}: {:?}, wanted {want:?}", reach(q, None)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn what_is_not_clear_is_not_guessed() {
    for q in NOT_UNDERSTOOD {
        assert_eq!(reach(q, None), NotUnderstood, "{q}");
    }
}

/// The questions offered beside a record go where they went before.
#[test]
fn a_question_about_the_open_record_keeps_to_it() {
    for (q, context, want) in [
        ("Which invoices might this transfer pay?", RefKind::BankTransaction, WhichInvoices),
        ("Why is this deposit less than the sales?", RefKind::BankTransaction, DepositShortfall),
        ("Where did this money come from?", RefKind::BankTransaction, WhereIsMoney),
        ("Where is the money from this sale?", RefKind::Sale, WhereIsMoney),
        ("Has this payout arrived?", RefKind::Payout, PayoutMissing),
        ("Has a transfer arrived that might pay this invoice?", RefKind::Invoice, WhichInvoices),
        ("Are this supplier's prices rising?", RefKind::Vendor, SupplierPrices),
        ("Has this charge gone up?", RefKind::RecurringSeries, SubscriptionsUp),
        ("What happened here and what should I do?", RefKind::Exception, Overview),
        ("and this one?", RefKind::VendorBill, SupplierPrices),
        ("Can we pay this on Friday?", RefKind::VendorBill, CanPay),
    ] {
        assert_eq!(reach(q, Some(context)), want, "{q}");
    }
}

#[test]
fn a_name_is_a_name_and_not_a_topic() {
    let read = plan::read("Can we pay Cascade Flour on Friday?", &names());
    assert!(!read.words.iter().any(|w| w == "flour"), "{:?}", read.words);
    assert_eq!(read.first_named(NameKind::Vendor).unwrap().id, 1);
}
