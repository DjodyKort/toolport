//! `toolportctl skills sync|ls|lint|diff`: thin renderers over the typed operations in
//! `skills::api`.
//! `init|add|audit|bundle|unbundle` live in `skills_repo.rs`, `status|clean|uninstall|resolve` in
//! `skills_state.rs`.

use super::flags::{switch, value, Flags, Inline, Operands, Spec, Unknown};
use super::output::{table, CtlError, Output};
use super::skills_repo::{str_of, strings};
use super::skills_state::{collision_line, push_warnings, shown};
use crate::op::OpError;
use crate::redact;
use crate::skills::api::{self, Args};
use crate::skills::compare::{compare, keep_files};
use serde_json::{json, Value};
use std::path::PathBuf;
use toolport_plus_api::Host;

pub(super) const BASE: Spec = Spec {
    flags: &[],
    inline: Inline::Strict,
    unknown: Unknown::Argument,
    operands: Operands::Reject,
    ..Spec::PLAIN
};
pub(super) const SYNC: Spec = Spec {
    flags: &[
        value("--repo"),
        value("--home"),
        value("--client"),
        switch("--project"),
        switch("--global"),
        switch("--dry-run"),
        switch("--migrate"),
        switch("--no-migrate"),
        switch("--apply-held"),
        switch("--allow-tap-hooks"),
        switch("--unattended"),
        value("--take"),
        value("--only"),
    ],
    ..BASE
};
const DIFF_USAGE: &str =
    "usage: skills diff [<skill> [--file <path>]] [--repo <dir>] [--home <dir>] [--project]";
pub(super) const DIFF: Spec = Spec {
    flags: &[
        value("--repo"),
        value("--home"),
        value("--file"),
        switch("--project"),
        switch("--global"),
    ],
    unknown: Unknown::ArgumentUsage(DIFF_USAGE),
    operands: Operands::Max(1, DIFF_USAGE),
    ..BASE
};
const KEEP_USAGE: &str =
    "usage: skills keep <skill> <file>... [--repo <dir>] [--home <dir>] [--project] [--dry-run]";
pub(super) const KEEP: Spec = Spec {
    flags: &[
        value("--repo"),
        value("--home"),
        switch("--project"),
        switch("--global"),
        switch("--dry-run"),
    ],
    unknown: Unknown::ArgumentUsage(KEEP_USAGE),
    operands: Operands::Collect,
    ..BASE
};
pub(super) const LS_SOURCE: Spec = Spec {
    flags: &[value("--repo"), value("--home"), value("--source")],
    ..BASE
};
pub(super) const LINT: Spec = Spec {
    flags: &[value("--repo"), value("--home"), value("--name")],
    ..BASE
};

pub(super) fn enter_paths(host: &dyn Host, home: Option<&str>) -> crate::fsx::PathsGuard {
    crate::fsx::enter(crate::fsx::Paths {
        home: home.map(PathBuf::from),
        data_dir: host.data_dir(),
    })
}

fn repo_args(flags: &Flags) -> Args {
    Args {
        repo: flags.one("--repo").map(PathBuf::from),
        ..Args::default()
    }
}

fn failed(error: OpError) -> CtlError {
    CtlError::failed("skills", error.message)
}

pub(super) fn served(result: Result<Value, OpError>) -> Result<Value, CtlError> {
    result.map(redact::scrub).map_err(failed)
}

pub fn sync(host: &dyn Host, rest: &[String]) -> Result<Output, CtlError> {
    let flags = SYNC.parse(rest)?;
    if flags.on("--project") && flags.on("--global") {
        return Err(CtlError::usage(
            "--global and --project are mutually exclusive",
        ));
    }
    if flags.on("--migrate") && flags.on("--no-migrate") {
        return Err(CtlError::usage(
            "--migrate and --no-migrate are mutually exclusive",
        ));
    }
    let _paths = enter_paths(host, flags.one("--home"));
    let clients = flags.all("--client");
    let args = Args {
        dry_run: flags.on("--dry-run"),
        global: !flags.on("--project"),
        migrate: (flags.on("--migrate") || flags.on("--no-migrate")).then(|| flags.on("--migrate")),
        clients: (!clients.is_empty()).then_some(clients),
        apply_held: flags.on("--apply-held"),
        allow_tap_hooks: flags.on("--allow-tap-hooks"),
        unattended: flags.on("--unattended"),
        take: flags.all("--take"),
        only: Some(flags.all("--only")).filter(|only| !only.is_empty()),
        ..repo_args(&flags)
    };
    api::check_unattended(&args)?;
    let data = served(api::sync(&args, Some(host)))?;
    let human = sync_text(&data);
    Ok(Output::new(data, human))
}

