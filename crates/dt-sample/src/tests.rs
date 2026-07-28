use std::collections::BTreeMap;
use std::path::Path;

use crate::base::{Day, d};
use crate::facts::outlook;
use crate::ledger::{Acct, Ledger, StripeKind};
use crate::{DEFAULT_SEED, generate};

#[test]
fn calendar_round_trips() {
    assert_eq!(Day::new(1970, 1, 1).0, 0);
    assert_eq!(d(12, 17).weekday(), 3, "Dec 17 2026 is a Thursday");
    assert_eq!(Day::new(2028, 3, 1).plus(-1).ymd(), (2028, 2, 29));
    assert_eq!(d(12, 12).next_bank_day(), d(12, 14));
}

#[test]
fn the_books_balance_and_the_plan_holds_for_several_seeds() {
    for seed in [DEFAULT_SEED, 1, 2, 77, 4_000_000_000] {
        let l = Ledger::build(seed);
        let checking = l.closing(Acct::Checking);
        assert!((1_500_000..=1_900_000).contains(&checking), "seed {seed}: checking {checking}");
        assert_eq!(l.closing(Acct::Savings), 1_200_000, "seed {seed}");

        let mut running = l.checking_opening;
        for t in &l.checking {
            running += t.amount;
            assert!(
                running > 100_000,
                "seed {seed}: checking fell to {running} on {}",
                t.date.iso()
            );
        }
        for t in &l.savings {
            assert!(l.savings_opening > 0, "seed {seed}: {}", t.date.iso());
        }

        // Every payout equals what it is made of, and every landed one is one bank line.
        for p in l.transfers.iter().chain(&l.payouts).chain(&l.batches) {
            assert_eq!(p.amount, p.gross - p.refunds - p.fees, "seed {seed}: {}", p.id);
            assert!(p.amount > 0, "seed {seed}: {} is {}", p.id, p.amount);
        }
        for (i, p) in l.payouts.iter().enumerate() {
            let sum: i64 =
                l.stripe.iter().filter(|t| t.payout == Some(i)).map(|t| t.gross - t.fee).sum();
            assert_eq!(sum, p.amount);
        }
        let landed: i64 = l.transfers.iter().filter(|t| t.landed.is_some()).map(|t| t.amount).sum();
        let banked: i64 =
            l.checking.iter().filter(|t| t.desc.starts_with("SQUARE INC")).map(|t| t.amount).sum();
        let twice = l.transfers.iter().find(|t| t.landed == Some(d(11, 6))).map_or(0, |t| t.amount);
        assert_eq!(banked, landed + twice);

        let missing =
            l.transfers.iter().find(|t| t.activity == d(12, 12)).map(|t| (t.amount, t.landed));
        let Some((net, None)) = missing else { panic!("seed {seed}: Dec 12 transfer {missing:?}") };
        assert!((190_000..=240_000).contains(&net), "seed {seed}: missing net {net}");

        let disputes = l.stripe.iter().filter(|t| t.kind == StripeKind::Dispute).count();
        assert_eq!(disputes, 2);

        let expected = outlook(&l, 0);
        let late = outlook(&l, 14);
        assert!(expected.week_low > 0, "seed {seed}: {}", expected.week_low);
        assert_eq!(expected.overall_low, expected.week_low, "seed {seed}: low is outside the week");
        assert!(late.week_low < 0, "seed {seed}: {}", late.week_low);
    }
}

#[test]
fn planted_amounts_add_up() {
    let l = Ledger::build(DEFAULT_SEED);
    let invoice = |n: &str| l.invoices.iter().find(|i| i.number == n).map_or(0, |i| i.amount);
    assert_eq!(invoice("INV-1048") + invoice("INV-1051") + invoice("INV-1053"), 341_775);
    let bill = |n: &str| l.bills.iter().find(|b| b.number == n).map_or(0, |b| b.amount);
    assert_eq!(bill("CF-20931"), 184_600);
    assert_eq!(bill("CF-20988"), 230_850);
    assert_eq!(bill("ND-7716"), 64_280);
    assert_eq!(bill("ND-7790"), 141_800);
    assert_eq!(bill("SR-2026DEC"), 196_000);
    let refund = l.square_refunds.first().map(|r| l.sales[r.sale].total());
    assert_eq!(refund, Some(4_860));
    let numbers: std::collections::BTreeSet<&str> =
        l.invoices.iter().map(|i| i.number.as_str()).collect();
    assert_eq!(numbers.len(), l.invoices.len());
}

fn files(dir: &Path, out: &mut BTreeMap<String, Vec<u8>>, root: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out, root);
        } else {
            // The manifest writes paths with forward slashes on every system.
            let name = path
                .strip_prefix(root)
                .map(|p| p.display().to_string().replace('\\', "/"))
                .unwrap_or_default();
            out.insert(name, std::fs::read(&path).unwrap_or_default());
        }
    }
}

fn snapshot(seed: u32, tag: &str) -> BTreeMap<String, Vec<u8>> {
    let dir = std::env::temp_dir().join(format!("dt-sample-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = generate(seed, &dir).map_err(|e| e.to_string());
    let mut out = BTreeMap::new();
    files(&dir, &mut out, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    let listed = manifest.map(|m| m.files).unwrap_or_default();
    assert!(!listed.is_empty());
    for f in listed {
        assert!(out.contains_key(&f.path), "{} is listed but not written", f.path);
    }
    out
}

#[test]
fn same_seed_same_bytes_and_committed_files_are_current() {
    let a = snapshot(DEFAULT_SEED, "a");
    let b = snapshot(DEFAULT_SEED, "b");
    assert_eq!(a, b);
    let c = snapshot(DEFAULT_SEED + 1, "c");
    assert_ne!(a.get("square/transactions.csv"), c.get("square/transactions.csv"));

    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample-data");
    for (name, bytes) in &a {
        let on_disk = std::fs::read(committed.join(name)).unwrap_or_default();
        assert!(&on_disk == bytes, "sample-data/{name} is stale: run dt-sample sample-data");
    }
}
