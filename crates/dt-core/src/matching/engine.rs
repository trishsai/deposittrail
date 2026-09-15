//! Candidate generation and ranking. A pure function of [`Model`]: no database, no clock.
//!
//! A proposal is confirmed by a rule only when it is arithmetically exact and nothing else
//! fits under that rule. The rules, by `method`:
//!
//! - `own_account_transfer`: the same amount left one of your accounts and arrived in another,
//!   the bank text says it is a transfer, and neither line fits anything else.
//! - `payout_reference`: the bank line quotes the payout's own id and the amount is equal.
//! - `payout_on_expected_date`: equal amount, the bank names the processor, it arrived on the
//!   processor's date, and there is one such deposit and one such payout.
//! - `payout_in_window`: as above but up to one business day early or five late.
//! - `payouts_same_day`: one deposit equals one combination of payouts all due that day.
//! - `daily_batch`: a deposit equals the net of one day's processor activity (processors that
//!   send no payout file).
//! - `invoice_number_and_amount`, `bill_number_and_amount`: the text quotes the numbers and
//!   the amount is exactly what is left on them.
//! - `named_customer_exact_amount`, `named_vendor_exact_amount`: the text names the company
//!   in full (or by an alias you approved) and only one invoice or combination fits.
//!
//! Matching never confirms a line the owner has rejected a proposal for.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::Date;

use super::model::{Item, Model, Party, Payout, Processor, Txn};
use super::text::{add_business_days, business_days_after, subsets, words};
use crate::api::types::MatchReason;
use crate::dates::{add_days, days_between};
use crate::money::Money;

pub const BANK: &str = "bank_transaction";
const MAX_PROPOSALS: usize = 5;
const TRANSFER_WORDS: &[&str] =
    &[" transfer ", " xfer ", " tfr ", " autopay ", " card payment ", " payment thank "];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub kind: &'static str,
    pub id: i64,
    /// `target`, `source` or `component`.
    pub role: &'static str,
    pub amount: i64,
}

#[derive(Debug, Clone)]
pub struct Proposal {
    pub kind: &'static str,
    pub auto: bool,
    pub method: &'static str,
    pub reasons: Vec<MatchReason>,
    pub anchor: (&'static str, i64),
    pub members: Vec<Member>,
    pub difference: i64,
    pub currency: String,
    pub rule_id: Option<i64>,
    pub rank: u32,
}

impl Proposal {
    pub fn confidence_ppm(&self) -> i64 {
        self.reasons.iter().map(|r| r.weight_ppm).sum::<i64>().clamp(0, 1_000_000)
    }
}

/// A search that hit its caps, so the list of possibilities is incomplete.
pub struct TooMany {
    pub txn: i64,
}

#[derive(Default)]
pub struct Output {
    pub proposals: Vec<Proposal>,
    pub too_many: Vec<TooMany>,
}

fn reason(code: &str, text: impl Into<String>, weight_ppm: i64) -> MatchReason {
    MatchReason { code: code.into(), text: text.into(), weight_ppm }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

pub fn is_deposit_account(kind: &str) -> bool {
    matches!(kind, "checking" | "savings" | "cash")
}

fn says_transfer(text: &str) -> bool {
    TRANSFER_WORDS.iter().any(|w| text.contains(w))
}

struct Engine<'a> {
    m: &'a Model,
    used_txn: HashSet<i64>,
    used_payout: HashSet<i64>,
    /// Processors each bank line names, by transaction id.
    named: HashMap<i64, Vec<i64>>,
    out: Output,
}

pub fn run(m: &Model) -> Output {
    let used = |kind: &str| m.taken.iter().filter(|t| t.0 == kind).map(|t| t.1).collect();
    let mut e = Engine {
        m,
        used_txn: used(BANK),
        used_payout: used("payout"),
        named: HashMap::new(),
        out: Output::default(),
    };
    e.name_processors();
    e.transfers();
    e.payouts();
    e.grouped_payouts();
    e.split_payouts();
    e.daily_batches();
    e.items(&Side::invoices(m));
    e.items(&Side::bills(m));
    e.rank();
    e.out
}

struct Candidate {
    txn: usize,
    reference: bool,
    named: bool,
    on_date: bool,
    in_window: bool,
}

impl<'a> Engine<'a> {
    fn name_processors(&mut self) {
        for t in &self.m.txns {
            let mut hits: Vec<i64> = self
                .m
                .processors
                .iter()
                .filter(|p| p.phrases.iter().any(|ph| t.text.contains(ph.as_str())))
                .map(|p| p.id)
                .collect();
            for rule in self.m.rules.iter().filter(|r| r.kind == "description_link") {
                let phrase = rule.criteria["payer_text"].as_str().unwrap_or_default();
                if let Some(id) = rule.criteria["processor_id"].as_i64()
                    && !phrase.is_empty()
                    && t.text.contains(&format!(" {phrase} "))
                    && !hits.contains(&id)
                {
                    hits.push(id);
                }
            }
            if !hits.is_empty() {
                self.named.insert(t.id, hits);
            }
        }
    }

    fn names(&self, txn: i64, processor: i64) -> bool {
        self.named.get(&txn).is_some_and(|n| n.contains(&processor))
    }

    fn processor(&self, id: i64) -> Option<&'a Processor> {
        self.m.processors.iter().find(|p| p.id == id)
    }

