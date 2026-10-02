//! Backup, restore, export and deletion.
#![allow(clippy::unwrap_used)]

#[path = "agent_fixture.rs"]
mod fixture;

use std::io::Read;
use std::path::{Path, PathBuf};

use dt_core::Ctx;
use dt_core::api::dispatch;
use fixture::*;
use rusqlite::params;
use serde_json::{Value, json};

const MARKER: &str = "ZEBRAQUARTZ";
const PASS: &str = "correct horse battery";

/// One account, one bank line and one stored original, all carrying `tag`.
fn records(ctx: &Ctx, business: i64, tag: &str) -> String {
    let relative = format!("files/{}-{business}.csv", tag.to_lowercase());
    seed(ctx, business, |s| {
        let existing =
            s.tx.query_row("SELECT id FROM accounts WHERE business_id = ?1", [business], |r| {
                r.get(0)
            });
        let account = existing.unwrap_or_else(|_| s.account());
        s.bank(account, "2026-12-01", -1234, &format!("{tag} SUPPLY CO"));
        s.bank(account, "2026-12-02", 500, "=HYPERLINK(\"http://example.invalid\")");
        s.tx.execute(
            "UPDATE source_files SET stored_path = ?1, name = ?2
             WHERE business_id = ?3 AND stored_path IS NULL",
            params![relative, format!("{tag} statement.csv"), business],
        )
        .unwrap();
    });
    let path = ctx.data_dir.join(&relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("date,text\n2026-12-01,{tag}\n")).unwrap();
    relative
}

fn count(f: &Fixture, sql: &str) -> i64 {
    f.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
}

fn bank_rows(f: &Fixture) -> i64 {
    count(f, "SELECT count(*) FROM bank_transactions")
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            all_files(&entry.path(), out);
        } else {
            out.push(entry.path());
        }
    }
}

/// Every file under the data folder whose bytes or name contain `needle`.
fn holding(dir: &Path, needle: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    all_files(dir, &mut files);
    let lower = needle.to_lowercase();
    files
        .into_iter()
        .filter(|p| {
            let bytes = std::fs::read(p).unwrap();
            let found = |n: &str| bytes.windows(n.len()).any(|w| w == n.as_bytes());
            found(needle) || found(&lower) || p.to_string_lossy().contains(&lower)
        })
        .collect()
}

fn backup(f: &Fixture, dir: &Path, name: &str, passphrase: &str) -> String {
    let dest = dir.join(name);
    let out = dispatch(
        &f.ctx,
        "backup_create",
        json!({ "passphrase": passphrase, "dest_path": dest, "unencrypted": passphrase.is_empty() }),
    )
    .unwrap();
    out["path"].as_str().unwrap().to_string()
}

fn restore(f: &Fixture, path: &str, passphrase: &str) -> Result<Value, String> {
    dispatch(&f.ctx, "backup_restore", json!({ "path": path, "passphrase": passphrase }))
        .map_err(|e| e.to_string())
}

#[test]
fn an_encrypted_backup_restores_what_was_there_and_keeps_a_safety_copy() {
    let f = named(&format!("{MARKER} Bakehouse"));
    let original = records(&f.ctx, f.business, MARKER);
    let out = tempfile::tempdir().unwrap();
    let path = backup(&f, out.path(), "one.dtbackup", PASS);

    let bytes = std::fs::read(&path).unwrap();
    assert!(holding(out.path(), MARKER).is_empty(), "names and records must be unreadable");
    assert_eq!(&bytes[..8], b"DTBACKUP");

    let info =
        dispatch(&f.ctx, "backup_inspect", json!({ "path": path, "passphrase": PASS })).unwrap();
    assert_eq!(info["businesses"], json!([format!("{MARKER} Bakehouse")]));
    assert_eq!(info["encrypted"], true);

    // Change things, then go back.
    create(&f.ctx, "Added later");
    records(&f.ctx, f.business, "LATER");
    std::fs::remove_file(f.ctx.data_dir.join(&original)).unwrap();
    assert_eq!(bank_rows(&f), 4);

    let restored = restore(&f, &path, PASS).unwrap();
    assert_eq!(bank_rows(&f), 2);
    assert_eq!(count(&f, "SELECT count(*) FROM businesses"), 1);
    assert!(f.ctx.data_dir.join(&original).is_file());
    assert!(!f.ctx.data_dir.join("restore-staging").exists());
    assert!(!f.ctx.data_dir.join("files.old").exists());

    let safety = restored["safety_copy"].as_str().unwrap();
    let before =
        dispatch(&f.ctx, "backup_inspect", json!({ "path": safety, "passphrase": PASS })).unwrap();
    assert_eq!(before["businesses"].as_array().unwrap().len(), 2);
    // The app keeps working after the swap.
    create(&f.ctx, "After restore");
}