fn cell(text: String, fallback: &str) -> String {
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

fn stale_lines(data: &Value, prefix: &str) -> Vec<String> {
    let cleaned = strings(data, "cleaned");
    if cleaned.is_empty() {
        return Vec::new();
    }
    let root = str_of(data, "outputRoot");
    let mut lines = vec![format!(
        "\n{prefix}Removed {} stale file(s) from prior syncs (renames or deletions):",
        cleaned.len()
    )];
    lines.extend(cleaned.iter().map(|p| format!("  - {}", shown(p, root))));
    lines
}

/// Which clients a sync picked when `--client` did not say: the lock's, else claude-code.
fn client_line(data: &Value) -> Option<String> {
    let why = match data["clientSource"].as_str()? {
        "lock" => "the clients of the existing lock",
        "default" => "no lock lists clients yet",
        _ => return None,
    };
    Some(format!(
        "Clients: {} ({why}; --client chooses others).\n",
        strings(data, "targetedClients").join(", ")
    ))
}

/// mcpm's `skills sync` report: the collisions as they are resolved, the entries with their
/// warnings, the append-mode notes, the stale files and the collision summary.
fn sync_text(data: &Value) -> String {
    if data["paused"] == json!(true) {
        return str_of(data, "message").to_string();
    }
    let mut text = sync_report_text(data);
    let lines = outcome_lines(data);
    if !lines.is_empty() {
        text.push_str("\n\n");
        text.push_str(&lines.join("\n"));
    }
    text
}

/// The `reason` of a held row that is a hook not yet in the client's settings.
const HOOK_REASON: &str = "new-hook";

/// What a run that wrote tells beyond the files: what waits, the snapshot to undo it with and
/// whether the library and the installed copies match.
fn outcome_lines(data: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    let unreadable: &[Value] = data["unreadable"].as_array().map_or(&[], Vec::as_slice);
    if !unreadable.is_empty() {
        lines.push(format!(
            "Not synced, the file cannot be read ({}):",
            unreadable.len()
        ));
        for row in unreadable {
            lines.push(format!(
                "  {:<8} {} ({}): {}",
                str_of(row, "kind"),
                str_of(row, "name"),
                str_of(row, "path"),
                str_of(row, "reason")
            ));
        }
    }
    let held: &[Value] = data["held"].as_array().map_or(&[], Vec::as_slice);
    if !held.is_empty() {
        lines.push(format!(
            "Held back ({}), applied by --apply-held:",
            held.len()
        ));
        for row in held {
            let hook = str_of(row, "reason") == HOOK_REASON;
            lines.push(format!(
                "  {:<8} {} ({}){}",
                str_of(row, "reason"),
                str_of(row, "path"),
                str_of(row, "skill"),
                if hook { " -- held, not installed" } else { "" }
            ));
        }
        if held.iter().any(|row| str_of(row, "reason") == HOOK_REASON) {
            let scope = if data["globalMode"] != json!(true) {
                " --project"
            } else {
                ""
            };
            lines.push(format!(
                "New hooks are not written to settings.json until you run \
                 `toolportctl skills sync{scope} --apply-held` (add --allow-tap-hooks for \
                 hooks of skills from a tap)."
            ));
        }
    }
    let failed: &[Value] = data["plan"]["failed"].as_array().map_or(&[], Vec::as_slice);
    if !failed.is_empty() {
        lines.push(format!(
            "Failed ({}), the rest was applied; run these again with --only <id>:",
            failed.len()
        ));
        for row in failed {
            lines.push(format!(
                "  {:<8} {} {} ({}): {}",
                str_of(row, "step"),
                str_of(row, "id"),
                str_of(row, "client"),
                str_of(row, "kind"),
                str_of(row, "message")
            ));
        }
    }
    let snapshot = &data["snapshot"];
    if snapshot.is_object() {
        lines.push(format!(
            "Snapshot {} kept; `toolportctl skills undo` restores it.",
            str_of(snapshot, "id")
        ));
    }
    let verify = &data["verify"];
    if verify.is_object() {
        lines.push(format!(
            "{} of {} files match.",
            verify["matched"], verify["total"]
        ));
        for row in verify["mismatched"].as_array().into_iter().flatten() {
            lines.push(format!(
                "  {:<8} {} ({})",
                str_of(row, "reason"),
                str_of(row, "path"),
                str_of(row, "skill")
            ));
        }
    }
    lines
}

fn sync_report_text(data: &Value) -> String {
    let prefix = if data["dryRun"] == json!(true) {
        "(dry run) "
    } else {
        ""
    };
    let entries: &[Value] = data["entries"].as_array().map_or(&[], Vec::as_slice);
    if entries.is_empty() {
        let mut lines = vec!["No skills found in repository.".to_string()];
        lines.extend(stale_lines(data, prefix));
        return lines.join("\n");
    }
    let mut lines = Vec::new();
    if !prefix.is_empty() {
        lines.push("Dry run -- no files will be written.\n".to_string());
    }
    if data["globalMode"] == json!(true) {
        lines.push("Global mode -- writing to user-level paths.\n".to_string());
    }
    if let Some(line) = client_line(data) {
        lines.push(line);
    }
    let collisions: &[Value] = data["collisions"].as_array().map_or(&[], Vec::as_slice);
    lines.extend(collisions.iter().map(collision_line));
    lines.push(format!(
        "\n{prefix}Synced {} skill(s) to {} client(s).\n",
        entries.len(),
        data["clientCount"]
    ));
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|e| {
            vec![
                str_of(e, "name").to_string(),
                str_of(e, "type").to_string(),
                cell(strings(e, "clientsSynced").join(", "), "none"),
                cell(strings(e, "warnings").join("; "), "--"),
            ]
        })
        .collect();
    lines.push(table(
        &["Skill", "Type", "Clients synced", "Warnings"],
        &rows,
    ));
    let synced_to = |client: &str| {
        entries
            .iter()
            .any(|e| strings(e, "clientsSynced").iter().any(|c| c == client))
    };
    if synced_to("agents-md") {
        lines.push(format!(
            "\n{prefix}Updated AGENTS.md with <available_skills> block."
        ));
    }
    lines.extend(stale_lines(data, prefix));
    let (replaced, kept) = (
        data["replaced"].as_u64().unwrap_or(0),
        data["kept"].as_u64().unwrap_or(0),
    );
    if replaced > 0 {
        lines.push(format!(
            "\n{prefix}Replaced {replaced} colliding file(s) (backed up)."
        ));
    }
    if kept > 0 {
        lines.push(format!(
            "\n{prefix}{kept} unresolved collision(s). Run toolportctl skills resolve to \
             handle them, or re-run with --migrate to auto-replace."
        ));
    }
    lines.join("\n")
}