    fn open_deposit(&self, t: &Txn) -> bool {
        t.amount > 0 && is_deposit_account(&t.account_kind) && !self.used_txn.contains(&t.id)
    }

    fn rejected(&self, txn: i64, kind: &str, id: i64) -> bool {
        self.m.rejected_pairs.contains(&(txn, kind.to_string(), id))
    }

    fn transfers(&mut self) {
        let m = self.m;
        let mut out_by_amount: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, t) in m.txns.iter().enumerate() {
            if t.amount < 0 && !self.used_txn.contains(&t.id) {
                out_by_amount.entry(-t.amount).or_default().push(i);
            }
        }
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (i, inflow) in m.txns.iter().enumerate() {
            if inflow.amount <= 0
                || self.used_txn.contains(&inflow.id)
                || self.named.contains_key(&inflow.id)
            {
                continue;
            }
            for &o in out_by_amount.get(&inflow.amount).map_or(&[][..], Vec::as_slice) {
                let out = &m.txns[o];
                let gap = days_between(out.date, inflow.date);
                if out.account_id != inflow.account_id
                    && out.currency == inflow.currency
                    && (-1..=4).contains(&gap)
                    && (says_transfer(&out.text) || says_transfer(&inflow.text))
                    && !self.rejected(inflow.id, BANK, out.id)
                {
                    pairs.push((i, o));
                }
            }
        }
        let mut count: HashMap<usize, usize> = HashMap::new();
        for &(i, o) in &pairs {
            *count.entry(i).or_default() += 1;
            *count.entry(o).or_default() += 1;
        }
        for (i, o) in pairs {
            let (inflow, out) = (&m.txns[i], &m.txns[o]);
            let auto = count[&i] == 1 && count[&o] == 1 && !m.no_auto.contains(&inflow.id);
            let mut reasons = vec![
                reason("amount_exact", "Amount matches to the cent", 500_000),
                reason("own_accounts", "Both accounts are yours", 300_000),
                reason("transfer_text", "The bank text says it is a transfer", 100_000),
            ];
            if count[&i] > 1 || count[&o] > 1 {
                reasons.push(reason("several_fit", "Another line has the same amount", -300_000));
            }
            if auto {
                self.used_txn.insert(inflow.id);
                self.used_txn.insert(out.id);
            }
            self.out.proposals.push(Proposal {
                kind: "transfer",
                auto,
                method: "own_account_transfer",
                reasons,
                anchor: (BANK, inflow.id),
                members: vec![
                    Member { kind: BANK, id: inflow.id, role: "target", amount: inflow.amount },
                    Member { kind: BANK, id: out.id, role: "source", amount: inflow.amount },
                ],
                difference: 0,
                currency: inflow.currency.clone(),
                rule_id: None,
                rank: 1,
            });
        }
    }

    fn deposits_by_amount(&self) -> HashMap<i64, Vec<usize>> {
        let mut map: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, t) in self.m.txns.iter().enumerate() {
            if self.open_deposit(t) {
                map.entry(t.amount).or_default().push(i);
            }
        }
        map
    }

    /// Deposits of exactly the payout's amount that could be it.
    fn payout_candidates(
        &self,
        p: &Payout,
        by_amount: &HashMap<i64, Vec<usize>>,
    ) -> Vec<Candidate> {
        let from = add_business_days(p.expected, -1).min(p.created);
        let to = add_business_days(p.expected, 10);
        let window = add_business_days(p.expected, -1)..=add_business_days(p.expected, 5);
        by_amount
            .get(&p.amount)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|&i| {
                let t = &self.m.txns[i];
                if t.date < from
                    || t.date > to
                    || t.currency != p.currency
                    || self.used_txn.contains(&t.id)
                    || self.rejected(t.id, "payout", p.id)
                {
                    return None;
                }
                let named = self.names(t.id, p.processor_id);
                if !named && self.named.contains_key(&t.id) {
                    return None;
                }
                let quotes = |id: &str| {
                    let id = super::text::normalize(id);
                    id.trim().len() >= 6 && t.text.contains(&id)
                };
                let reference =
                    quotes(&p.external_id) || p.bank_reference.as_deref().is_some_and(quotes);
                let in_window = window.contains(&t.date);
                (reference || in_window).then_some(Candidate {
                    txn: i,
                    reference,
                    named,
                    on_date: t.date == p.expected,
                    in_window,
                })
            })
            .collect()
    }

    fn payout_reasons(&self, p: &Payout, c: &Candidate) -> Vec<MatchReason> {
        let t = &self.m.txns[c.txn];
        let name = self.processor(p.processor_id).map_or("the processor", |p| p.name.as_str());
        let mut out = vec![reason("amount_exact", "Amount matches to the cent", 500_000)];
        if c.reference {
            out.push(reason("reference", "The bank line quotes this payout's reference", 400_000));
        }
        if c.named {
            out.push(reason("processor_named", format!("The bank text names {name}"), 200_000));
        } else {
            out.push(reason(
                "processor_not_named",
                format!("The bank text does not name {name}"),
                -100_000,
            ));
        }
        if c.on_date {
            out.push(reason("on_expected_date", "Arrived on the expected date", 200_000));
        } else if t.date > p.expected {
            let late = business_days_after(p.expected, t.date);
            let text = format!(
                "Arrived {} after the expected date",
                plural(late as usize, "business day", "business days")
            );
            out.push(reason("late", text, 100_000 - 20_000 * late.min(5)));
        } else {
            out.push(reason("early", "Arrived before the expected date", 50_000));
        }
        out
    }

    fn payout_proposal(
        &self,
        p: &Payout,
        txn: usize,
        method: &'static str,
        reasons: Vec<MatchReason>,
        auto: bool,
    ) -> Proposal {
        let t = &self.m.txns[txn];
        Proposal {
            kind: "payout_deposit",
            auto,
            method,
            reasons,
            anchor: (BANK, t.id),
            members: vec![
                Member { kind: BANK, id: t.id, role: "target", amount: t.amount },
                Member { kind: "payout", id: p.id, role: "source", amount: p.amount },
            ],
            difference: t.amount - p.amount,
            currency: t.currency.clone(),
            rule_id: None,
            rank: 1,
        }
    }

    fn payouts(&mut self) {
        let m = self.m;
        let by_amount = self.deposits_by_amount();
        type Tier = (&'static str, fn(&Candidate) -> bool);
        let tiers: [Tier; 3] = [
            ("payout_reference", |c| c.reference),
            ("payout_on_expected_date", |c| c.named && c.on_date),
            ("payout_in_window", |c| c.named && c.in_window),
        ];
        for (method, fits) in tiers {
            let mut found: Vec<(&Payout, Vec<Candidate>)> = Vec::new();
            let mut per_txn: HashMap<usize, usize> = HashMap::new();
            for p in m.payouts.iter().filter(|p| !self.used_payout.contains(&p.id)) {
                let list: Vec<Candidate> =
                    self.payout_candidates(p, &by_amount).into_iter().filter(&fits).collect();
                for c in &list {
                    *per_txn.entry(c.txn).or_default() += 1;
                }
                if !list.is_empty() {
                    found.push((p, list));
                }
            }
            for (p, list) in found {
                let [c] = list.as_slice() else { continue };
                let txn = m.txns[c.txn].id;
                if per_txn[&c.txn] != 1 || m.no_auto.contains(&txn) || self.used_txn.contains(&txn)
                {
                    continue;
                }
                let proposal =
                    self.payout_proposal(p, c.txn, method, self.payout_reasons(p, c), true);
                self.used_txn.insert(txn);
                self.used_payout.insert(p.id);
                self.out.proposals.push(proposal);
            }
        }
        // Whatever is left is for the owner to decide.
        let mut open: Vec<(&Payout, Vec<Candidate>)> = Vec::new();
        let mut per_txn: HashMap<usize, usize> = HashMap::new();
        for p in m.payouts.iter().filter(|p| !self.used_payout.contains(&p.id)) {
            let list = self.payout_candidates(p, &by_amount);
            for c in &list {
                *per_txn.entry(c.txn).or_default() += 1;
            }
            open.push((p, list));
        }
        let mut near_used: HashSet<usize> = HashSet::new();
        for (p, list) in &open {
            for c in list.iter().take(MAX_PROPOSALS * 2) {
                let mut reasons = self.payout_reasons(p, c);
                if list.len() > 1 {
                    let text = format!(
                        "{} of this amount could be this payout",
                        plural(list.len(), "deposit", "deposits")
                    );
                    reasons.push(reason("several_deposits", text, -150_000));
                }
                if per_txn[&c.txn] > 1 {
                    let text = format!(
                        "{} of this amount could be this deposit",
                        plural(per_txn[&c.txn], "payout", "payouts")
                    );
                    reasons.push(reason("several_payouts", text, -150_000));
                }
                let proposal = self.payout_proposal(p, c.txn, "amount_and_date", reasons, false);
                self.out.proposals.push(proposal);
            }
        }
        // A processor deposit on the right day with a different amount.
        for (p, list) in &open {
            if !list.is_empty() {
                continue;
            }
            let to = add_business_days(p.expected, 1);
            let start = m.txns.partition_point(|t| t.date < p.expected);
            let best = m.txns[start..]
                .iter()
                .enumerate()
                .take_while(|(_, t)| t.date <= to)
                .map(|(i, t)| (start + i, t))
                .filter(|(i, t)| {
                    self.open_deposit(t)
                        && !near_used.contains(i)
                        && !per_txn.contains_key(i)
                        && self.names(t.id, p.processor_id)
                        && t.currency == p.currency
                        && (t.amount - p.amount).saturating_abs().saturating_mul(10) <= p.amount
                        && !self.rejected(t.id, "payout", p.id)
                })
                .min_by_key(|(_, t)| ((t.amount - p.amount).saturating_abs(), t.id));
            let Some((i, t)) = best else { continue };
            near_used.insert(i);
            let gap = t.amount - p.amount;
            let way = if gap < 0 { "less" } else { "more" };
            let shown = Money::new(gap.saturating_abs(), t.currency.clone());
            let mut reasons = vec![
                reason(
                    "amount_differs",
                    format!("The bank received {shown} {way} than the payout"),
                    0,
                ),
                reason("processor_named", "The bank text names the processor", 200_000),
                reason("on_expected_date", "Arrived when the payout was due", 200_000),
            ];
            let tolerance = m.rules.iter().find(|r| {
                r.kind == "amount_tolerance"
                    && r.criteria["processor_id"].as_i64().is_none_or(|id| id == p.processor_id)
                    && r.criteria["max_difference_minor"]
                        .as_i64()
                        .is_some_and(|max| gap.saturating_abs() <= max)
            });
            let mut proposal = self.payout_proposal(p, i, "amount_differs", Vec::new(), false);
            if let Some(rule) = tolerance {
                let why = rule.criteria["why"].as_str().unwrap_or("no reason recorded");
                let text = format!("Within the tolerance you set: {why}");
                reasons.push(reason("within_tolerance", text, 300_000));
                proposal.rule_id = Some(rule.id);
            }
            proposal.reasons = reasons;
            self.out.proposals.push(proposal);
        }
    }

    /// Payouts nothing matches by amount, which may have been combined or split by the bank.
    fn unpaired_payouts(&self) -> Vec<&'a Payout> {
        let proposed: HashSet<i64> = self
            .out
            .proposals
            .iter()
            .flat_map(|p| p.members.iter())
            .filter(|m| m.kind == "payout")
            .map(|m| m.id)
            .collect();
        self.m
            .payouts
            .iter()
            .filter(|p| !self.used_payout.contains(&p.id) && !proposed.contains(&p.id))
            .collect()
    }

    fn proposed_txns(&self) -> HashSet<i64> {
        self.out.proposals.iter().map(|p| p.anchor.1).collect()
    }

    fn grouped_payouts(&mut self) {
        let m = self.m;
        // In processor order: each may claim deposits the next one could have taken.
        let mut by_processor: BTreeMap<i64, Vec<&Payout>> = BTreeMap::new();
        for p in self.unpaired_payouts() {
            by_processor.entry(p.processor_id).or_default().push(p);
        }
        for list in by_processor.values_mut() {
            list.sort_by_key(|p| (p.expected, p.id));
        }
        let proposed = self.proposed_txns();
        for t in &m.txns {
            if !self.open_deposit(t) || proposed.contains(&t.id) {
                continue;
            }
            for &pid in self.named.get(&t.id).cloned().unwrap_or_default().iter() {
                let Some(all) = by_processor.get(&pid) else { continue };
                let from = add_business_days(t.date, -5);
                let to = add_business_days(t.date, 1);
                let start = all.partition_point(|p| p.expected < from);
                let near: Vec<&Payout> = all[start..]
                    .iter()
                    .take_while(|p| p.expected <= to)
                    .copied()
                    .filter(|p| p.currency == t.currency && !self.used_payout.contains(&p.id))
                    .collect();
                if near.len() < 2 {
                    continue;
                }
                let values: Vec<i64> = near.iter().map(|p| p.amount).collect();
                let search = subsets(&values, t.amount);
                if !search.complete {
                    self.out.too_many.push(TooMany { txn: t.id });
                }
                let fits = search.found.len();
                for set in search.found.iter().take(MAX_PROPOSALS) {
                    let same_day = set.iter().all(|&i| near[i].expected == t.date);
                    let auto =
                        fits == 1 && search.complete && same_day && !m.no_auto.contains(&t.id);
                    let mut reasons = vec![
                        reason(
                            "sum_exact",
                            format!("{} payouts add up to the deposit exactly", set.len()),
                            500_000,
                        ),
                        reason("processor_named", "The bank text names the processor", 200_000),
                    ];
                    if same_day {
                        reasons.push(reason("on_expected_date", "All were due that day", 200_000));
                    }
                    if fits > 1 {
                        let text = format!("{fits} combinations of payouts make this amount");
                        reasons.push(reason("several_fit", text, -200_000));
                    }
                    let mut members =
                        vec![Member { kind: BANK, id: t.id, role: "target", amount: t.amount }];
                    members.extend(set.iter().map(|&i| Member {
                        kind: "payout",
                        id: near[i].id,
                        role: "source",
                        amount: near[i].amount,
                    }));
                    if auto {
                        self.used_txn.insert(t.id);
                        self.used_payout.extend(set.iter().map(|&i| near[i].id));
                    }
                    self.out.proposals.push(Proposal {
                        kind: "payout_deposit",
                        auto,
                        method: if same_day { "payouts_same_day" } else { "grouped_payouts" },
                        reasons,
                        anchor: (BANK, t.id),
                        members,
                        difference: 0,
                        currency: t.currency.clone(),
                        rule_id: None,
                        rank: 1,
                    });
                }
            }
        }
    }

    /// One payout that reached the bank as several deposits. Never confirmed by a rule.
    fn split_payouts(&mut self) {
        let m = self.m;
        let proposed = self.proposed_txns();
        for p in self.unpaired_payouts() {
            let from = p.expected;
            let to = add_business_days(p.expected, 2);
            let start = m.txns.partition_point(|t| t.date < from);
            let near: Vec<&Txn> = m.txns[start..]
                .iter()
                .take_while(|t| t.date <= to)
                .filter(|t| {
                    self.open_deposit(t)
                        && !proposed.contains(&t.id)
                        && t.currency == p.currency
                        && self.names(t.id, p.processor_id)
                })
                .collect();
            if near.len() < 2 {
                continue;
            }
            let values: Vec<i64> = near.iter().map(|t| t.amount).collect();
            let search = subsets(&values, p.amount);
            for set in search.found.iter().take(MAX_PROPOSALS) {
                let mut members: Vec<Member> = set
                    .iter()
                    .map(|&i| Member {
                        kind: BANK,
                        id: near[i].id,
                        role: "target",
                        amount: near[i].amount,
                    })
                    .collect();
                members.push(Member { kind: "payout", id: p.id, role: "source", amount: p.amount });
                self.out.proposals.push(Proposal {
                    kind: "payout_deposit",
                    auto: false,
                    method: "split_payout",
                    reasons: vec![
                        reason(
                            "sum_exact",
                            format!("{} deposits add up to the payout exactly", set.len()),
                            500_000,
                        ),
                        reason("processor_named", "The bank text names the processor", 200_000),
                    ],
                    anchor: ("payout", p.id),
                    members,
                    difference: 0,
                    currency: p.currency.clone(),
                    rule_id: None,
                    rank: 1,
                });
            }
        }
    }

    fn daily_batches(&mut self) {
        let m = self.m;
        let mut days: BTreeMap<(i64, Date), (i64, Vec<usize>)> = BTreeMap::new();
        for (i, e) in m.batch_entries.iter().enumerate() {
            if m.taken.contains(&("balance_entry", e.id)) {
                continue;
            }
            let day = days.entry((e.processor_id, e.date)).or_default();
            day.0 = day.0.saturating_add(e.net);
            day.1.push(i);
        }
        if days.is_empty() {
            return;
        }
        let proposed = self.proposed_txns();
        let mut found: Vec<(usize, i64, Date)> = Vec::new();
        for (i, t) in m.txns.iter().enumerate() {
            if !self.open_deposit(t) || proposed.contains(&t.id) {
                continue;
            }
            for &pid in self.named.get(&t.id).map_or(&[][..], Vec::as_slice) {
                let from = add_days(t.date, -10).unwrap_or(t.date);
                for (&(_, date), (net, entries)) in days.range((pid, from)..(pid, t.date)) {
                    if *net == t.amount
                        && business_days_after(date, t.date) <= 4
                        && m.batch_entries[entries[0]].currency == t.currency
                    {
                        found.push((i, pid, date));
                    }
                }
            }
        }
        let mut per_txn: HashMap<usize, usize> = HashMap::new();
        let mut per_day: HashMap<(i64, Date), usize> = HashMap::new();
        for &(i, pid, date) in &found {
            *per_txn.entry(i).or_default() += 1;
            *per_day.entry((pid, date)).or_default() += 1;
        }
        for (i, pid, date) in found {
            let t = &m.txns[i];
            let unique = per_txn[&i] == 1 && per_day[&(pid, date)] == 1;
            let auto = unique && !m.no_auto.contains(&t.id);
            let mut reasons = vec![
                reason(
                    "sum_exact",
                    format!(
                        "Equals the net of the processor's activity on {}",
                        crate::ingest::normalize::dated(&date.to_string())
                    ),
                    500_000,
                ),
                reason("processor_named", "The bank text names the processor", 200_000),
                reason("within_window", "Arrived within four business days", 100_000),
            ];
            if !unique {
                reasons.push(reason("several_fit", "Another day or deposit also fits", -200_000));
            }
            let mut members =
                vec![Member { kind: BANK, id: t.id, role: "target", amount: t.amount }];
            members.extend(days[&(pid, date)].1.iter().map(|&e| Member {
                kind: "balance_entry",
                id: m.batch_entries[e].id,
                role: "component",
                amount: m.batch_entries[e].net,
            }));
            if auto {
                self.used_txn.insert(t.id);
            }
            self.out.proposals.push(Proposal {
                kind: "sale_payout",
                auto,
                method: "daily_batch",
                reasons,
                anchor: (BANK, t.id),
                members,
                difference: 0,
                currency: t.currency.clone(),
                rule_id: None,
                rank: 1,
            });
        }
    }

    fn rank(&mut self) {
        let mut all = std::mem::take(&mut self.out.proposals);
        // A rule's answer removes the other suggestions for the same records.
        let mut confirmed: HashSet<(&str, i64)> = HashSet::new();
        for p in all.iter().filter(|p| p.auto) {
            for m in p.members.iter().filter(|m| m.kind == BANK || m.kind == "payout") {
                confirmed.insert((m.kind, m.id));
            }
        }
        all.retain(|p| p.auto || !p.members.iter().any(|m| confirmed.contains(&(m.kind, m.id))));
        all.sort_by(|a, b| {
            (a.anchor, std::cmp::Reverse(a.confidence_ppm()))
                .cmp(&(b.anchor, std::cmp::Reverse(b.confidence_ppm())))
                .then_with(|| {
                    let key =
                        |p: &Proposal| p.members.iter().map(|m| (m.kind, m.id)).collect::<Vec<_>>();
                    key(a).cmp(&key(b))
                })
        });
        let mut anchor = ("", 0);
        let mut rank = 0;
        all.retain_mut(|p| {
            rank = if p.anchor == anchor { rank + 1 } else { 1 };
            anchor = p.anchor;
            p.rank = rank;
            rank as usize <= MAX_PROPOSALS
        });
        self.out.proposals = all;
    }
}

