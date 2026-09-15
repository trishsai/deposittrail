//! The licence texts that travel with the app.
#![allow(clippy::unwrap_used)]

use dt_core::Ctx;
use dt_core::api::dispatch;
use serde_json::json;

#[test]
fn every_shipped_package_and_both_fonts_have_their_licence_text() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path()).unwrap();
    let text = dispatch(&ctx, "licences_text", json!({})).unwrap();
    let text = text.as_str().unwrap();
    assert!(text.len() < 1_500_000, "{}", text.len());

    // Every package in the two tables of THIRD_PARTY.md is named with a text.
    let listed: Vec<String> = include_str!("../../../THIRD_PARTY.md")
        .lines()
        .filter(|l| l.starts_with("| "))
        .map(|l| l.split('|').map(str::trim).collect::<Vec<_>>())
        .filter(|c| c.len() > 3 && c[2].starts_with(|d: char| d.is_ascii_digit()))
        .map(|c| format!("{} {}", c[1], c[2]))
        .collect();
    assert!(listed.len() > 200, "{}", listed.len());
    for name in &listed {
        assert!(text.contains(&format!("\n  {name}")), "{name}");
    }
    assert_eq!(text.matches("SIL OPEN FONT LICENSE Version 1.1").count(), 2);
    assert!(text.contains("publishes no licence file"));
}

#[test]
fn the_desktop_bundle_carries_the_same_file() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../../app/src-tauri/tauri.conf.json")).unwrap();
    assert_eq!(config["bundle"]["resources"], json!(["resources/THIRD_PARTY_LICENSES.txt"]));
}
