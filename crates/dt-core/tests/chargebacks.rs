//! S12: the casebook for a "product not received" dispute.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use std::io::Read as _;

use payables_support::{Shop, cents, list};
use rusqlite::params;
use serde_json::{Value, json};

struct Case {
    shop: Shop,
    open: i64,
}

fn s12() -> Case {
    let shop = Shop::new();
    let stripe = shop.processor("stripe", "Stripe");
    let customer = shop.customer("Orchard Room Events");
    let sale = shop.charge(stripe, "2026-11-03", 38_600);
    shop.insert(
        "UPDATE sales SET order_ref = 'INV-2001', customer_id = ?1 WHERE id = ?2",
        params![customer, sale],
    );
    shop.invoice(customer, "INV-2001", "2026-11-03", "2026-11-03", 38_600);
    let add = |external: &str, opened: &str, due: &str, status: &str, sale: Option<i64>| {
        let row = shop.row();
        shop.insert(
            "INSERT INTO chargebacks (business_id, processor_id, sale_id, external_id,
                 opened_on, due_on, amount_minor, fee_minor, currency, reason, status,
                 source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 38600, 1500, 'USD', 'product_not_received', ?7, ?8)",
            params![shop.id, stripe, sale, external, opened, due, status, row],
        )
    };
    add("dp_old", "2026-06-01", "2026-06-15", "won", None);
    let open = add("dp_1", "2026-12-08", "2026-12-22", "needs_response", Some(sale));
    Case { shop, open }
}

fn slot<'a>(detail: &'a Value, kind: &str) -> &'a Value {
    list(&detail["checklist"]).iter().find(|s| s["kind"] == kind).unwrap()
}

#[test]
fn s12_evidence_deadline_and_what_is_missing() {
    let Case { shop, open } = s12();
    let all = shop.call("chargebacks_list", json!({}));
    assert_eq!(list(&all).len(), 2);
    assert_eq!(all[0]["ref"]["id"], open);
    assert_eq!(all[0]["due_on"], "2026-12-22");
    assert_eq!(all[0]["days_left"], 5);
    assert_eq!(all[0]["evidence_required"], 4);
    assert_eq!(all[0]["evidence_present"], 3);
    assert_eq!(all[0]["completion_ppm"], 750_000);
    assert_eq!(cents(&all[0]["fee"]), 1_500);
    assert_eq!(all[1]["status"], "won");

    let detail = shop.call("chargeback_get", json!({ "id": open }));
    for kind in ["invoice", "receipt", "processor_notice"] {
        assert_eq!(slot(&detail, kind)["present"], true, "{kind}");
        assert!(!list(&slot(&detail, kind)["items"][0]["sources"]).is_empty(), "{kind}");
    }
    assert_eq!(slot(&detail, "delivery_proof")["present"], false);
    assert_eq!(slot(&detail, "delivery_proof")["required"], true);
    assert!(detail["disclaimer"].as_str().unwrap().contains("does not promise"));

    let findings = shop.findings();
    let due: Vec<_> = findings.iter().filter(|f| f.kind == "dispute_deadline").collect();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].due_on.as_deref(), Some("2026-12-22"));
}

#[test]
fn attaching_and_detaching_a_file_and_exporting_the_packet() {
    let Case { shop, open } = s12();
    let folder = tempfile::tempdir().unwrap();
    let proof = folder.path().join("delivery slip.txt");
    std::fs::write(&proof, "signed by M. Ortiz").unwrap();
    let attach = json!({ "chargeback_id": open, "kind": "delivery_proof",
        "title": "Signed delivery slip", "source": { "kind": "path", "path": proof } });
    let detail = shop.call("chargeback_evidence_attach", attach.clone());
    assert_eq!(detail["summary"]["evidence_present"], 4);
    let item = slot(&detail, "delivery_proof")["items"][0].clone();

    let zip = shop.call("chargeback_packet_export", json!({ "chargeback_id": open }));
    let file = std::fs::File::open(zip["path"].as_str().unwrap()).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut read = |name: &str| {
        let mut text = String::new();
        archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
        text
    };
    let index = read("index.html");
    assert!(index.contains("does not promise any outcome"));
    assert!(index.contains("INV-2001") && index.contains("$386.00"));
    assert!(!index.contains("http://") && !index.contains("https://"));
    assert!(read("evidence-list.csv").contains("Signed delivery slip"));
    assert_eq!(read("evidence/01-delivery slip.txt"), "signed by M. Ortiz");

    let without = shop.call("chargeback_evidence_detach", json!({ "evidence_id": item["id"] }));
    assert_eq!(without["summary"]["evidence_present"], 3);
    let out = folder.path().join("packet");
    shop.call("chargeback_packet_export", json!({ "chargeback_id": open, "dest_path": out }));
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("Missing: Proof of delivery."));
}

#[test]
fn bytes_are_stored_under_a_safe_name_and_bad_requests_are_refused() {
    let Case { shop, open } = s12();
    let detail = shop.call(
        "chargeback_evidence_attach",
        json!({ "chargeback_id": open, "kind": "customer_message", "title": "Message",
            "source": { "kind": "bytes", "name": "../../escape.txt", "data_base64": "aGk=" } }),
    );
    let file = slot(&detail, "customer_message")["items"][0]["file_id"].as_i64().unwrap();
    assert_eq!(
        shop.count(&format!(
            "SELECT count(*) FROM source_files WHERE id = {file} AND name = 'escape.txt'
             AND stored_path LIKE 'files/evidence-%'"
        )),
        1
    );
    let both = json!({ "chargeback_id": open, "kind": "other", "title": "x" });
    assert!(shop.fail("chargeback_evidence_attach", both).contains("either"));
}