/// Invoices (money in) and bills (money out) are matched the same way.
struct Side<'a> {
    kind: &'static str,
    member: &'static str,
    money_in: bool,
    items: &'a [Item],
    parties: &'a [Party],
    noun: &'static str,
    nouns: &'static str,
    who: &'static str,
    number_method: &'static str,
    name_method: &'static str,
}

impl<'a> Side<'a> {
    fn invoices(m: &'a Model) -> Self {
        Side {
            kind: "invoice_payment",
            member: "invoice",
            money_in: true,
            items: &m.invoices,
            parties: &m.customers,
            noun: "invoice",
            nouns: "invoices",
            who: "customer",
            number_method: "invoice_number_and_amount",
            name_method: "named_customer_exact_amount",
        }
    }

    fn bills(m: &'a Model) -> Self {
        Side {
            kind: "bill_payment",
            member: "vendor_bill",
            money_in: false,
            items: &m.bills,
            parties: &m.vendors,
            noun: "bill",
            nouns: "bills",
            who: "vendor",
            number_method: "bill_number_and_amount",
            name_method: "named_vendor_exact_amount",
        }
    }
}

/// How the bank line identifies a company.
#[derive(Clone, Copy)]
struct Identity {
    full: bool,
    rule: Option<i64>,
}

struct Fit {
    /// (item index, amount applied).
    parts: Vec<(usize, i64)>,
    party: usize,
    identity: Option<Identity>,
    by_number: bool,
    exact: bool,
}

