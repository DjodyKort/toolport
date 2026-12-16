use serde_json::json;

use super::*;
use crate::context::testkit::ScratchDir;

fn data_dir(tag: &str, registry: serde_json::Value) -> ScratchDir {
    let scratch = ScratchDir::new(tag);
    std::fs::write(
        scratch.path().join("registry.json"),
        serde_json::to_string(&registry).unwrap(),
    )
    .unwrap();
    scratch
}

fn figma() -> serde_json::Value {
    json!({
        "servers": [
            {"id": "srv-cf", "name": "figma-cf", "enabled": false, "via": "direct", "account": "figma/cf"},
            {"id": "srv-me", "name": "figma-personal", "enabled": false, "via": "direct", "account": "figma/personal"},
            {"id": "srv-gd", "name": "google-docs-personal", "enabled": true, "account": "google-docs/personal"},
            {"id": "srv-gc", "name": "google-docs-cf", "enabled": true, "account": "google-docs/cf"}
        ],
        "plus": {"directEntries": {"claude-code": {
            "figma-personal": {"server": "srv-me", "url": "https://mcp.figma.com/mcp"}
        }}}
    })
}

fn chosen(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(g, n)| (g.to_string(), n.to_string()))
        .collect()
}

#[test]
fn test01_the_other_direct_account_of_the_group_is_denied_by_its_recorded_entry() {
    let dir = data_dir("accounts-direct", figma());
    let (names, notes) = denies(dir.path(), &chosen(&[("figma", "cf")]));
    assert_eq!(names, vec!["figma-personal".to_string()]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn test02_a_direct_account_without_a_recorded_entry_is_denied_by_its_server_name() {
    let dir = data_dir("accounts-unrecorded", figma());
    let (names, _) = denies(dir.path(), &chosen(&[("figma", "personal")]));
    assert_eq!(names, vec!["figma-cf".to_string()]);
}

#[test]
fn test03_a_gateway_account_is_not_denied_and_the_note_points_at_the_access_set() {
    let dir = data_dir("accounts-gateway", figma());
    let (names, notes) = denies(dir.path(), &chosen(&[("google-docs", "cf")]));
    assert!(names.is_empty());
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].contains("google-docs-personal goes through the gateway"),
        "{notes:?}"
    );
}

#[test]
fn test04_an_unknown_group_or_account_is_reported_and_denies_nothing_wrong() {
    let dir = data_dir("accounts-unknown", figma());
    let (names, notes) = denies(dir.path(), &chosen(&[("slack", "cf")]));
    assert!(names.is_empty());
    assert_eq!(
        notes,
        vec!["accounts.slack: no server has an account in slack".to_string()]
    );
    let (names, notes) = denies(dir.path(), &chosen(&[("figma", "work")]));
    assert_eq!(
        names,
        vec!["figma-cf".to_string(), "figma-personal".to_string()]
    );
    assert!(
        notes[0].contains("its accounts are cf, personal"),
        "{notes:?}"
    );
}

#[test]
fn test05_no_accounts_reads_nothing_and_a_missing_registry_says_so() {
    let empty = ScratchDir::new("accounts-none");
    assert_eq!(denies(empty.path(), &[]), (Vec::new(), Vec::new()));
    let (names, notes) = denies(empty.path(), &chosen(&[("figma", "cf")]));
    assert!(names.is_empty());
    assert!(notes[0].contains("could not be read"));
}
