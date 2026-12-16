use toolport_plus_api::{ForkServerFields, ServerRecord};

use super::*;

fn server(id: &str, account: Option<&str>) -> ServerRecord {
    ServerRecord {
        id: id.into(),
        name: id.into(),
        fork: ForkServerFields {
            account: account.map(String::from),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn test01_parse_keeps_group_and_name_and_clears_on_none_or_empty() {
    assert_eq!(parse(" figma/cf "), Ok(Some("figma/cf".into())));
    assert_eq!(
        parse("google-docs/personal_2"),
        Ok(Some("google-docs/personal_2".into()))
    );
    assert_eq!(parse("none"), Ok(None));
    assert_eq!(parse(""), Ok(None));
}

#[test]
fn test02_parse_refuses_a_missing_part_capitals_and_a_second_slash() {
    for bad in [
        "figma",
        "figma/",
        "/cf",
        "Figma/cf",
        "figma/cf/x",
        "figma cf",
    ] {
        let message = parse(bad).unwrap_err();
        assert!(message.contains("<group>/<name>"), "{bad}: {message}");
    }
}

#[test]
fn test03_split_reads_the_stored_account_and_ignores_an_unreadable_one() {
    assert_eq!(split(&server("a", Some("figma/cf"))), Some(("figma", "cf")));
    assert_eq!(split(&server("a", Some("figma"))), None);
    assert_eq!(split(&server("a", None)), None);
}

#[test]
fn test04_holder_finds_another_server_with_the_account_but_not_the_server_itself() {
    let all = [
        server("a", Some("figma/cf")),
        server("b", Some("figma/personal")),
    ];
    assert_eq!(
        holder(&all, "figma/cf", "b").map(|s| s.id.as_str()),
        Some("a")
    );
    assert!(holder(&all, "figma/cf", "a").is_none());
    assert!(holder(&all, "figma/other", "x").is_none());
}