struct Lookup {
    by_party: HashMap<i64, Vec<usize>>,
    by_amount: HashMap<i64, Vec<usize>>,
    by_number: HashMap<String, Vec<usize>>,
    by_word: HashMap<String, Vec<usize>>,
    aliased: Vec<usize>,
    party_index: HashMap<i64, usize>,
}

impl Lookup {
    fn new(side: &Side<'_>) -> Self {
        let mut l = Lookup {
            by_party: HashMap::new(),
            by_amount: HashMap::new(),
            by_number: HashMap::new(),
            by_word: HashMap::new(),
            aliased: Vec::new(),
            party_index: side.parties.iter().enumerate().map(|(i, p)| (p.id, i)).collect(),
        };
        for (i, item) in side.items.iter().enumerate() {
            l.by_party.entry(item.party_id).or_default().push(i);
            l.by_amount.entry(item.remaining).or_default().push(i);
            let number = super::text::normalize(&item.number);
            let compact: String = words(&number).collect();
            // Short plain numbers appear in bank text by chance.
            if compact.len() >= 4 {
                if number.trim() != compact {
                    l.by_number.entry(compact.clone()).or_default().push(i);
                }
                l.by_number.entry(number.trim().to_string()).or_default().push(i);
            }
        }
        for (i, party) in side.parties.iter().enumerate() {
            let mut keys: Vec<&String> = party.hints.iter().chain(party.full.first()).collect();
            keys.sort_unstable();
            keys.dedup();
            for word in keys {
                l.by_word.entry(word.clone()).or_default().push(i);
            }
            if !party.aliases.is_empty() {
                l.aliased.push(i);
            }
        }
        l
    }
}

