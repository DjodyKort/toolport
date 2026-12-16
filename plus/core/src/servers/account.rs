//! Accounts: several servers that are one service signed in as different people, such as
//! `figma/cf` and `figma/personal`. The account is `<group>/<name>` on each server; a context
//! bundle's `accounts` chooses one per folder, and the folder then loses the direct entries of
//! the group's other accounts (`deniedMcpServers`).

use toolport_plus_api::ServerRecord;

/// What clears an account in `server edit --account` and `servers_update_config`.
pub const NONE: &str = "none";

fn part_ok(part: &str) -> bool {
    !part.is_empty()
        && part
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The stored form of an account a caller gave, `None` for `none` or an empty value.
pub fn parse(raw: &str) -> Result<Option<String>, String> {
    let raw = raw.trim();
    if raw.is_empty() || raw == NONE {
        return Ok(None);
    }
    match raw.split_once('/') {
        Some((group, name)) if part_ok(group) && part_ok(name) => Ok(Some(raw.to_string())),
        _ => Err(format!(
            "account must be <group>/<name> in lower case letters, digits, - and _, such as figma/cf, or {NONE}; got '{raw}'"
        )),
    }
}

/// The group and the name of a stored account; `None` when absent or unreadable.
pub fn split(server: &ServerRecord) -> Option<(&str, &str)> {
    server
        .fork
        .account
        .as_deref()
        .and_then(|account| account.split_once('/'))
        .filter(|(group, name)| part_ok(group) && part_ok(name))
}

/// Another server that already holds `account`, so two servers never claim one sign-in.
pub fn holder<'a>(
    servers: &'a [ServerRecord],
    account: &str,
    except_id: &str,
) -> Option<&'a ServerRecord> {
    servers
        .iter()
        .find(|s| s.id != except_id && s.fork.account.as_deref() == Some(account))
}

#[cfg(test)]
mod tests;