#[test]
fn a_backup_shows_in_every_business_activity_log() {
    let f = named("Bakehouse");
    let out = tempfile::tempdir().unwrap();
    let log = |business: i64| {
        let page = dispatch(&f.ctx, "audit_list", json!({ "business_id": business })).unwrap();
        page["rows"].as_array().unwrap().iter().filter(|r| r["action"] == "backup.create").count()
    };
    assert_eq!(log(f.business), 0);
    backup(&f, out.path(), "one.dtbackup", PASS);
    assert_eq!(log(f.business), 1);
}

#[test]
fn a_wrong_or_damaged_backup_changes_nothing() {
    let f = open();
    records(&f.ctx, f.business, "ORIGINAL");
    let out = tempfile::tempdir().unwrap();
    let encrypted = backup(&f, out.path(), "locked.dtbackup", PASS);
    let plain = backup(&f, out.path(), "plain.dtbackup", "");
    records(&f.ctx, f.business, "NEWER");

    assert!(
        restore(&f, &encrypted, "wrong horse battery").unwrap_err().contains("wrong passphrase")
    );
    for source in [&encrypted, &plain] {
        let good = std::fs::read(source).unwrap();
        let mut flipped = good.clone();
        let middle = flipped.len() / 2;
        flipped[middle] ^= 1;
        let truncated = good[..good.len() - 7].to_vec();
        let extended = [good.clone(), vec![0; 40]].concat();
        for (what, bytes) in [("flipped", flipped), ("cut", truncated), ("padded", extended)] {
            let path = out.path().join(what);
            std::fs::write(&path, bytes).unwrap();
            let result = restore(&f, path.to_str().unwrap(), PASS);
            // Trailing bytes after the last chunk are never read, so they are harmless.
            if what == "padded" {
                assert!(result.is_ok(), "{result:?}");
                assert_eq!(bank_rows(&f), 2);
                records(&f.ctx, f.business, "NEWER");
                continue;
            }
            assert!(result.is_err(), "{what} {source}");
            assert_eq!(bank_rows(&f), 4, "{what} {source}");
        }
    }
    std::fs::write(out.path().join("note.txt"), "hello").unwrap();
    let not_ours = restore(&f, out.path().join("note.txt").to_str().unwrap(), PASS);
    assert!(not_ours.unwrap_err().contains("not a DepositTrail backup"));
}

#[test]
fn backups_need_a_real_passphrase_or_an_explicit_choice_and_a_safe_place() {
    let f = open();
    let refused = |args: Value| dispatch(&f.ctx, "backup_create", args).unwrap_err().to_string();
    assert!(refused(json!({ "passphrase": "" })).contains("at least 8"));
    assert!(refused(json!({ "passphrase": "seven77" })).contains("at least 8"));
    assert!(refused(json!({ "passphrase": PASS, "unencrypted": true })).contains("not both"));
    let inside = f.ctx.data_dir.join("deposittrail.sqlite");
    assert!(refused(json!({ "passphrase": PASS, "dest_path": inside })).contains("outside"));
    assert!(
        refused(json!({ "passphrase": PASS, "dest_path": "relative.dtbackup" }))
            .contains("full path")
    );
}

#[test]
fn a_backup_with_added_triggers_or_outside_paths_is_refused() {
    let f = open();
    records(&f.ctx, f.business, "ORIGINAL");
    let out = tempfile::tempdir().unwrap();

    f.ctx
        .db
        .write(|tx| {
            tx.execute_batch(
                "CREATE TRIGGER planted AFTER INSERT ON businesses BEGIN DELETE FROM accounts; END",
            )?;
            Ok(())
        })
        .unwrap();
    let trigger = backup(&f, out.path(), "trigger.dtbackup", PASS);
    f.ctx.db.write(|tx| Ok(tx.execute_batch("DROP TRIGGER planted")?)).unwrap();
    assert!(restore(&f, &trigger, PASS).unwrap_err().contains("layout"));

    f.ctx
        .db
        .write(|tx| {
            tx.execute("UPDATE source_files SET stored_path = '../../outside.txt'", [])?;
            Ok(())
        })
        .unwrap();
    let outside = backup(&f, out.path(), "outside.dtbackup", PASS);
    assert!(restore(&f, &outside, PASS).unwrap_err().contains("outside"));
    assert_eq!(bank_rows(&f), 2);
}

