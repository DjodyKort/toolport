use conduit_lib::registry::{Registry, ServerEntry};
use std::process::Command;

fn entry(id: &str, enabled: bool) -> ServerEntry {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "transport": "stdio", "enabled": enabled, "command": "true"
    }))
    .unwrap()
}

#[test]
fn toolportctl_reports_the_registry_it_finds() {
    let dir = std::env::temp_dir().join(format!("toolport-plus-status-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("registry.json");
    let seeded = Registry {
        servers: vec![entry("one", true), entry("two", false)],
        ..Registry::default()
    };
    std::fs::write(&path, serde_json::to_vec(&seeded).unwrap()).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_toolportctl"))
        .env("TOOLPORT_DATA_DIR", &dir)
        .env("TOOLPORT_REGISTRY", &path)
        .output()
        .unwrap();
    let status: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(status["binary"], "toolportctl");
    assert_eq!(status["registry"]["servers"], 2);
    assert_eq!(status["registry"]["enabledServers"], 1);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn egress_hook_is_active_in_the_plus_build() {
    let error = conduit_lib::http_client::agent()
        .get("https://toolport.app/latest.json")
        .call()
        .unwrap_err();
    assert!(
        error.to_string().contains("disabled in this build"),
        "{error}"
    );
}
