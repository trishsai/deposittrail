//! Which line of inquiry a question belongs to.
//!
//! The words of the question are scored against [`RULES`]. The names of the owner's vendors,
//! customers, processors and subscriptions are taken out first and stand in as `@vendor` and
//! so on, so a name is never read as a topic: "flour" inside "Cascade Flour" is not a
//! question about prices. When nothing reaches [`CLEAR`] and no record is open, the answer is
//! that the question was not understood.

use rusqlite::Connection;

use super::Intent;
use crate::api::types::RefKind;
use crate::error::ApiResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Vendor,
    Customer,
    Processor,
    Subscription,
}

impl NameKind {
    fn marker(self) -> &'static str {
        match self {
            Self::Vendor => "@vendor",
            Self::Customer => "@customer",
            Self::Processor => "@processor",
            Self::Subscription => "@subscription",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Named {
    pub kind: NameKind,
    pub id: i64,
    pub name: String,
}

/// The names the business's own records use.
#[derive(Debug, Default, Clone)]
pub struct Names(pub Vec<Named>);

impl Names {
    pub fn load(conn: &Connection, business_id: i64) -> ApiResult<Self> {
        let mut out = Vec::new();
        for (kind, sql) in [
            (NameKind::Vendor, "SELECT id, name FROM vendors WHERE business_id = ?1 ORDER BY id"),
            (
                NameKind::Customer,
                "SELECT id, name FROM customers WHERE business_id = ?1 ORDER BY id",
            ),
            (
                NameKind::Processor,
                "SELECT id, name FROM processors WHERE business_id = ?1 ORDER BY id",
            ),
            (
                NameKind::Subscription,
                "SELECT id, display_name FROM recurring_series WHERE business_id = ?1 ORDER BY id",
            ),
        ] {
            let mut stmt = conn.prepare(sql)?;
            let rows = stmt
                .query_map([business_id], |r| Ok(Named { kind, id: r.get(0)?, name: r.get(1)? }))?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(Self(out))
    }
}

/// A question as words, with the owner's names replaced by markers.
#[derive(Debug, Clone)]
pub struct Read {
    pub words: Vec<String>,
    /// The same words as typed, before a slip is put right, for saying a name back.
    pub typed: Vec<String>,
    /// Every record a name in the question stands for.
    pub named: Vec<Named>,
}

impl Read {
    pub fn has(&self, alternatives: &str) -> bool {
        alternatives.split('|').any(|alt| {
            // `a_b` is two words side by side.
            let parts: Vec<&str> = alt.split('_').collect();
            self.words.windows(parts.len()).any(|w| w.iter().zip(&parts).all(|(a, b)| a == b))
        })
    }

    pub fn first_named(&self, kind: NameKind) -> Option<&Named> {
        self.named.iter().find(|n| n.kind == kind)
    }
}

/// Lower-case words. A possessive is dropped, other apostrophes are closed up.
pub fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('’', "'")
        .replace("'s ", " ")
        .replace("'s?", " ")
        .replace('\'', "")
        .split(|c: char| !(c.is_alphanumeric() || c == '@'))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Words that end a business's name without identifying it.
const SUFFIXES: [&str; 7] = ["co", "inc", "llc", "ltd", "company", "corp", "the"];
/// First words too ordinary to stand for a whole name on their own.
const ORDINARY: [&str; 24] = [
    "bank", "card", "cash", "city", "north", "south", "east", "west", "daily", "main", "first",
    "pacific", "coast", "green", "blue", "golden", "metro", "central", "general", "united",
    "business", "market", "house", "online",
];

pub(crate) fn name_words(name: &str) -> Vec<String> {
    words_of(name).into_iter().filter(|w| !SUFFIXES.contains(&w.as_str())).collect()
}

/// Replace names with markers: the longest match first, so "Cascade Flour" wins over
/// "Cascade".
fn take_names(mut words: Vec<String>, names: &Names) -> Read {
    // (length, name index, words to look for)
    let mut wanted: Vec<(usize, usize, Vec<String>)> = Vec::new();
    for (i, named) in names.0.iter().enumerate() {
        let full = name_words(&named.name);
        if full.is_empty() {
            continue;
        }
        for n in (2..=full.len()).rev() {
            wanted.push((n, i, full[..n].to_vec()));
        }
        let first = &full[0];
        let distinct = first.chars().count() >= 4
            && !ORDINARY.contains(&first.as_str())
            && !vocabulary().any(|v| v == first);
        if full.len() == 1 || distinct {
            wanted.push((1, i, vec![first.clone()]));
        }
    }
    wanted.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut named: Vec<Named> = Vec::new();
    for (n, _, look) in &wanted {
        while let Some(at) = words.windows(*n).position(|w| w == look.as_slice()) {
            // Every record that goes by these words, such as a customer who is also a vendor.
            let mut marker = None;
            for (m, j, other) in &wanted {
                if m == n && other == look {
                    let found = &names.0[*j];
                    marker.get_or_insert(found.kind.marker());
                    if !named.iter().any(|x| x.kind == found.kind && x.id == found.id) {
                        named.push(found.clone());
                    }
                }
            }
            words.splice(at..at + n, [marker.unwrap_or("@name").to_string()]);
        }
    }
    Read { typed: words.clone(), words, named }
}

/// How sure a match has to be.
const CLEAR: u32 = 3;

/// `(line of inquiry, weight, words that must all be there)`. `a|b` is either word, `a_b` is
/// two words side by side. Weights of the rules that match are added. On a tie the earlier
/// line of the table wins.
const RULES: &[(Intent, u32, &[&str])] = &[
    (
        Intent::WhatIf,
        20,
        &["what_if|whatif|suppose|imagine|assume|what_happens|what_would_happen|scenario"],
    ),
    (
        Intent::WhatIf,
        8,
        &[
            "if",
            "late|later|rise|rises|rose|goes|go|drop|drops|fall|falls|increase|increases|slip|slips|delay|delays|move|moves|moved|cost|costs",
        ],
    ),
    (
        Intent::CanPay,
        9,
        &["can|could|able|enough|ok|okay|safe|should|afford", "pay|afford|cover|spend"],
    ),
    (Intent::CanPay, 4, &["afford"]),
    (
        Intent::CanPay,
        3,
        &[
            "pay",
            "@vendor",
            "tomorrow|today|friday|monday|tuesday|wednesday|thursday|saturday|sunday|week",
        ],
    ),
    (
        Intent::CashWhy,
        10,
        &[
            "sales|selling|sold|revenue",
            "up|more|higher|rise|rose|grew|growing|good|strong|great|increased|increasing|busy",
            "cash|money|deposit|deposits|bank|broke|poor",
        ],
    ),
    (
        Intent::CashWhy,
        8,
        &["cash|money", "tight|tighter|short|gone|low|disappearing|disappeared|drained"],
    ),
    (Intent::CashWhy, 8, &["where", "cash|money", "go|goes|went|gone|going"]),
    (
        Intent::CashWhy,
        8,
        &[
            "why",
            "no_money|no_cash|broke|cash_down|cash_drop|cash_dropped|cash_fall|cash_fell|less_cash",
        ],
    ),
    (Intent::CashWhy, 6, &["cash_bridge"]),
    (
        Intent::ChargebackDocs,
        9,
        &["chargeback|chargebacks|dispute|disputes|disputed|charge_back|charge_backs"],
    ),
    (Intent::ChargebackDocs, 3, &["evidence"]),
    (
        Intent::DoubledBills,
        8,
        &["double|doubled|doubles|doubling|duplicate|duplicates|duplicated|twice|two_times"],
    ),
    (
        Intent::DoubledBills,
        7,
        &[
            "credit|credits",
            "unused|unapplied|unclaimed|outstanding|vendor|vendors|supplier|suppliers|owes|owed",
        ],
    ),
    (
        Intent::SubscriptionsUp,
        8,
        &["subscription|subscriptions|recurring|renewal|renewals|renew|saas"],
    ),
    (Intent::SubscriptionsUp, 8, &["software", "charge|charges|cost|costs|expensive"]),
    (
        Intent::SubscriptionsUp,
        5,
        &["@subscription", "more|up|expensive|price|raise|raised|increase|increased|gone"],
    ),
    (Intent::SupplierPrices, 5, &["price|prices|pricing|priced|unit_price"]),
    (
        Intent::SupplierPrices,
        4,
        &[
            "flour|ingredient|ingredients|supplier|suppliers|vendor|vendors",
            "more|up|rising|risen|higher|expensive|raised|raising|increase|increased|cost|costs|costing",
        ],
    ),
    (
        Intent::SupplierPrices,
        5,
        &["@vendor", "raise|raised|raising|increase|increased|expensive|charging|dearer|pricier"],
    ),
    (Intent::SupplierPrices, 3, &["flour|ingredient|ingredients"]),
    (Intent::FeeChange, 8, &["fee|fees|processing_rate|effective_rate|surcharges"]),
    (
        Intent::FeeChange,
        6,
        &["@processor", "rate|rates|charging|charges|charge|cost|costs|costing"],
    ),
    (
        Intent::ChaseFirst,
        9,
        &[
            "chase|chasing|chased|remind|reminder|reminders|collect|collecting|dun|nudge|follow_up|followup|following_up",
        ],
    ),
    (
        Intent::ChaseFirst,
        8,
        &["who|which|what|customers|customer|clients|client|@customer", "owes|owe|owing|owed"],
    ),
    (
        Intent::ChaseFirst,
        8,
        &[
            "overdue|unpaid|outstanding|late|behind",
            "invoice|invoices|customer|customers|client|clients|payer|payers",
        ],
    ),
    (
        Intent::ChaseFirst,
        8,
        &["havent|hasnt|not|yet_to", "paid", "who|which|customers|customer|clients|@customer"],
    ),
    (Intent::WhichInvoices, 7, &["which_invoice|what_invoice|which_invoices|what_invoices"]),
    (
        Intent::WhichInvoices,
        7,
        &["invoice|invoices", "pay|pays|paid|paying|payment|transfer|deposit"],
    ),
    (
        Intent::DepositShortfall,
        7,
        &[
            "less_than|lower_than|smaller_than|less_money|receive_less|received_less|got_less|get_less|short_of",
        ],
    ),
    (Intent::DepositShortfall, 4, &["short|shortfall"]),
    (
        Intent::DepositShortfall,
        6,
        &["deposit|deposits|deposited|payout|payouts", "less|lower|smaller|low|small"],
    ),
    (Intent::DepositShortfall, 5, &["less", "sold|sales"]),
    (
        Intent::PayoutMissing,
        6,
        &[
            "payout|payouts|settlement|settlements",
            "missing|arrived|arrive|arrives|not|hasnt|late|where|delayed|havent|waiting|overdue|stuck",
        ],
    ),
    (
        Intent::PayoutMissing,
        6,
        &["@processor", "missing|arrived|arrive|delayed|late|stuck|havent|hasnt"],
    ),
    (Intent::PayoutMissing, 3, &["payout|payouts"]),
    (Intent::WhereIsMoney, 9, &["where|wheres", "sales|sale|sold|payout"]),
    (Intent::WhereIsMoney, 5, &["where|wheres", "money"]),
    (Intent::WhereIsMoney, 5, &["money_from|money_come_from"]),
    (Intent::WhereIsMoney, 3, &["where_did|where_is|wheres"]),
    (Intent::BillsAhead, 3, &["bill|bills"]),
    (Intent::BillsAhead, 3, &["cash|cashflow"]),
    (Intent::BillsAhead, 3, &["next_week|coming_up|upcoming"]),
    (Intent::BillsAhead, 4, &["payroll|rent|obligations|afford"]),
    (Intent::BillsAhead, 6, &["due", "what|bills|soon|this|next|week"]),
    (Intent::BillsAhead, 6, &["we|i", "owe"]),
    (
        Intent::CashLeft,
        12,
        &[
            "run_out|running_out|runs_out|run_dry|run_low|running_low|low_on|runway",
            "cash|money|funds",
        ],
    ),
    (Intent::CashLeft, 10, &["overdrawn|overdraw|overdraft|below_zero|go_negative|cash_runway"]),
    (Intent::CashLeft, 12, &["how_much|how_long", "cash|money", "have|got|left|last|available"]),
    (Intent::Spent, 5, &["spend|spent|spending|expenses"]),
    (Intent::Spent, 3, &["spend|spent|spending", "on|with|at|much|most|month|quarter|year"]),
    (Intent::Spent, 4, &["spend|spent|spending", "did_we|did_i|have_we|have_i|we_spent|do_we"]),
    (Intent::Spent, 8, &["how_much|what|total", "did_we_pay|did_i_pay|have_we_paid|we_paid"]),
    (
        Intent::Stock,
        9,
        &[
            "enough|order|reorder|left|last|out|low|need|buy",
            "flour|ingredient|ingredients|inventory|stock|supplies",
        ],
    ),
    (Intent::Stock, 8, &["reorder|restock|stock_up|in_stock|on_hand"]),
    (Intent::Stock, 7, &["run_out|running_out|runs_out|run_low|running_low|low_on"]),
    (Intent::Stock, 7, &["how_much|how_many", "left"]),
    (
        Intent::Overview,
        5,
        &["attention|urgent|overview|priorities|priority|review_queue|to_do|todo"],
    ),
    (Intent::Overview, 5, &["what", "do|look", "first|today|now|should"]),
];

/// Every single word the table looks for.
fn vocabulary() -> impl Iterator<Item = &'static str> {
    RULES
        .iter()
        .flat_map(|r| r.2.iter())
        .flat_map(|slot| slot.split('|'))
        .flat_map(|alt| alt.split('_'))
        .filter(|w| !w.starts_with('@'))
}

/// One letter wrong, missing, extra, or two swapped.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    let Some(at) = (0..short.len()).find(|&i| short[i] != long[i]) else {
        return long.len() - short.len() == 1;
    };
    match long.len() - short.len() {
        0 => {
            short[at + 1..] == long[at + 1..]
                || (at + 1 < short.len()
                    && short[at] == long[at + 1]
                    && short[at + 1] == long[at]
                    && short[at + 2..] == long[at + 2..])
        }
        1 => short[at..] == long[at + 1..],
        _ => false,
    }
}

