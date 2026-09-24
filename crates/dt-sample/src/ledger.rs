//! The generator's own books: every sale, payout, bank line, invoice and bill, in integer cents.
//! `export` writes the source files from it and `facts` states what is true about it.

use std::collections::BTreeMap;

use crate::base::{Day, Rng, d, share};

pub const START: (i32, u32, u32) = (2025, 12, 15);

pub fn start() -> Day {
    Day::new(START.0, START.1, START.2)
}
pub fn as_of() -> Day {
    d(12, 17)
}

/// Published standard US rates. Sources are recorded in expected-facts.json.
pub const SQUARE_PPM: i64 = 26_000;
pub const SQUARE_FIXED: i64 = 15;
pub const STRIPE_PPM: i64 = 29_000;
pub const STRIPE_FIXED: i64 = 30;
pub const STRIPE_DISPUTE_FEE: i64 = 1_500;
/// The fictional processor's contract, and the rate it charges from November.
pub const HARBOR_PPM: i64 = 27_500;
pub const HARBOR_NEW_PPM: i64 = 29_500;
pub const HARBOR_FIXED: i64 = 10;
pub const HARBOR_MONTHLY: i64 = 1_000;
pub const HARBOR_NETWORK: i64 = 2_495;

pub const SAVINGS_TARGET: i64 = 1_200_000;
/// Expected balance left at the low point of the collision week.
pub const LOW_POINT_TARGET: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acct {
    Checking,
    Savings,
    Card,
}

#[derive(Debug, Clone)]
pub struct Txn {
    pub date: Day,
    pub desc: String,
    /// Positive is money in (for the card: a payment or credit).
    pub amount: i64,
    /// Spending category key; `income` or `transfer` otherwise.
    pub category: &'static str,
    /// Appears twice in the file but happened once.
    pub repeated_in_file: bool,
}

#[derive(Debug, Clone)]
pub struct Sale {
    pub id: String,
    pub date: Day,
    /// Minutes after midnight, local.
    pub minute: u32,
    pub items: Vec<(usize, i64)>,
    pub net_sales: i64,
    pub tax: i64,
    pub tip: i64,
    pub card: bool,
    pub brand: &'static str,
    pub last4: u32,
}

impl Sale {
    pub fn total(&self) -> i64 {
        self.net_sales + self.tax + self.tip
    }
    pub fn fee(&self) -> i64 {
        if self.card { share(self.total(), SQUARE_PPM) + SQUARE_FIXED } else { 0 }
    }
}

#[derive(Debug, Clone)]
pub struct SquareRefund {
    pub id: String,
    pub date: Day,
    pub sale: usize,
}

