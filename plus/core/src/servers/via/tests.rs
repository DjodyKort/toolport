use toolport_plus_api::{
    ForkServerFields, MemoryHost, MemoryRegistry, RegistryAccess, ServerRecord,
};

use super::*;

fn host() -> MemoryHost {
    let server = ServerRecord {
        id: "srv-f".into(),
        name: "figma-cf".into(),
        enabled: true,
        fork: ForkServerFields {
            serial: Some(true),
            ..Default::default()
        },
        ..Default::default()
    };
    MemoryHost {
        registry: MemoryRegistry::with_servers(vec![server]),
        ..Default::default()
    }
}

fn stored(host: &MemoryHost) -> ServerRecord {
    host.registry.get_server("srv-f").unwrap().unwrap()
}

#[test]
fn test01_parse_accepts_gateway_and_direct_and_refuses_the_rest() {
    assert_eq!(parse(" direct "), Ok(DIRECT));
    assert_eq!(parse("gateway"), Ok(GATEWAY));
    assert_eq!(parse("search"), Err("via must be gateway or direct".into()));
}

#[test]
fn test02_direct_stores_the_key_and_switches_the_server_off_in_one_write() {
    let host = host();
    let done = apply(&host, &stored(&host), DIRECT).unwrap();
    assert_eq!(done["via"], "direct");
    assert_eq!(done["changed"], true);
    let server = stored(&host);
    assert_eq!(server.fork.via.as_deref(), Some("direct"));
    assert!(!server.enabled);
    assert_eq!(server.fork.serial, Some(true));
}

#[test]
fn test03_gateway_removes_the_key_and_switches_the_server_on() {
    let host = host();
    apply(&host, &stored(&host), DIRECT).unwrap();
    let back = apply(&host, &stored(&host), GATEWAY).unwrap();
    assert_eq!(back["changed"], true);
    let server = stored(&host);
    assert_eq!(server.fork.via, None);
    assert!(server.enabled);
}

#[test]
fn test04_direct_again_is_unchanged_unless_the_server_was_switched_on_again() {
    let host = host();
    apply(&host, &stored(&host), DIRECT).unwrap();
    assert_eq!(
        apply(&host, &stored(&host), DIRECT).unwrap()["changed"],
        false
    );
    host.registry.set_server_enabled("srv-f", true).unwrap();
    assert!(switched_on_again(&stored(&host)));
    assert_eq!(
        apply(&host, &stored(&host), DIRECT).unwrap()["changed"],
        true
    );
    assert!(!switched_on_again(&stored(&host)));
}

#[test]
fn test05_an_unreadable_stored_value_counts_as_the_gateway() {
    assert_eq!(normalize(Some("elsewhere")), GATEWAY);
    assert_eq!(normalize(None), GATEWAY);
}