/// Words that are one letter from a table word and mean something else.
const NOT_TYPOS: [&str; 16] = [
    "there", "these", "three", "their", "price", "might", "light", "right", "night", "tight",
    "shore", "while", "white", "write", "sells", "bills",
];

/// Put a mistyped word back, when it is one slip from a word the table knows.
fn corrected(mut word: String) -> String {
    // "feees": no word here has a letter three times running.
    let letters: Vec<char> = word.chars().collect();
    if let Some(w) = letters.windows(3).find(|w| w[0] == w[1] && w[1] == w[2]) {
        let letter = w[0].to_string();
        word = word.replace(&letter.repeat(3), &letter.repeat(2));
    }
    // Four letters is too few to tell a slip from another word: "send" is not "spend".
    if word.len() < 5
        || word.starts_with('@')
        || NOT_TYPOS.contains(&word.as_str())
        || vocabulary().any(|v| v == word)
    {
        return word;
    }
    let found = vocabulary().find(|v| v.len() >= 5 && one_slip(&word, v)).map(str::to_string);
    found.unwrap_or(word)
}

pub fn read(question: &str, names: &Names) -> Read {
    let mut read = take_names(words_of(question), names);
    read.words = std::mem::take(&mut read.words).into_iter().map(corrected).collect();
    read
}