/// A Square transfer, Stripe payout or Harborline batch and the bank day it should arrive.
#[derive(Debug, Clone)]
pub struct Payout {
    pub id: String,
    /// Day of the sales or balance activity it carries.
    pub activity: Day,
    pub sent: Day,
    pub expected: Day,
    /// Day it reached the bank, if it did.
    pub landed: Option<Day>,
    pub gross: i64,
    pub refunds: i64,
    pub fees: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripeKind {
    Charge,
    Refund,
    Dispute,
    DisputeReversal,
}

#[derive(Debug, Clone)]
pub struct StripeTxn {
    pub id: String,
    pub source: String,
    pub date: Day,
    pub minute: u32,
    pub kind: StripeKind,
    pub gross: i64,
    pub fee: i64,
    pub customer: &'static str,
    pub description: String,
    pub brand: &'static str,
    pub payout: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct HarborTxn {
    pub batch: usize,
    pub date: Day,
    pub minute: u32,
    pub brand: &'static str,
    pub last4: u32,
    pub auth: u32,
    pub amount: i64,
    pub rate_ppm: i64,
}

impl HarborTxn {
    pub fn discount(&self) -> i64 {
        share(self.amount, self.rate_ppm)
    }
}

#[derive(Debug, Clone)]
pub struct Invoice {
    pub number: String,
    pub customer: &'static str,
    pub issued: Day,
    pub due: Day,
    pub amount: i64,
    /// Money that reached the bank for it, with the day.
    pub paid: Vec<(Day, i64)>,
    /// What the owner's invoicing tool says: paid, or still "Sent".
    pub recorded_paid: Option<Day>,
    pub memo: &'static str,
}

impl Invoice {
    pub fn received(&self) -> i64 {
        self.paid.iter().map(|p| p.1).sum()
    }
}

#[derive(Debug, Clone)]
pub struct BillLine {
    pub sku: &'static str,
    pub description: &'static str,
    pub qty: i64,
    pub unit: &'static str,
    /// Pounds (or units) in one pack.
    pub pack: i64,
    pub pack_unit: &'static str,
    pub unit_price: i64,
    pub kind: &'static str,
}

impl BillLine {
    pub fn total(&self) -> i64 {
        self.qty * self.unit_price
    }
}

#[derive(Debug, Clone)]
pub struct Bill {
    pub vendor: &'static str,
    pub number: String,
    pub issued: Day,
    pub due: Day,
    pub amount: i64,
    pub paid: Vec<Day>,
    pub category: &'static str,
    pub po: &'static str,
    pub lines: Vec<BillLine>,
    /// False for the scanned bill, which only exists as a picture.
    pub in_list: bool,
}

pub struct Item {
    pub sku: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub price: i64,
}

macro_rules! item {
    ($sku:expr, $name:expr, $cat:expr, $price:expr) => {
        Item { sku: $sku, name: $name, category: $cat, price: $price }
    };
}

pub const MENU: &[Item] = &[
    item!("JSB-101", "Butter croissant", "Pastry", 475),
    item!("JSB-102", "Almond croissant", "Pastry", 575),
    item!("JSB-103", "Cinnamon roll", "Pastry", 525),
    item!("JSB-104", "Seasonal scone", "Pastry", 425),
    item!("JSB-201", "Country sourdough loaf", "Bread", 950),
    item!("JSB-202", "Seeded rye loaf", "Bread", 1050),
    item!("JSB-203", "Baguette", "Bread", 450),
    item!("JSB-301", "Drip coffee", "Drinks", 325),
    item!("JSB-302", "Latte", "Drinks", 550),
    item!("JSB-401", "Breakfast sandwich", "Kitchen", 1150),
    item!("JSB-402", "Soup and bread", "Kitchen", 1275),
    item!("JSB-501", "Celebration cake", "Cakes", 4800),
    item!("JSB-502", "Holiday pastry box", "Cakes", 3600),
];

/// Recurring charges: (display name, bank wording, account, day of month, cents, category).
pub const RECURRING: &[(&str, &str, Acct, u32, i64, &str)] = &[
    ("Dockside Pier lease", "DOCKSIDE PIER LEASE ACH", Acct::Checking, 15, 65_000, "rent"),
    ("Brightwave Fiber", "BRIGHTWAVE FIBER AUTOPAY", Acct::Checking, 12, 8_999, "utilities"),
    ("Cedar Mutual Insurance", "CEDAR MUTUAL INS PREM", Acct::Checking, 9, 28_600, "insurance"),
    ("Harbor Linen Service", "HARBOR LINEN SVC", Acct::Checking, 15, 13_800, "other"),
    ("Gatehouse Alarm", "GATEHOUSE ALARM MONITORING", Acct::Checking, 20, 4_200, "utilities"),
    ("Tidewater Waste", "TIDEWATER WASTE HAULING", Acct::Checking, 22, 7_450, "utilities"),
    ("Evergreen Pest Control", "EVERGREEN PEST CTRL", Acct::Checking, 26, 6_500, "other"),
    ("Clearline Mobile", "CLEARLINE MOBILE", Acct::Card, 18, 11_240, "utilities"),
    ("Streamcast Radio", "STREAMCAST RADIO BIZ", Acct::Card, 9, 2_699, "software"),
    ("Ledgerleaf Accounting", "LEDGERLEAF.APP SUB", Acct::Card, 14, 3_500, "software"),
    ("Clearspring Water", "CLEARSPRING WATER CO", Acct::Card, 27, 4_800, "utilities"),
    ("Stackbox Storage", "STACKBOX STORAGE", Acct::Card, 2, 1_199, "software"),
];

pub struct Ledger {
    pub sales: Vec<Sale>,
    pub square_refunds: Vec<SquareRefund>,
    pub transfers: Vec<Payout>,
    pub stripe: Vec<StripeTxn>,
    pub payouts: Vec<Payout>,
    pub harbor: Vec<HarborTxn>,
    pub batches: Vec<Payout>,
    pub invoices: Vec<Invoice>,
    pub bills: Vec<Bill>,
    pub checking: Vec<Txn>,
    pub savings: Vec<Txn>,
    pub card: Vec<Txn>,
    pub checking_opening: i64,
    pub savings_opening: i64,
}

fn txn(date: Day, desc: impl Into<String>, amount: i64, category: &'static str) -> Txn {
    Txn { date, desc: desc.into(), amount, category, repeated_in_file: false }
}

fn every_day(from: Day, to: Day) -> impl Iterator<Item = Day> {
    (from.0..=to.0).map(Day)
}

fn months() -> impl Iterator<Item = (i32, u32)> {
    std::iter::once((2025, 12)).chain((1..=12).map(|m| (2026, m)))
}

const BRANDS: &[&str] =
    &["Visa", "Visa", "Visa", "Mastercard", "Mastercard", "Discover", "American Express"];

fn hex(rng: &mut Rng, n: usize) -> String {
    const C: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    (0..n).map(|_| char::from(*rng.pick(C))).collect()
}

fn make_sale(rng: &mut Rng, date: Day, items: Vec<(usize, i64)>, card: bool) -> Sale {
    let net_sales: i64 = items.iter().map(|&(i, q)| MENU[i].price * q).sum();
    let tax = share(net_sales, 86_250);
    let tip = if card && rng.chance(45) {
        share(net_sales, *rng.pick(&[100_000, 150_000, 180_000]))
    } else {
        0
    };
    Sale {
        id: hex(rng, 22),
        date,
        minute: rng.range(7 * 60, 15 * 60 + 40) as u32,
        items,
        net_sales,
        tax,
        tip,
        card,
        brand: if card { rng.pick(BRANDS) } else { "" },
        last4: rng.range(1000, 9999) as u32,
    }
}

/// Card net (after fees) that the sales of one day would transfer.
fn day_net(sales: &[Sale]) -> i64 {
    sales.iter().filter(|s| s.card).map(|s| s.total() - s.fee()).sum()
}

fn square(seed: u32) -> (Vec<Sale>, Vec<SquareRefund>, Vec<Payout>) {
    let mut rng = Rng::new(seed, "square");
    let mut sales = Vec::new();
    let mut refunds = Vec::new();
    let mut refunded = None;
    for date in every_day(start(), as_of().plus(-1)) {
        let weekend = date.weekday() >= 5;
        let count = if weekend { rng.range(33, 45) } else { rng.range(25, 38) };
        let mut day = Vec::new();
        for _ in 0..count {
            let first = rng.range(0, 10) as usize;
            let mut items = vec![(first, rng.range(1, 2))];
            if rng.chance(28) {
                items.push(((first + rng.range(1, 9) as usize) % 11, 1));
            }
            let card = rng.chance(88);
            day.push(make_sale(&mut rng, date, items, card));
        }
        // The holiday pre-order pickup Saturday: its batch is the one that goes missing.
        if date == d(12, 12) {
            while day_net(&day) < 205_000 {
                let items = vec![(*rng.pick(&[11, 12]), rng.range(1, 3))];
                day.push(make_sale(&mut rng, date, items, true));
            }
        }
        // The $48.60 sale that is refunded a week later, after its money was paid out.
        if date == d(11, 11) {
            refunded = Some(day[0].id.clone());
            let s = &mut day[0];
            s.items = vec![(9, 1), (10, 1), (8, 1), (6, 2)];
            s.net_sales = 1150 + 1275 + 550 + 900;
            s.tax = share(s.net_sales, 86_250);
            s.tip = 4_860 - s.net_sales - s.tax;
            s.card = true;
            s.brand = "Visa";
        }
        day.sort_by(|a, b| (a.minute, &a.id).cmp(&(b.minute, &b.id)));
        sales.append(&mut day);
    }
    if let Some(id) = refunded {
        let sale = sales.iter().position(|s| s.id == id).unwrap_or_default();
        refunds.push(SquareRefund { id: "SQRF48601118JSB".into(), date: d(11, 18), sale });
    }

    let mut transfers = Vec::new();
    for date in every_day(start(), as_of().plus(-1)) {
        let cards: Vec<&Sale> = sales.iter().filter(|s| s.date == date && s.card).collect();
        let gross: i64 = cards.iter().map(|s| s.total()).sum();
        let fees: i64 = cards.iter().map(|s| s.fee()).sum();
        let back: i64 =
            refunds.iter().filter(|r| r.date == date).map(|r| sales[r.sale].total()).sum();
        let expected = date.next_bank_day();
        let missing = date == d(12, 12);
        transfers.push(Payout {
            id: format!("SQD-{}", date.iso().replace('-', "")),
            activity: date,
            sent: date.plus(1),
            expected,
            landed: (!missing && expected <= as_of()).then_some(expected),
            gross,
            refunds: back,
            fees,
            amount: gross - fees - back,
        });
    }
    (sales, refunds, transfers)
}

const ONLINE_CUSTOMERS: &[&str] = &[
    "Priya Natarajan",
    "Marcus Bell",
    "Ines Calloway",
    "Tobias Wren",
    "Hana Okafor",
    "Devon Ashby",
    "Luz Mercado",
    "Felix Arden",
    "Noor Haddad",
    "Cleo Vance",
];

fn stripe_charge(
    rng: &mut Rng,
    date: Day,
    amount: i64,
    description: String,
    customer: &'static str,
) -> StripeTxn {
    StripeTxn {
        id: format!("txn_1J{}", hex(rng, 18)),
        source: format!("ch_3J{}", hex(rng, 18)),
        date,
        minute: rng.range(9 * 60, 15 * 60) as u32,
        kind: StripeKind::Charge,
        gross: amount,
        fee: share(amount, STRIPE_PPM) + STRIPE_FIXED,
        customer,
        description,
        brand: ["visa", "mastercard", "amex"][rng.range(0, 2) as usize],
        payout: None,
    }
}

fn stripe(seed: u32) -> (Vec<StripeTxn>, Vec<Payout>) {
    let mut rng = Rng::new(seed, "stripe");
    let mut txns: Vec<StripeTxn> = Vec::new();
    let mut order = 1000;
    for date in every_day(start(), as_of().plus(-1)) {
        for _ in 0..rng.range(2, 6) {
            order += 1;
            let catering = rng.chance(6);
            let amount = if catering { rng.range(120, 420) * 100 } else { rng.range(1800, 8800) };
            let what = if catering { "Catering order" } else { "Online order" };
            let customer = *rng.pick(ONLINE_CUSTOMERS);
            txns.push(stripe_charge(
                &mut rng,
                date,
                amount,
                format!("{what} #JSB-{order}"),
                customer,
            ));
        }
    }
    // Fixed events. Each replaces nothing, so the day has one extra charge.
    let mut disputed =
        stripe_charge(&mut rng, d(11, 3), 38_600, "Catering order #C-1103".into(), "Orla Penrose");
    disputed.source = "ch_3JSBCATER1103".into();
    let mut older =
        stripe_charge(&mut rng, d(5, 12), 12_400, "Catering order #C-0512".into(), "Marcus Bell");
    older.source = "ch_3JSBCATER0512".into();
    // A large order so the Dec 9 payout stays positive after the dispute is taken.
    let big =
        stripe_charge(&mut rng, d(12, 8), 64_500, "Catering order #C-1208".into(), "Hana Okafor");
    let adjust =
        |id: &str, source: &str, date: Day, kind, gross, fee, description: &str, customer| {
            StripeTxn {
                id: id.into(),
                source: source.into(),
                date,
                minute: 11 * 60,
                kind,
                gross,
                fee,
                customer,
                description: description.into(),
                brand: "visa",
                payout: None,
            }
        };
    let mut fixed = vec![
        disputed,
        older,
        big,
        adjust(
            "txn_1JSBDISPUTE0603",
            "dp_1JSB0603",
            d(6, 3),
            StripeKind::Dispute,
            -12_400,
            STRIPE_DISPUTE_FEE,
            "Dispute for ch_3JSBCATER0512",
            "Marcus Bell",
        ),
        adjust(
            "txn_1JSBDISPUTEWON0707",
            "dp_1JSB0603",
            d(7, 7),
            StripeKind::DisputeReversal,
            12_400,
            0,
            "Dispute won for ch_3JSBCATER0512",
            "Marcus Bell",
        ),
        adjust(
            "txn_1JSBDISPUTE1208",
            "dp_1JSB1208",
            d(12, 8),
            StripeKind::Dispute,
            -38_600,
            STRIPE_DISPUTE_FEE,
            "Dispute for ch_3JSBCATER1103",
            "Orla Penrose",
        ),
    ];
    // Ordinary refunds. Stripe keeps the fee on a refunded charge.
    for (i, month) in [2u32, 4, 8, 10].into_iter().enumerate() {
        let original = txns.iter().find(|t| t.date == d(month, 6) && t.gross < 12_000);
        if let Some(o) = original {
            let mut r =
                adjust("", "", d(month, 9), StripeKind::Refund, -o.gross, 0, "", o.customer);
            r.id = format!("txn_1JSBREFUND{i}");
            r.source = format!("re_3JSBREFUND{i}");
            r.description = format!("Refund for {}", o.source);
            fixed.push(r);
        }
    }
    txns.append(&mut fixed);
    txns.sort_by(|a, b| (a.date, a.minute, &a.id).cmp(&(b.date, b.minute, &b.id)));

    let mut payouts = Vec::new();
    for created in every_day(start(), as_of()).filter(|c| c.is_bank_day()) {
        let index = payouts.len();
        let (mut gross, mut fees, mut refunds) = (0, 0, 0);
        let mut activity = created;
        // Stripe holds a balance that is not positive until later sales cover it.
        let waiting: i64 = txns
            .iter()
            .filter(|t| t.payout.is_none() && t.date < created)
            .map(|t| t.gross - t.fee)
            .sum();
        if waiting <= 0 {
            continue;
        }
        for t in txns.iter_mut().filter(|t| t.payout.is_none() && t.date < created) {
            t.payout = Some(index);
            activity = activity.min(t.date);
            fees += t.fee;
            if t.kind == StripeKind::Charge || t.kind == StripeKind::DisputeReversal {
                gross += t.gross;
            } else {
                refunds -= t.gross;
            }
        }
        let expected = created.next_bank_day();
        // The delayed payout: created Friday Dec 11, lands Wednesday instead of Monday.
        let arrival = if created == d(12, 11) { d(12, 16) } else { expected };
        payouts.push(Payout {
            id: format!("po_1JSB{}", created.iso().replace('-', "")),
            activity,
            sent: created,
            expected,
            landed: (arrival <= as_of()).then_some(arrival),
            gross,
            refunds,
            fees,
            amount: gross - refunds - fees,
        });
    }
    (txns, payouts)
}

fn harbor(seed: u32) -> (Vec<HarborTxn>, Vec<Payout>) {
    let mut rng = Rng::new(seed, "harbor");
    let mut txns = Vec::new();
    let mut batches: Vec<Payout> = Vec::new();
    for date in every_day(start(), as_of().plus(-1)) {
        let index = batches.len();
        let rate = if date >= d(11, 1) { HARBOR_NEW_PPM } else { HARBOR_PPM };
        let mut minutes: Vec<u32> =
            (0..rng.range(8, 18)).map(|_| rng.range(10 * 60, 17 * 60) as u32).collect();
        minutes.sort_unstable();
        let (mut gross, mut fees) = (0, 0);
        for minute in minutes {
            let t = HarborTxn {
                batch: index,
                date,
                minute,
                brand: ["VISA", "MC", "DISC"][rng.range(0, 2) as usize],
                last4: rng.range(1000, 9999) as u32,
                auth: rng.range(100_000, 999_999) as u32,
                amount: rng.range(13, 68) * 25,
                rate_ppm: rate,
            };
            gross += t.amount;
            fees += t.discount() + HARBOR_FIXED;
            txns.push(t);
        }
        let expected = date.next_bank_day();
        batches.push(Payout {
            id: format!("{:04}", 411 + index),
            activity: date,
            sent: date,
            expected,
            landed: (expected <= as_of()).then_some(expected),
            gross,
            refunds: 0,
            fees,
            amount: gross - fees,
        });
    }
    (txns, batches)
}

/// (customer, bank wording, days late they usually pay)
pub const CUSTOMERS: &[(&str, &str, i32)] = &[
    ("Fernhill Hotel", "FERNHILL HOSP GRP ACH", 0),
    ("Alder & Pine Cafe", "ALDER AND PINE CAFE ACH", 2),
    ("Marigold Market", "MARIGOLD MKT ACH", 12),
    ("Lantern Street Books", "LANTERN ST BOOKS PAYMENT", 0),
    ("Bayview Co-op", "BAYVIEW COOPERATIVE ACH", 1),
    ("Quill & Kettle", "QUILL KETTLE LLC ACH", 0),
    ("Rowan & Daughters Grocery", "ROWAN DAUGHTERS GROC", 0),
    ("Tessa Rowan Events", "TESSA ROWAN EVENTS", 0),
];

pub fn bank_wording(customer: &str) -> &'static str {
    CUSTOMERS.iter().find(|c| c.0 == customer).map_or("ACH CREDIT", |c| c.1)
}

fn invoices(seed: u32) -> Vec<Invoice> {
    let mut rng = Rng::new(seed, "invoices");
    let make = |n: u32, customer, issued: Day, due: Day, amount| Invoice {
        number: format!("INV-{n}"),
        customer,
        issued,
        due,
        amount,
        paid: Vec::new(),
        recorded_paid: None,
        memo: "Wholesale bakery order",
    };
    let mut list = Vec::new();
    // INV-1001 to INV-1038: a year of orders that were all paid and recorded.
    // Fernhill pays on the due date; Marigold about twelve days after it.
    let regulars = [
        "Fernhill Hotel",
        "Alder & Pine Cafe",
        "Marigold Market",
        "Lantern Street Books",
        "Fernhill Hotel",
        "Bayview Co-op",
        "Quill & Kettle",
        "Fernhill Hotel",
    ];
    for n in 1001..=1038u32 {
        let customer = regulars[(n - 1001) as usize % regulars.len()];
        let issued = Day::new(2025, 12, 16).plus((n as i32 - 1001) * 75 / 10);
        let terms = if customer == "Fernhill Hotel" { 30 } else { 21 };
        let due = issued.plus(terms);
        let amount = match customer {
            "Fernhill Hotel" => rng.range(1900, 3900),
            "Marigold Market" => rng.range(1100, 2300),
            _ => rng.range(500, 1500),
        } * 100
            + rng.range(0, 3) * 25;
        let late = CUSTOMERS.iter().find(|c| c.0 == customer).map_or(0, |c| c.2);
        let mut inv = make(n, customer, issued, due, amount);
        let paid_on = due.plus(late).on_or_next_bank_day();
        if paid_on < d(12, 1) {
            inv.paid.push((paid_on, amount));
            inv.recorded_paid = Some(paid_on);
        } else {
            // Would still be open: settled early instead, so only the planted invoices are open.
            let early = issued.plus(5).on_or_next_bank_day();
            inv.paid.push((early, amount));
            inv.recorded_paid = Some(early);
        }
        list.push(inv);
    }
    let open = |n, customer, issued, due, amount| make(n, customer, issued, due, amount);
    let paid = |n, customer, issued: Day, amount| {
        let mut i = make(n, customer, issued, issued.plus(14), amount);
        let on = issued.plus(13).on_or_next_bank_day();
        i.paid.push((on, amount));
        i.recorded_paid = Some(on);
        i
    };
    let mut tail = vec![
        open(1039, "Marigold Market", d(10, 21), d(11, 20), 246_000),
        paid(1040, "Lantern Street Books", d(10, 23), 61_450),
        paid(1041, "Bayview Co-op", d(10, 26), 98_200),
        paid(1042, "Quill & Kettle", d(10, 27), 54_000),
        paid(1043, "Fernhill Hotel", d(10, 28), 287_500),
        open(1044, "Alder & Pine Cafe", d(10, 29), d(11, 28), 118_000),
        paid(1045, "Bayview Co-op", d(11, 2), 112_300),
        paid(1046, "Lantern Street Books", d(11, 4), 73_825),
        paid(1047, "Quill & Kettle", d(11, 6), 66_000),
        open(1048, "Fernhill Hotel", d(11, 9), d(12, 9), 124_000),
        paid(1049, "Alder & Pine Cafe", d(11, 9), 89_000),
        paid(1050, "Bayview Co-op", d(11, 10), 104_750),
        open(1051, "Fernhill Hotel", d(11, 10), d(12, 9), 86_550),
        paid(1052, "Lantern Street Books", d(11, 11), 57_200),
        open(1053, "Fernhill Hotel", d(11, 12), d(12, 9), 131_225),
        paid(1054, "Quill & Kettle", d(11, 13), 71_500),
        open(1055, "Rowan & Daughters Grocery", d(11, 18), d(12, 18), 48_000),
        paid(1056, "Bayview Co-op", d(11, 19), 95_300),
        open(1057, "Tessa Rowan Events", d(11, 20), d(12, 21), 48_000),
        paid(1058, "Lantern Street Books", d(11, 20), 64_900),
        open(1059, "Fernhill Hotel", d(11, 24), d(12, 24), 390_000),
        paid(1060, "Alder & Pine Cafe", d(11, 25), 82_600),
        paid(1061, "Quill & Kettle", d(11, 27), 59_750),
        open(1062, "Fernhill Hotel", d(12, 9), d(1, 1).plus(372), 685_000),
        open(1063, "Bayview Co-op", d(12, 12), d(1, 1).plus(376), 624_000),
        open(1064, "Fernhill Hotel", d(12, 14), d(1, 1).plus(384), 518_000),
        open(1065, "Lantern Street Books", d(12, 16), d(1, 1).plus(386), 426_500),
    ];
    for i in &mut tail {
        // Fernhill's one transfer for three invoices: no invoice numbers in the bank text.
        if ["INV-1048", "INV-1051", "INV-1053"].contains(&i.number.as_str()) {
            i.paid.push((d(12, 9), i.amount));
        }
        if i.number == "INV-1044" {
            i.paid.push((d(12, 2), 60_000));
        }
        if i.number == "INV-1062" {
            i.memo = "Holiday banquet pastry order";
        }
    }
    list.append(&mut tail);
    list
}

fn line(
    sku: &'static str,
    description: &'static str,
    qty: i64,
    unit: &'static str,
    pack: i64,
    unit_price: i64,
) -> BillLine {
    BillLine {
        sku,
        description,
        qty,
        unit,
        pack,
        // Butter, coffee and produce come in cases sold by weight.
        pack_unit: match (unit, sku) {
            ("bag", _) | ("case", "BUTTER" | "COFFEE" | "FRUIT") => "lb",
            _ => "each",
        },
        unit_price,
        kind: "item",
    }
}

fn fuel() -> BillLine {
    BillLine {
        sku: "",
        description: "Fuel surcharge",
        qty: 1,
        unit: "each",
        pack: 1,
        pack_unit: "each",
        unit_price: 1_800,
        kind: "fuel_surcharge",
    }
}

/// The bread flour line: the price stays, the sack shrinks from 50 lb to 44 lb on Oct 5.
fn flour(qty: i64, on: Day) -> BillLine {
    let pack = if on >= d(10, 5) { 44 } else { 50 };
    line("BF-BREAD", "Bread flour", qty, "bag", pack, 2_850)
}

fn bills(seed: u32) -> Vec<Bill> {
    let mut rng = Rng::new(seed, "bills");
    let mut out: Vec<Bill> = Vec::new();
    let mut push = |vendor: &'static str,
                    number: String,
                    issued: Day,
                    due: Day,
                    category: &'static str,
                    po: &'static str,
                    lines: Vec<BillLine>,
                    paid: Vec<Day>| {
        let amount = lines.iter().map(BillLine::total).sum();
        out.push(Bill {
            vendor,
            number,
            issued,
            due,
            amount,
            paid,
            category,
            po,
            lines,
            in_list: true,
        });
    };
    let on_time = |due: Day| vec![due.on_or_next_bank_day()];

    // Cascade Flour, every two weeks, paid on the due date.
    let mut n = 20_301;
    let mut issued = Day::new(2025, 12, 22);
    while issued <= d(11, 16) {
        n += rng.range(17, 23) as u32;
        let mut lines = vec![
            flour(rng.range(30, 44), issued),
            line("WW-FLOUR", "Whole wheat flour", rng.range(6, 12), "bag", 50, 3_160),
            line("SUGAR", "Cane sugar", rng.range(6, 14), "bag", 50, 3_450),
        ];
        if issued >= d(11, 1) {
            lines.push(fuel());
        }
        let due = issued.plus(20);
        push(
            "Cascade Flour Co.",
            format!("CF-{n}"),
            issued,
            due,
            "inventory",
            "",
            lines,
            on_time(due),
        );
        issued = issued.plus(14);
    }
    let lines = vec![
        flour(40, d(12, 2)),
        line("WW-FLOUR", "Whole wheat flour", 10, "bag", 50, 3_160),
        line("RYE", "Dark rye flour", 12, "bag", 50, 3_100),
        fuel(),
    ];
    push(
        "Cascade Flour Co.",
        "CF-20931".into(),
        d(12, 2),
        d(12, 22),
        "inventory",
        "PO-3312",
        lines,
        Vec::new(),
    );
    let lines = vec![
        flour(44, d(12, 14)),
        line("SUGAR", "Cane sugar", 11, "bag", 50, 3_450),
        line("WW-FLOUR", "Whole wheat flour", 10, "bag", 50, 3_160),
        line("RYE", "Dark rye flour", 11, "bag", 50, 3_100),
        fuel(),
    ];
    push(
        "Cascade Flour Co.",
        "CF-20988".into(),
        d(12, 14),
        d(12, 30),
        "inventory",
        "",
        lines,
        Vec::new(),
    );

    // Northbank Dairy, weekly.
    let dairy = |butter, milk, eggs| {
        vec![
            line("BUTTER", "European butter", butter, "case", 36, 12_600),
            line("MILK", "Whole milk", milk, "case", 4, 1_780),
            line("EGGS", "Cage free eggs", eggs, "case", 180, 4_230),
        ]
    };
    let mut n = 7_250;
    let mut issued = Day::new(2025, 12, 18);
    while issued <= d(11, 28) {
        n += rng.range(6, 9) as u32;
        let due = issued.plus(14);
        let lines = dairy(rng.range(3, 5), rng.range(8, 14), rng.range(2, 4));
        // The week of ND-7716 is billed separately below.
        if issued != d(11, 12) {
            push(
                "Northbank Dairy",
                format!("ND-{n}"),
                issued,
                due,
                "inventory",
                "",
                lines,
                on_time(due),
            );
        }
        issued = issued.plus(7);
    }
    let lines =
        vec![line("BUTTER", "European butter and cream, mixed case", 1, "case", 36, 64_280)];
    push(
        "Northbank Dairy",
        "ND-7716".into(),
        d(11, 12),
        d(11, 26),
        "inventory",
        "",
        lines,
        vec![d(11, 24), d(12, 1)],
    );
    let lines = vec![
        line("BUTTER", "European butter", 5, "case", 36, 12_600),
        line("MILK", "Whole milk", 11, "case", 4, 1_780),
        line("EGGS", "Cage free eggs", 14, "case", 180, 4_230),
    ];
    push(
        "Northbank Dairy",
        "ND-7790".into(),
        d(12, 15),
        d(12, 29),
        "inventory",
        "",
        lines,
        Vec::new(),
    );

    // Other suppliers: paid history, then the open bills of the collision week.
    for (vendor, prefix, sku, what, pack, price, every, base, open_due, open_cents, number) in [
        (
            "Orchard Lane Produce",
            "OL",
            "FRUIT",
            "Seasonal fruit and vegetables",
            25,
            2_200,
            14,
            4100,
            d(12, 28),
            61_240,
            "OL-4188",
        ),
        (
            "Bright Bean Coffee Roasters",
            "BB",
            "COFFEE",
            "Espresso blend",
            5,
            5_400,
            28,
            900,
            d(12, 29),
            54_000,
            "BB-0951",
        ),
        (
            "Summit Packaging",
            "SP",
            "BOXES",
            "Pastry boxes and cups",
            100,
            3_880,
            28,
            300,
            d(12, 31).plus(2),
            38_800,
            "SP-0366",
        ),
    ] {
        let mut n = base;
        let mut issued = Day::new(2025, 12, 19);
        while issued <= d(11, 27) {
            n += rng.range(2, 5);
            let due = issued.plus(14);
            let lines = vec![line(sku, what, rng.range(12, 28), "case", pack, price)];
            push(
                vendor,
                format!("{prefix}-{n:04}"),
                issued,
                due,
                "inventory",
                "",
                lines,
                on_time(due),
            );
            issued = issued.plus(every);
        }
        let lines = vec![line(sku, what, 1, "case", pack, open_cents)];
        push(vendor, number.into(), d(12, 12), open_due, "inventory", "", lines, Vec::new());
    }

    // Sales tax, as the accountant enters it: a bill from the state.
    for (number, issued, due, cents) in [
        ("SR-2025Q4", d(1, 5), d(1, 30), 512_400),
        ("SR-2026Q1", d(4, 3), d(4, 30), 547_900),
        ("SR-2026Q2", d(7, 3), d(7, 31), 566_300),
        ("SR-2026Q3", d(10, 5), d(10, 30), 588_700),
    ] {
        let lines = vec![line("", "Sales tax return", 1, "each", 1, cents)];
        push("State Revenue Office", number.into(), issued, due, "taxes", "", lines, on_time(due));
    }
    let lines = vec![line("", "Sales tax prepayment", 1, "each", 1, 196_000)];
    push(
        "State Revenue Office",
        "SR-2026DEC".into(),
        d(12, 4),
        d(12, 31),
        "taxes",
        "",
        lines,
        Vec::new(),
    );

    for b in &mut out {
        if b.number == "ND-7790" {
            b.in_list = false;
        }
    }
    out.sort_by(|a, b| (a.issued, &a.number).cmp(&(b.issued, &b.number)));
    out
}

fn day_in(y: i32, m: u32, dom: u32) -> Day {
    Day::new(y, m, dom)
}

impl Ledger {
    pub fn build(seed: u32) -> Ledger {
        let (sales, square_refunds, transfers) = square(seed);
        let (stripe, payouts) = stripe(seed);
        let (harbor, batches) = harbor(seed);
        let invoices = invoices(seed);
        let bills = bills(seed);
        let mut l = Ledger {
            sales,
            square_refunds,
            transfers,
            stripe,
            payouts,
            harbor,
            batches,
            invoices,
            bills,
            checking: Vec::new(),
            savings: Vec::new(),
            card: Vec::new(),
            checking_opening: 0,
            savings_opening: 0,
        };
        l.banks(seed);
        l.sweep_and_settle();
        l
    }