pub fn ls(host: &dyn Host, rest: &[String]) -> Result<Output, CtlError> {
    let flags = LS_SOURCE.parse(rest)?;
    let _paths = enter_paths(host, flags.one("--home"));
    let args = Args {
        source: flags.one("--source").map(String::from),
        ..repo_args(&flags)
    };
    let data = served(api::list_skills(&args))?;
    let mut human = String::new();
    for row in data["skills"].as_array().into_iter().flatten() {
        human.push_str(&format!(
            "{:<6} {:<28} {}\n",
            row["type"].as_str().unwrap_or(""),
            row["name"].as_str().unwrap_or(""),
            row["description"].as_str().unwrap_or("")
        ));
    }
    if human.is_empty() {
        human.push_str("no skills found");
    }
    Ok(Output::new(data, human))
}

pub fn lint(host: &dyn Host, rest: &[String]) -> Result<Output, CtlError> {
    let flags = LINT.parse(rest)?;
    let _paths = enter_paths(host, flags.one("--home"));
    let names = flags.all("--name");
    let args = Args {
        names: (!names.is_empty()).then_some(names),
        ..repo_args(&flags)
    };
    let data = served(api::lint(&args))?;
    let mut human = String::new();
    for m in data["messages"].as_array().into_iter().flatten() {
        human.push_str(&format!(
            "{} {}: {}\n",
            m["level"].as_str().unwrap_or(""),
            m["name"].as_str().unwrap_or(""),
            m["message"].as_str().unwrap_or("")
        ));
    }
    human.push_str(&format!(
        "{} error(s), {} warning(s)",
        data["errors"], data["warnings"]
    ));
    let mut out = Output::new(data.clone(), human);
    out.failed = data["errors"].as_u64().unwrap_or(0) > 0;
    Ok(out)
}

pub fn diff(host: &dyn Host, rest: &[String]) -> Result<Output, CtlError> {
    let flags = DIFF.parse(rest)?;
    if flags.on("--project") && flags.on("--global") {
        return Err(CtlError::usage(
            "--global and --project are mutually exclusive",
        ));
    }
    let _paths = enter_paths(host, flags.one("--home"));
    let skill = flags.operands().first().cloned();
    if skill.is_none() && flags.one("--file").is_some() {
        return Err(CtlError::usage(format!(
            "--file needs a skill\n{DIFF_USAGE}"
        )));
    }
    let args = Args {
        global: !flags.on("--project"),
        name: skill.clone().unwrap_or_default(),
        ..repo_args(&flags)
    };
    if skill.is_some() {
        let data = served(compare(&args, flags.one("--file")))?;
        let human = compare_text(&data);
        return Ok(Output::new(data, human));
    }
    let data = api::diff(&args).map_err(failed)?;
    let mut human = String::new();
    for (key, mark) in [("new", "+"), ("modified", "~"), ("removed", "-")] {
        for name in data[key].as_array().into_iter().flatten() {
            human.push_str(&format!("{mark} {}\n", name.as_str().unwrap_or("")));
        }
    }
    human.push_str(&format!("{} unchanged", data["unchanged"]));
    if data["noLockfile"] == json!(true) {
        human.push_str(" (no lockfile)");
    }
    push_warnings(&mut human, &data);
    let mut out = Output::new(data.clone(), human);
    out.failed = data["clean"] != json!(true);
    Ok(out)
}