impl Engine<'_> {
    fn identify(
        &self,
        side: &Side<'_>,
        look: &Lookup,
        t: &Txn,
        payments: &HashMap<i64, Vec<(Date, i64)>>,
    ) -> BTreeMap<usize, Identity> {
        let text: HashSet<&str> = words(&t.text).collect();
        let mut out = BTreeMap::new();
        for word in &text {
            for &i in look.by_word.get(*word).map_or(&[][..], Vec::as_slice) {
                let p = &side.parties[i];
                let full = (p.full.len() > 1 || p.full.iter().any(|w| w.len() >= 4))
                    && p.full.iter().all(|w| text.contains(w.as_str()));
                if full || p.hints.iter().any(|w| text.contains(w.as_str())) {
                    out.insert(i, Identity { full, rule: None });
                }
            }
        }
        for &i in &look.aliased {
            for (phrase, rule) in &side.parties[i].aliases {
                if t.text.contains(phrase.as_str()) {
                    out.insert(i, Identity { full: true, rule: *rule });
                }
            }
        }
        for &(date, customer) in payments.get(&t.amount).map_or(&[][..], Vec::as_slice) {
            if days_between(date, t.date).abs() <= 3
                && let Some(&i) = look.party_index.get(&customer)
            {
                out.entry(i)
                    .and_modify(|id| id.full = true)
                    .or_insert(Identity { full: true, rule: None });
            }
        }
        out
    }

    /// Every way the bank line could settle open items, given what is still unpaid.
    fn fits(
        &self,
        side: &Side<'_>,
        look: &Lookup,
        t: &Txn,
        identity: &BTreeMap<usize, Identity>,
        left: &[i64],
    ) -> (Vec<Fit>, bool) {
        let amount = t.amount.saturating_abs();
        let latest = add_days(t.date, 3).unwrap_or(t.date);
        let open = |i: usize| {
            let item = &side.items[i];
            left[i] > 0 && item.issued <= latest && item.currency == t.currency
        };
        let party_of = |i: usize| look.party_index.get(&side.items[i].party_id).copied();
        let mut fits: Vec<Fit> = Vec::new();
        let mut complete = true;

        let text: Vec<&str> = words(&t.text).collect();
        let mut quoted: Vec<usize> = Vec::new();
        for n in 1..=3 {
            for window in text.windows(n) {
                for &i in look.by_number.get(&window.join(" ")).map_or(&[][..], Vec::as_slice) {
                    if open(i) && !quoted.contains(&i) {
                        quoted.push(i);
                    }
                }
            }
        }
        quoted.sort_unstable();
        if let Some(party) = quoted.first().and_then(|&i| party_of(i))
            && quoted.iter().all(|&i| party_of(i) == Some(party))
        {
            let total: i64 = quoted.iter().map(|&i| left[i]).fold(0, i64::saturating_add);
            let parts = if total == amount {
                Some((quoted.iter().map(|&i| (i, left[i])).collect(), true))
            } else if quoted.len() == 1 && total > amount {
                Some((vec![(quoted[0], amount)], false))
            } else {
                None
            };
            if let Some((parts, exact)) = parts {
                let identity = identity.get(&party).copied();
                fits.push(Fit { parts, party, identity, by_number: true, exact });
            }
        }

        let seen = |fits: &[Fit], parts: &[(usize, i64)]| fits.iter().any(|f| f.parts == parts);
        for (&party, &id) in identity {
            let items: Vec<usize> = look
                .by_party
                .get(&side.parties[party].id)
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .copied()
                .filter(|&i| open(i))
                .collect();
            let mut found = false;
            for &i in items.iter().filter(|&&i| left[i] == amount) {
                found = true;
                if !seen(&fits, &[(i, amount)]) {
                    let parts = vec![(i, amount)];
                    fits.push(Fit {
                        parts,
                        party,
                        identity: Some(id),
                        by_number: false,
                        exact: true,
                    });
                }
            }
            let values: Vec<i64> = items.iter().map(|&i| left[i]).collect();
            let search = subsets(&values, amount);
            complete &= search.complete;
            for set in &search.found {
                found = true;
                let parts: Vec<(usize, i64)> =
                    set.iter().map(|&k| (items[k], left[items[k]])).collect();
                if !seen(&fits, &parts) {
                    fits.push(Fit {
                        parts,
                        party,
                        identity: Some(id),
                        by_number: false,
                        exact: true,
                    });
                }
            }
            if !found
                && let Some(&i) = items.iter().find(|&&i| left[i] > amount)
                && !seen(&fits, &[(i, amount)])
            {
                let parts = vec![(i, amount)];
                fits.push(Fit { parts, party, identity: Some(id), by_number: false, exact: false });
            }
        }

        // The amount alone, for companies the text does not mention.
        let mut unnamed = 0;
        for &i in look.by_amount.get(&amount).map_or(&[][..], Vec::as_slice) {
            if unnamed >= MAX_PROPOSALS {
                break;
            }
            if let Some(party) = party_of(i)
                && open(i)
                && !identity.contains_key(&party)
                && !seen(&fits, &[(i, amount)])
            {
                unnamed += 1;
                let parts = vec![(i, amount)];
                fits.push(Fit { parts, party, identity: None, by_number: false, exact: true });
            }
        }
        (fits, complete)
    }

    fn item_reasons(
        &self,
        side: &Side<'_>,
        t: &Txn,
        fit: &Fit,
        exact_fits: usize,
    ) -> Vec<MatchReason> {
        let party = &side.parties[fit.party].name;
        let numbers: Vec<&str> =
            fit.parts.iter().map(|&(i, _)| side.items[i].number.as_str()).collect();
        let numbers = numbers.join(", ");
        let mut out = Vec::new();
        if !fit.exact {
            out.push(reason(
                "part_payment",
                format!("Pays part of {} {numbers} from {party}", side.noun),
                200_000,
            ));
        } else if fit.parts.len() == 1 {
            out.push(reason(
                "amount_exact",
                format!("Exactly what is left on {} {numbers} from {party}", side.noun),
                500_000,
            ));
        } else {
            let text = format!(
                "{} {} from {party} ({numbers}) add up to the amount exactly",
                fit.parts.len(),
                side.nouns
            );
            out.push(reason("sum_exact", text, 500_000 - 20_000 * fit.parts.len() as i64));
        }
        if fit.by_number {
            out.push(reason(
                "number",
                format!("The bank text quotes the {} number", side.noun),
                400_000,
            ));
        }
        match fit.identity {
            Some(Identity { full: true, rule: Some(_) }) => out.push(reason(
                "learned_name",
                format!("You approved this bank text as {party} before"),
                300_000,
            )),
            Some(Identity { full: true, .. }) => {
                out.push(reason("name", format!("The bank text names {party}"), 300_000));
            }
            Some(_) => out.push(reason(
                "part_name",
                format!("The bank text contains part of the name {party}"),
                150_000,
            )),
            None => out.push(reason(
                "not_named",
                format!("The bank text does not name the {}", side.who),
                -100_000,
            )),
        }
        if exact_fits > 1 && fit.exact {
            let others = plural(exact_fits - 1, "other way", "other ways");
            out.push(reason(
                "several_fit",
                format!(
                    "There {} {others} to make this amount",
                    if exact_fits == 2 { "is" } else { "are" }
                ),
                -150_000,
            ));
        }
        if fit.parts.iter().any(|&(i, _)| side.items[i].due.is_some_and(|d| d < t.date)) {
            out.push(reason("after_due", "Paid after the due date", 0));
        }
        out
    }

    fn items(&mut self, side: &Side<'_>) {
        let m = self.m;
        if side.items.is_empty() {
            return;
        }
        let look = Lookup::new(side);
        let mut payments: HashMap<i64, Vec<(Date, i64)>> = HashMap::new();
        if side.money_in {
            for p in &m.payments {
                if let Some(c) = p.customer_id {
                    payments.entry(p.amount).or_default().push((p.date, c));
                }
            }
        }
        let proposed: HashSet<i64> = self
            .out
            .proposals
            .iter()
            .flat_map(|p| p.members.iter())
            .filter(|m| m.kind == BANK)
            .map(|m| m.id)
            .collect();
        let lines: Vec<(&Txn, BTreeMap<usize, Identity>)> = m
            .txns
            .iter()
            .filter(|t| {
                let side_ok = if side.money_in {
                    t.amount > 0 && is_deposit_account(&t.account_kind)
                } else {
                    t.amount < 0 && t.account_kind != "processor" && t.account_kind != "loan"
                };
                side_ok
                    && !self.used_txn.contains(&t.id)
                    && !proposed.contains(&t.id)
                    && !(side.money_in && self.named.contains_key(&t.id))
            })
            .map(|t| (t, self.identify(side, &look, t, &payments)))
            .collect();
        // Lines of one amount, to notice two that could settle the same thing.
        let mut same_amount: HashMap<i64, Vec<usize>> = HashMap::new();
        for (k, (t, _)) in lines.iter().enumerate() {
            same_amount.entry(t.amount).or_default().push(k);
        }
        let mut left: Vec<i64> = side.items.iter().map(|i| i.remaining).collect();
        for (k, (t, identity)) in lines.iter().enumerate() {
            let (fits, complete) = self.fits(side, &look, t, identity, &left);
            if !complete {
                self.out.too_many.push(TooMany { txn: t.id });
            }
            if fits.is_empty() {
                continue;
            }
            let exact = fits.iter().filter(|f| f.exact).count();
            let numbered: Vec<usize> =
                (0..fits.len()).filter(|&i| fits[i].by_number && fits[i].exact).collect();
            let named: Vec<usize> = (0..fits.len())
                .filter(|&i| fits[i].exact && fits[i].identity.is_some_and(|id| id.full))
                .collect();
            let winner = match (numbered.as_slice(), named.as_slice()) {
                ([one], _) => Some((*one, side.number_method)),
                ([], [one]) if complete => Some((*one, side.name_method)),
                _ => None,
            };
            let winner = winner.filter(|&(i, _)| {
                let fit = &fits[i];
                // Another line of the same amount competes unless it has an item of its own.
                let contested = same_amount[&t.amount].iter().any(|&other| {
                    let (line, identity) = &lines[other];
                    let wants_it = identity.get(&fit.party).is_some_and(|id| id.full);
                    other != k
                        // A bill is settled by the first payment that fits it; a later
                        // one of the same amount is a second payment, not a rival.
                        && (side.money_in || line.date <= t.date)
                        && days_between(t.date, line.date).abs() <= 10
                        && !self.used_txn.contains(&line.id)
                        && wants_it
                        && !self.has_spare(side, &look, fit, line, &left)
                });
                !contested && !m.no_auto.contains(&t.id) && !self.rejected_fit(side, t, fit)
            });
            for (i, fit) in fits.iter().enumerate() {
                if winner.is_some_and(|(w, _)| w != i) || self.rejected_fit(side, t, fit) {
                    continue;
                }
                let amount = t.amount.saturating_abs();
                let mut members = vec![Member { kind: BANK, id: t.id, role: "target", amount }];
                members.extend(fit.parts.iter().map(|&(p, applied)| Member {
                    kind: side.member,
                    id: side.items[p].id,
                    role: "source",
                    amount: applied,
                }));
                self.out.proposals.push(Proposal {
                    kind: side.kind,
                    auto: winner.is_some(),
                    method: winner.map_or("suggested", |(_, method)| method),
                    reasons: self.item_reasons(side, t, fit, exact),
                    anchor: (BANK, t.id),
                    members,
                    difference: 0,
                    currency: t.currency.clone(),
                    rule_id: fit.identity.and_then(|id| id.rule),
                    rank: 1,
                });
            }
            if let Some((w, _)) = winner {
                for &(p, applied) in &fits[w].parts {
                    left[p] -= applied;
                }
                self.used_txn.insert(t.id);
            }
        }
    }

    /// Whether the same company has a second open item of this amount that `line` could pay.
    fn has_spare(
        &self,
        side: &Side<'_>,
        look: &Lookup,
        fit: &Fit,
        line: &Txn,
        left: &[i64],
    ) -> bool {
        let [(_, amount)] = fit.parts.as_slice() else { return false };
        let latest = add_days(line.date, 3).unwrap_or(line.date);
        look.by_party.get(&side.parties[fit.party].id).map_or(0, |items| {
            items.iter().filter(|&&i| left[i] == *amount && side.items[i].issued <= latest).count()
        }) >= 2
    }

    fn rejected_fit(&self, side: &Side<'_>, t: &Txn, fit: &Fit) -> bool {
        matches!(fit.parts.as_slice(), [(i, _)] if self.rejected(t.id, side.member, side.items[*i].id))
    }
}