    fn banks(&mut self, seed: u32) {
        let mut rng = Rng::new(seed, "bank");
        let end = as_of();
        let mut c: Vec<Txn> = Vec::new();
        let mut card: Vec<Txn> = Vec::new();

        for t in &self.transfers {
            if let Some(on) = t.landed {
                let desc = format!(
                    "SQUARE INC SQ{} JUNIPER ST BAKEH",
                    t.activity.iso()[2..].replace('-', "")
                );
                c.push(txn(on, desc.clone(), t.amount, "income"));
                // The duplicate posting of the Nov 6 deposit.
                if on == d(11, 6) {
                    c.push(txn(d(11, 9), desc, t.amount, "income"));
                }
            }
        }
        for p in &self.payouts {
            if let Some(on) = p.landed {
                c.push(txn(
                    on,
                    format!("STRIPE TRANSFER ST-{}", p.sent.iso().replace('-', "")),
                    p.amount,
                    "income",
                ));
            }
        }
        for b in &self.batches {
            if let Some(on) = b.landed {
                c.push(txn(on, format!("HARBORLINE MSI BATCH {}", b.id), b.amount, "income"));
            }
        }
        // Cash from the till, taken to the branch once a week.
        let mut monday = start();
        while monday.plus(7) <= end {
            let next = monday.plus(7);
            let cash: i64 = self
                .sales
                .iter()
                .filter(|s| !s.card && s.date >= monday && s.date < next)
                .map(Sale::total)
                .sum();
            if cash > 0 {
                c.push(txn(next.on_or_next_bank_day(), "CASH DEPOSIT BRANCH 012", cash, "income"));
            }
            monday = next;
        }
        for i in &self.invoices {
            if ["INV-1048", "INV-1051", "INV-1053"].contains(&i.number.as_str()) {
                continue;
            }
            for &(on, cents) in &i.paid {
                if on <= end && on >= start() {
                    let reference = if i.number == "INV-1044" || i.customer == "Fernhill Hotel" {
                        String::new()
                    } else {
                        format!(" {}", i.number)
                    };
                    c.push(txn(
                        on,
                        format!("{}{reference}", bank_wording(i.customer)),
                        cents,
                        "income",
                    ));
                }
            }
        }
        c.push(txn(d(12, 9), "FERNHILL HOSP GRP ACH", 341_775, "income"));
        c.push(txn(d(12, 15), "T ROWAN", 48_000, "income"));

        // Payroll every second Thursday, ending on the as-of date.
        let mut pay = end;
        while pay >= start() {
            let cents = if pay >= d(7, 1) { 794_000 } else { 762_000 };
            c.push(txn(pay, "JUNIPER ST BAKEHOUSE PAYROLL DD", -cents, "payroll"));
            pay = pay.plus(-14);
        }
        for (y, m) in months() {
            let rent = day_in(y, m, 1).on_or_next_bank_day();
            if rent >= start() && rent <= end {
                c.push(txn(rent, "HARBORVIEW PROPERTIES RENT", -320_000, "rent"));
            }
            for &(_, wording, acct, dom, cents, category) in RECURRING {
                let due = day_in(y, m, dom);
                let on = if acct == Acct::Checking { due.on_or_next_bank_day() } else { due };
                if on >= start() && on <= end {
                    let target = if acct == Acct::Checking { &mut c } else { &mut card };
                    target.push(txn(on, wording, -cents, category));
                }
            }
            let light = day_in(y, m, 8).on_or_next_bank_day();
            if light >= start() && light <= end {
                c.push(txn(
                    light,
                    "CITY LIGHT AND POWER BILLPAY",
                    -rng.range(41_000, 56_000),
                    "utilities",
                ));
            }
            let gas = day_in(y, m, 16).on_or_next_bank_day();
            if gas >= start() && gas <= end {
                c.push(txn(gas, "BAYLINE GAS CO", -rng.range(16_000, 23_000), "utilities"));
            }
            // The fictional processor bills its monthly fees on the third of the next month.
            let fee_day = day_in(y, m, 3).on_or_next_bank_day();
            if fee_day >= d(1, 1) && fee_day <= end {
                let cents = HARBOR_MONTHLY + if y == 2026 && m == 12 { HARBOR_NETWORK } else { 0 };
                c.push(txn(fee_day, "HARBORLINE MSI FEES", -cents, "fees"));
            }
            // Card purchases.
            for (dom, what, lo, hi, category) in [
                (4, "RESTAURANT SUPPLY DEPOT", 14_000, 39_000, "equipment"),
                (11, "BAYSIDE FUEL 0047", 6_500, 11_000, "other"),
                (19, "PRINTWORKS LOCAL ADS", 9_000, 24_000, "marketing"),
                (23, "NEIGHBOR HARDWARE", 2_500, 9_500, "equipment"),
            ] {
                let on = day_in(y, m, dom);
                if on >= start() && on <= end {
                    card.push(txn(on, what, -rng.range(lo, hi), category));
                }
            }
        }
        // Loafly: the same product under three bank spellings, dearer from November.
        for (i, (y, m)) in months().enumerate() {
            let on = day_in(y, m, 3);
            if on >= start() && on <= end {
                let wording = ["LOAFLY *SCHED", "LOAFLY SCHEDULING", "PAYPAL *LOAFLY"][i % 3];
                let cents = if on >= d(11, 1) { 6_400 } else { 4_900 };
                card.push(txn(on, wording, -cents, "software"));
            }
        }
        card.push(txn(d(10, 14), "PROOFBOX TIMER TRIAL", -100, "software"));
        for on in [d(10, 28), d(11, 28)] {
            card.push(txn(on, "PROOFBOX TIMER", -1_900, "software"));
        }

        for b in &self.bills {
            for &on in &b.paid {
                if on >= start() && on <= end {
                    let desc = format!("{} ACH PMT", b.vendor.to_uppercase().replace('.', ""));
                    c.push(txn(on, desc, -b.amount, b.category));
                }
            }
        }

        // Pay the card on the 10th for the month before.
        card.sort_by(|a, b| (a.date, &a.desc).cmp(&(b.date, &b.desc)));
        let mut payments = Vec::new();
        for m in 1..=12u32 {
            let due = d(m, 10).on_or_next_bank_day();
            if due > end {
                continue;
            }
            let (py, pm) = if m == 1 { (2025, 12) } else { (2026, m - 1) };
            let owed: i64 = card
                .iter()
                .filter(|t| t.date.month() == format!("{py}-{pm:02}"))
                .map(|t| -t.amount)
                .sum();
            c.push(txn(due, "FIRST CEDAR BUSINESS VISA PAYMENT 3306", -owed, "transfer"));
            payments.push(txn(due, "PAYMENT RECEIVED - THANK YOU", owed, "transfer"));
        }
        card.append(&mut payments);
        card.sort_by(|a, b| (a.date, &a.desc).cmp(&(b.date, &b.desc)));
        c.sort_by(|a, b| (a.date, &a.desc, a.amount).cmp(&(b.date, &b.desc, b.amount)));
        if let Some(t) =
            c.iter_mut().find(|t| t.date >= d(3, 2) && t.desc.starts_with("BAYLINE GAS"))
        {
            t.repeated_in_file = true;
        }
        self.checking = c;
        self.card = card;
    }