fn compare_text(data: &Value) -> String {
    let files: &[Value] = data["files"].as_array().map_or(&[], Vec::as_slice);
    if files.is_empty() {
        return format!(
            "{}: no file differs from the library copy",
            str_of(data, "skill")
        );
    }
    let mut lines = Vec::new();
    for file in files {
        lines.push(format!(
            "{} ({}, {})",
            str_of(file, "path"),
            str_of(file, "client"),
            str_of(file, "status")
        ));
        match file["diff"].as_str() {
            Some(diff) if !diff.is_empty() => lines.push(diff.trim_end().to_string()),
            _ if file["binary"] == json!(true) => lines.push("binary file".to_string()),
            _ => lines.push("same content".to_string()),
        }
    }
    lines.join("\n")
}

pub fn keep(host: &dyn Host, rest: &[String]) -> Result<Output, CtlError> {
    let flags = KEEP.parse(rest)?;
    if flags.on("--project") && flags.on("--global") {
        return Err(CtlError::usage(
            "--global and --project are mutually exclusive",
        ));
    }
    let Some((skill, files)) = flags.operands().split_first() else {
        return Err(CtlError::usage(format!("missing skill name\n{KEEP_USAGE}")));
    };
    if files.is_empty() {
        return Err(CtlError::usage(format!("missing file\n{KEEP_USAGE}")));
    }
    let _paths = enter_paths(host, flags.one("--home"));
    let args = Args {
        global: !flags.on("--project"),
        name: skill.clone(),
        ..repo_args(&flags)
    };
    let dry_run = flags.on("--dry-run");
    let data = served(keep_files(&args, files, dry_run))?;
    let verb = if dry_run { "Would keep" } else { "Kept" };
    let human = data["kept"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            format!(
                "{verb} {}/{} ({})",
                skill,
                str_of(row, "path"),
                str_of(row, "client")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Output::new(data, human))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held_hook_report(dry_run: bool) -> Value {
        json!({
            "dryRun": dry_run,
            "globalMode": true,
            "clientCount": 1,
            "entries": [{"name": "gate", "type": "skill", "clientsSynced": ["claude-code"], "warnings": []}],
            "held": [
                {"skill": "gate", "client": "claude-code", "path": "hook:gate:pre", "op": "hook", "reason": "new-hook"},
                {"skill": "old", "client": "claude-code", "path": "old/SKILL.md", "op": "remove", "reason": "removal"}
            ],
        })
    }

    #[test]
    fn a_held_new_hook_says_it_is_not_installed_and_names_the_command_that_installs_it() {
        for dry_run in [false, true] {
            let text = sync_text(&held_hook_report(dry_run));
            let hook = text
                .lines()
                .find(|l| l.contains("hook:gate:pre"))
                .expect("the held hook is listed");
            assert!(hook.contains("held, not installed"), "{hook}");
            assert!(
                text.contains("`toolportctl skills sync --apply-held`"),
                "{text}"
            );
            let removal = text.lines().find(|l| l.contains("old/SKILL.md")).unwrap();
            assert!(!removal.contains("not installed"), "{removal}");
        }
    }

    #[test]
    fn the_install_hint_names_project_scope_and_stays_away_without_a_held_hook() {
        let mut project = held_hook_report(false);
        project["globalMode"] = json!(false);
        assert!(sync_text(&project).contains("`toolportctl skills sync --project --apply-held`"));
        let mut removal_only = held_hook_report(false);
        removal_only["held"].as_array_mut().unwrap().remove(0);
        let text = sync_text(&removal_only);
        assert!(!text.contains("settings.json"), "{text}");
    }

    #[test]
    fn sync_text_lists_the_files_it_cannot_read() {
        let report = json!({
            "dryRun": true,
            "globalMode": true,
            "clientCount": 1,
            "entries": [{"name": "ok", "type": "skill", "clientsSynced": ["claude-code"], "warnings": []}],
            "unreadable": [{"kind": "skill", "name": "toolong", "path": "skills/toolong/SKILL.md", "reason": "description must be 1-1536 characters"}],
        });
        let text = sync_text(&report);
        let row = text.lines().find(|l| l.contains("toolong")).expect("named");
        assert!(
            row.contains("skills/toolong/SKILL.md") && row.contains("1536"),
            "{text}"
        );
        assert!(text.contains("cannot be read (1)"), "{text}");
    }
}