#[test]
fn an_export_holds_one_business_its_originals_and_no_live_formulas() {
    let f = named("Fern & Co");
    records(&f.ctx, f.business, MARKER);
    let other = create(&f.ctx, "Someone Else");
    records(&f.ctx, other, "PRIVATEOTHER");

    let out = dispatch(&f.ctx, "export_business", json!({ "business_id": f.business })).unwrap();
    let mut zip =
        zip::ZipArchive::new(std::fs::File::open(out["path"].as_str().unwrap()).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    let mut text = |name: &str| {
        let mut s = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    let everything: String = names.iter().map(|n| text(n)).collect();
    assert!(everything.contains(MARKER));
    assert!(!everything.contains("PRIVATEOTHER") && !everything.contains("Someone Else"));

    let bank: Value = serde_json::from_str(&text("json/bank_transactions.json")).unwrap();
    assert_eq!(bank.as_array().unwrap().len(), 2);
    assert!(text("csv/bank_transactions.csv").contains("\"'=HYPERLINK("));
    assert!(text("json/bank_transactions.json").contains("\"=HYPERLINK("));
    // A negative amount is a number, not a formula.
    assert!(text("csv/bank_transactions.csv").contains(",-1234,"));
    let original = names.iter().find(|n| n.starts_with("files/")).unwrap();
    assert!(text(original).contains(MARKER));
}

#[test]
fn deleting_a_business_leaves_no_trace_of_it_in_the_data_folder() {
    let f = open();
    records(&f.ctx, f.business, "STAYS");
    let name = format!("{MARKER} Bakehouse");
    let gone = create(&f.ctx, &name);
    records(&f.ctx, gone, MARKER);
    dispatch(
        &f.ctx,
        "settings_set",
        json!({ "business_id": gone, "key": "note", "value": MARKER }),
    )
    .unwrap();
    dispatch(&f.ctx, "export_business", json!({ "business_id": gone })).unwrap();
    std::fs::write(f.ctx.data_dir.join("files/orphan.pdf"), MARKER).unwrap();
    // A restore leaves an unencrypted safety copy inside the data folder.
    let out = tempfile::tempdir().unwrap();
    let path = backup(&f, out.path(), "plain.dtbackup", "");
    restore(&f, &path, "").unwrap();
    std::fs::write(f.ctx.data_dir.join("pages/1.png"), MARKER).unwrap();

    // A backup made without choosing a place is written inside the data folder.
    dispatch(&f.ctx, "backup_create", json!({ "passphrase": "correct horse battery" })).unwrap();
    let inside = || {
        std::fs::read_dir(f.ctx.data_dir.join("exports"))
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "dtbackup"))
            .count()
    };
    assert_eq!(inside(), 1);
    let before = holding(&f.ctx.data_dir, MARKER);
    for part in ["deposittrail.sqlite", "safety", "pages", "files"] {
        assert!(before.iter().any(|p| p.to_string_lossy().contains(part)), "{part}: {before:?}");
    }

    let wrong = dispatch(
        &f.ctx,
        "delete_business_data",
        json!({ "business_id": gone, "confirm_name": "zebraquartz bakehouse" }),
    );
    assert!(wrong.is_err());
    dispatch(&f.ctx, "delete_business_data", json!({ "business_id": gone, "confirm_name": name }))
        .unwrap();

    assert_eq!(holding(&f.ctx.data_dir, MARKER), Vec::<PathBuf>::new());
    assert_eq!(count(&f, "SELECT count(*) FROM businesses"), 1);
    assert_eq!(bank_rows(&f), 2);
    assert!(!holding(&f.ctx.data_dir, "STAYS").is_empty());
    // The file the owner saved elsewhere is theirs, and so is the backup left in the folder.
    assert!(Path::new(&path).is_file());
    assert_eq!(inside(), 1);
}

/// The generated sample files are the app's own copy, so they go with the sample business.
#[test]
fn deleting_the_sample_removes_its_generated_files_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = dt_core::Ctx::open(dir.path()).unwrap();
    let insert = |id: i64, name: &str, sample: bool| {
        ctx.db
            .write(|tx| {
                tx.execute(
                    "INSERT INTO businesses (id, name, currency, timezone, is_sample, created_at, updated_at)
                     VALUES (?1, ?2, 'USD', 'America/Los_Angeles', ?3, 'x', 'x')",
                    rusqlite::params![id, name, sample],
                )?;
                Ok(())
            })
            .unwrap();
    };
    let delete = |id: i64, name: &str| {
        dispatch(&ctx, "delete_business_data", json!({ "business_id": id, "confirm_name": name }))
            .unwrap();
    };
    insert(1, "Sample", true);
    insert(2, "Mine", false);
    let generated = dir.path().join("sample/7/bank");
    std::fs::create_dir_all(&generated).unwrap();
    std::fs::write(generated.join("a.csv"), "x").unwrap();

    delete(2, "Mine");
    assert!(generated.join("a.csv").is_file(), "another business leaves the sample alone");
    delete(1, "Sample");
    assert!(!dir.path().join("sample").exists());

    // A link in place of the folder is removed, never followed.
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(outside.path().join("7")).unwrap();
        std::fs::write(outside.path().join("7/keep.csv"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("sample")).unwrap();
        insert(3, "Sample", true);
        delete(3, "Sample");
        assert!(outside.path().join("7/keep.csv").is_file());
    }
}