    /// Move spare cash to savings once a month, then choose the opening balances so that the
    /// as-of balances are the planned ones.
    fn sweep_and_settle(&mut self) {
        let target = self.target_balance();
        let flows: i64 = self.checking.iter().map(|t| t.amount).sum();
        // With no transfers the closing balance would be opening + flows; transfers move it.
        let mut sweeps: Vec<(Day, i64)> = Vec::new();
        let mut running = 0;
        let mut at = 0;
        let base = 2_200_000;
        for m in 1..=11u32 {
            let on = d(m, 24).on_or_next_bank_day();
            while at < self.checking.len() && self.checking[at].date <= on {
                running += self.checking[at].amount;
                at += 1;
            }
            let moved: i64 = sweeps.iter().map(|s| s.1).sum();
            let balance = base + running - moved;
            let spare = (balance - 2_000_000) / 50_000 * 50_000;
            // Money only comes back from savings when checking would get thin.
            if spare >= 100_000 || balance < 1_200_000 {
                sweeps.push((on, spare));
            }
        }
        // A last, exact move in early December lands the closing balance near the plan.
        let moved: i64 = sweeps.iter().map(|s| s.1).sum();
        let rough = base + flows - moved - target;
        sweeps.push((d(12, 7), rough / 10_000 * 10_000));
        let mut savings = Vec::new();
        for &(on, cents) in &sweeps {
            if cents == 0 {
                continue;
            }
            let (from_checking, to_savings) = if cents > 0 {
                ("ONLINE TRANSFER TO SAVINGS 9082", "Transfer from checking 4417")
            } else {
                ("ONLINE TRANSFER FROM SAVINGS 9082", "Transfer to checking 4417")
            };
            self.checking.push(txn(on, from_checking, -cents, "transfer"));
            savings.push(txn(on, to_savings, cents, "transfer"));
        }
        self.checking.sort_by(|a, b| (a.date, &a.desc, a.amount).cmp(&(b.date, &b.desc, b.amount)));
        let after: i64 = self.checking.iter().map(|t| t.amount).sum();
        self.checking_opening = target - after;

        for (y, m) in months() {
            let last = if m == 12 { Day::new(y, 12, 31) } else { Day::new(y, m + 1, 1).plus(-1) };
            if last <= as_of() {
                let cents = 1_100 + i64::from(m) * 17;
                savings.push(txn(last, "Interest paid – Première Savings", cents, "income"));
            }
        }
        savings.sort_by(|a, b| (a.date, &a.desc).cmp(&(b.date, &b.desc)));
        let in_savings: i64 = savings.iter().map(|t| t.amount).sum();
        self.savings_opening = SAVINGS_TARGET - in_savings;
        self.savings = savings;
    }

