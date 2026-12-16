//! A bundle's `accounts` (`figma: cf`) turned into the Claude Code entries the folder denies: the
//! direct entries of every other account in the group. The registry is read from the data
//! directory as it is on disk, so applying a bundle needs no registry lock.
//!
//! Only direct entries can be denied per folder; a gateway server is one tool source for every
//! folder, so a gateway account that must stay out of a folder is left out of its access set.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;
use toolport_plus_api::ServerRecord;

use super::fsx;
use crate::servers::{account, via};

const REGISTRY_CAP: usize = 16 * 1024 * 1024;
const CLAUDE_CODE: &str = "claude-code";

struct Registry {
    servers: Vec<ServerRecord>,
    /// Claude Code's direct entries Toolport wrote: entry name and the server id behind it.
    entries: Vec<(String, String)>,
}

fn load(data_dir: &Path) -> Option<Registry> {
    let text = fsx::read_text(&data_dir.join("registry.json"), REGISTRY_CAP)?;
    let root: Value = serde_json::from_str(&text).ok()?;
    let servers = root["servers"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    let entries = root["plus"]["directEntries"][CLAUDE_CODE]
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(entry, record)| {
                    Some((entry.clone(), record["server"].as_str()?.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Registry { servers, entries })
}

/// The entry names to deny in the folder, and what the bundle asks that cannot be done.
pub fn denies(data_dir: &Path, chosen: &[(String, String)]) -> (Vec<String>, Vec<String>) {
    let mut names = BTreeSet::new();
    let mut notes = Vec::new();
    if chosen.is_empty() {
        return (Vec::new(), notes);
    }
    let Some(registry) = load(data_dir) else {
        notes.push("accounts: the registry could not be read, so no account is denied".into());
        return (Vec::new(), notes);
    };
    for (group, name) in chosen {
        let members: Vec<(&ServerRecord, &str)> = registry
            .servers
            .iter()
            .filter_map(|s| match account::split(s) {
                Some((g, n)) if g == group => Some((s, n)),
                _ => None,
            })
            .collect();
        if members.is_empty() {
            notes.push(format!(
                "accounts.{group}: no server has an account in {group}"
            ));
            continue;
        }
        if !members.iter().any(|(_, n)| n == name) {
            let known: Vec<&str> = members.iter().map(|(_, n)| *n).collect();
            notes.push(format!(
                "accounts.{group}: {group} has no account {name}; its accounts are {}",
                known.join(", ")
            ));
        }
        for (server, _) in members.iter().filter(|(_, n)| n != name) {
            if via::of(server) != via::DIRECT {
                notes.push(format!(
                    "accounts.{group}: {} goes through the gateway, which a folder cannot deny; leave it out of this folder's access set",
                    server.name
                ));
                continue;
            }
            let recorded: Vec<&String> = registry
                .entries
                .iter()
                .filter(|(_, id)| id == &server.id)
                .map(|(entry, _)| entry)
                .collect();
            if recorded.is_empty() {
                names.insert(server.name.clone());
            } else {
                names.extend(recorded.into_iter().cloned());
            }
        }
    }
    (names.into_iter().collect(), notes)
}

#[cfg(test)]
#[path = "tests/bundle_accounts.rs"]
mod tests;