/// Choose a line of inquiry from the question, then from what the owner is looking at.
pub fn choose(read: &Read, context: Option<RefKind>) -> Intent {
    let mut scores: Vec<(Intent, u32)> = Vec::new();
    for (intent, weight, slots) in RULES {
        if slots.iter().all(|slot| read.has(slot)) {
            match scores.iter_mut().find(|s| s.0 == *intent) {
                Some(s) => s.1 += weight,
                None => scores.push((*intent, *weight)),
            }
        }
    }
    // The first of the highest, in the table's order.
    let top = scores.iter().map(|s| s.1).max().unwrap_or(0);
    if top >= CLEAR
        && let Some((intent, _)) = scores.iter().find(|s| s.1 == top)
    {
        // "Can we pay payroll?" is about everything falling due, not one vendor's bill.
        let general = *intent == Intent::CanPay
            && read.first_named(NameKind::Vendor).is_none()
            && read.has("payroll|rent|bills|taxes|everything|obligations")
            && !read.words.iter().any(|w| w.chars().any(|c| c.is_ascii_digit()));
        return if general { Intent::BillsAhead } else { *intent };
    }
    match context {
        Some(RefKind::Chargeback) => Intent::ChargebackDocs,
        Some(RefKind::Payout) => Intent::PayoutMissing,
        Some(RefKind::Sale) => Intent::WhereIsMoney,
        Some(RefKind::BankTransaction | RefKind::Invoice | RefKind::Customer) => {
            Intent::WhichInvoices
        }
        Some(RefKind::Processor | RefKind::ProcessorFee) => Intent::FeeChange,
        Some(RefKind::VendorBill | RefKind::Vendor) => Intent::SupplierPrices,
        Some(RefKind::RecurringSeries) => Intent::SubscriptionsUp,
        _ => Intent::NotUnderstood,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slips() {
        for (a, b) in
            [("invoce", "invoice"), ("recieve", "receive"), ("vender", "vendor"), ("feees", "fees")]
        {
            assert!(one_slip(a, b), "{a} {b}");
        }
        for (a, b) in [("sales", "sales"), ("sale", "rent"), ("price", "payroll")] {
            assert!(!one_slip(a, b), "{a} {b}");
        }
    }
}