    /// The as-of checking balance that leaves `LOW_POINT_TARGET` at the bottom of the week of
    /// Dec 28, given what is owed and expected until Jan 3.
    fn target_balance(&self) -> i64 {
        let out: i64 = self
            .obligations()
            .iter()
            .filter(|o| o.date <= d(12, 31).plus(3))
            .map(|o| o.amount)
            .sum();
        let coming: i64 = self
            .expected_inflows()
            .iter()
            .filter(|o| o.date <= d(12, 31).plus(3))
            .map(|o| o.amount)
            .sum();
        LOW_POINT_TARGET + out - coming
    }

    pub fn closing(&self, account: Acct) -> i64 {
        match account {
            Acct::Checking => {
                self.checking_opening + self.checking.iter().map(|t| t.amount).sum::<i64>()
            }
            Acct::Savings => {
                self.savings_opening + self.savings.iter().map(|t| t.amount).sum::<i64>()
            }
            Acct::Card => self.card.iter().map(|t| t.amount).sum(),
        }
    }

    /// Money that leaves checking after the as-of date, through Jan 28.
    pub fn obligations(&self) -> Vec<Due> {
        let mut out = Vec::new();
        for b in self.bills.iter().filter(|b| b.paid.is_empty()) {
            out.push(Due::new(b.due, format!("{} {}", b.vendor, b.number), b.amount, "bill"));
        }
        for date in [d(12, 31), d(12, 31).plus(14), d(12, 31).plus(28)] {
            out.push(Due::new(date, "Payroll", 794_000, "recurring"));
        }
        out.push(Due::new(d(12, 31).plus(1), "Harborview Properties rent", 320_000, "recurring"));
        for (y, m, last) in [(2026, 12, 31), (2027, 1, 28)] {
            for &(name, _, acct, dom, cents, _) in RECURRING {
                let due = Day::new(y, m, dom);
                if acct == Acct::Checking && due > as_of() && due.0 <= Day::new(y, m, last).0 {
                    out.push(Due::new(due, name, cents, "recurring"));
                }
            }
        }
        out.sort_by(|a, b| (a.date, &a.what).cmp(&(b.date, &b.what)));
        out
    }

    /// Money already on its way or owed to the business and not yet received.
    /// The missing Square transfer and overdue invoices are listed separately, not counted.
    pub fn expected_inflows(&self) -> Vec<Due> {
        let mut out = Vec::new();
        for p in self.payouts.iter().filter(|p| p.landed.is_none()) {
            out.push(Due::new(p.expected, format!("Stripe payout {}", p.id), p.amount, "payout"));
        }
        for i in &self.invoices {
            let open = i.amount - i.received();
            if open > 0 && i.due > as_of() {
                out.push(Due::new(i.due, format!("{} {}", i.number, i.customer), open, "invoice"));
            }
        }
        out.sort_by(|a, b| (a.date, &a.what).cmp(&(b.date, &b.what)));
        out
    }

    /// Fees withheld or billed by each processor per month: processor, month, fee name, cents.
    pub fn fees(&self) -> BTreeMap<(&'static str, String, &'static str), i64> {
        let mut out = BTreeMap::new();
        let mut add = |p, day: String, name, cents: i64| {
            if cents != 0 {
                *out.entry((p, day, name)).or_insert(0) += cents;
            }
        };
        for s in self.sales.iter().filter(|s| s.card) {
            add("square", s.date.month(), "Processing fee", s.fee());
        }
        for t in &self.stripe {
            let name = if t.kind == StripeKind::Dispute { "Dispute fee" } else { "Processing fee" };
            add("stripe", t.date.month(), name, t.fee);
        }
        for t in &self.harbor {
            add("harborline", t.date.month(), "Discount fee", t.discount());
            add("harborline", t.date.month(), "Per-item fee", HARBOR_FIXED);
        }
        for m in harbor_statement_months() {
            add("harborline", m.clone(), "Monthly service fee", HARBOR_MONTHLY);
            if m == "2026-11" {
                add("harborline", m, "Network access fee", HARBOR_NETWORK);
            }
        }
        out
    }

    /// Card volume by processor and month: gross of charges, before refunds, with tax and tips.
    pub fn volume(&self) -> BTreeMap<(&'static str, String), i64> {
        let mut out = BTreeMap::new();
        for s in self.sales.iter().filter(|s| s.card) {
            *out.entry(("square", s.date.month())).or_insert(0) += s.total();
        }
        for t in self.stripe.iter().filter(|t| t.kind == StripeKind::Charge) {
            *out.entry(("stripe", t.date.month())).or_insert(0) += t.gross;
        }
        for t in &self.harbor {
            *out.entry(("harborline", t.date.month())).or_insert(0) += t.amount;
        }
        out
    }
}

/// Statements exist through November; December's is not issued yet.
pub fn harbor_statement_months() -> Vec<String> {
    std::iter::once("2025-12".to_string()).chain((1..=11).map(|m| format!("2026-{m:02}"))).collect()
}

#[derive(Debug, Clone)]
pub struct Due {
    pub date: Day,
    pub what: String,
    pub amount: i64,
    pub kind: &'static str,
}

impl Due {
    fn new(date: Day, what: impl Into<String>, amount: i64, kind: &'static str) -> Due {
        Due { date, what: what.into(), amount, kind }
    }
}
