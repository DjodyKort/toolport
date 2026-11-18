//! `plugins uninstall <id>`: Claude Code's own `claude plugin uninstall <id> --scope user`, planned
//! first from the install list and the plugin's folder. Toolport deletes nothing itself: the plan
//! says what Claude Code removes, and a run that Claude Code answers with a failure, or that
//! leaves the plugin on the install list, is an error.

use super::bundle_ledger as ledger;
use super::fsx;
use super::plan::{Effects, PlanV1, ResultV1, Step};
use super::plugin_adapters::valid_ident;
use super::plugin_switch::{control_name, RESTART};
use crate::op::OpError;
use crate::skills::gitexec::{is_not_found, run_command, CmdOutput};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const JSON_CAP: usize = 4 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);
const SCOPE: &str = "user";
const SHOWN_NAMES: usize = 8;
const SHOWN_FOLDERS: usize = 5;

pub trait Claude {
    fn run(&self, args: &[&str]) -> Result<CmdOutput, String>;

    /// Whether the binary can be found, without starting it.
    fn present(&self) -> bool {
        true
    }
}

pub struct SystemClaude {
    bin: String,
    home: PathBuf,
}

impl SystemClaude {
    pub fn from_env(home: &Path) -> Self {
        let bin = std::env::var("TOOLPORT_CLAUDE_BIN")
            .ok()
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "claude".to_string());
        Self {
            bin,
            home: home.to_path_buf(),
        }
    }
}

impl Claude for SystemClaude {
    fn run(&self, args: &[&str]) -> Result<CmdOutput, String> {
        let mut command = Command::new(&self.bin);
        command
            .args(args)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home);
        run_command(command, TIMEOUT).map_err(|e| {
            if is_not_found(&e) {
                format!(
                    "claude was not found ({}); install Claude Code or point TOOLPORT_CLAUDE_BIN at it",
                    self.bin
                )
            } else {
                e
            }
        })
    }

    fn present(&self) -> bool {
        let bin = Path::new(&self.bin);
        if bin.components().count() > 1 {
            return bin.is_file();
        }
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path)
                .any(|dir| dir.join(bin).is_file() || dir.join(bin).with_extension("exe").is_file())
        })
    }
}

pub struct World<'a> {
    pub claude_home: &'a Path,
    pub data_dir: &'a Path,
}

pub struct Args<'a> {
    pub id: &'a str,
    pub apply: bool,
}

#[derive(Default)]
struct Contents {
    skills: Vec<String>,
    agents: Vec<String>,
    commands: Vec<String>,
    hooks: usize,
    servers: Vec<String>,
}

impl Contents {
    fn json(&self) -> Value {
        json!({
            "skills": self.skills,
            "agents": self.agents,
            "commands": self.commands,
            "hooks": self.hooks,
            "mcpServers": self.servers,
        })
    }

    fn is_empty(&self) -> bool {
        self.skills.is_empty()
            && self.agents.is_empty()
            && self.commands.is_empty()
            && self.hooks == 0
            && self.servers.is_empty()
    }

    fn text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(counted(&self.skills, "skill", "skills"));
        parts.extend(counted(&self.agents, "agent", "agents"));
        parts.extend(counted(&self.commands, "command", "commands"));
        if self.hooks > 0 {
            parts.push(format!(
                "{} hook handler{}",
                self.hooks,
                if self.hooks == 1 { "" } else { "s" }
            ));
        }
        parts.extend(counted(&self.servers, "MCP server", "MCP servers"));
        parts.join(", ")
    }
}

fn counted(names: &[String], one: &str, many: &str) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let shown: Vec<&str> = names.iter().take(SHOWN_NAMES).map(String::as_str).collect();
    let more = names.len().saturating_sub(SHOWN_NAMES);
    Some(format!(
        "{} {} ({}{})",
        names.len(),
        if names.len() == 1 { one } else { many },
        shown.join(", "),
        if more > 0 {
            format!(", and {more} more")
        } else {
            String::new()
        }
    ))
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fsx::read_text(path, JSON_CAP)?).ok()
}

fn stems(dir: &Path, extension: &str) -> Vec<String> {
    fsx::list_dir(dir)
        .into_iter()
        .filter(|e| e.kind == fsx::Kind::File)
        .filter_map(|e| Some(e.name.strip_suffix(extension)?.to_string()))
        .collect()
}

fn hook_handlers(hooks: &Value) -> usize {
    hooks
        .get("hooks")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|events| events.values())
        .filter_map(Value::as_array)
        .flatten()
        .map(|entry| {
            entry
                .get("hooks")
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
        })
        .sum()
}

fn server_names(doc: &Value) -> Vec<String> {
    let table = doc.get("mcpServers").unwrap_or(doc);
    table
        .as_object()
        .map(|servers| servers.keys().cloned().collect())
        .unwrap_or_default()
}

fn contents(dir: &Path) -> Contents {
    let manifest = read_json(&dir.join(".claude-plugin/plugin.json"));
    let mut found = Contents {
        skills: fsx::list_dir(&dir.join("skills"))
            .into_iter()
            .filter(|e| e.kind == fsx::Kind::Dir)
            .map(|e| e.name)
            .collect(),
        agents: stems(&dir.join("agents"), ".md"),
        commands: stems(&dir.join("commands"), ".md"),
        hooks: read_json(&dir.join("hooks/hooks.json")).map_or(0, |doc| hook_handlers(&doc)),
        servers: read_json(&dir.join(".mcp.json")).map_or_else(Vec::new, |doc| server_names(&doc)),
    };
    if let Some(manifest) = &manifest {
        if let Some(inline) = manifest.get("hooks").filter(|h| h.is_object()) {
            found.hooks += hook_handlers(inline);
        }
        if let Some(inline) = manifest.get("mcpServers").filter(|s| s.is_object()) {
            for name in server_names(inline) {
                if !found.servers.contains(&name) {
                    found.servers.push(name);
                }
            }
        }
    }
    found
}

/// The plugin's records on the install list; a missing list holds none.
fn records(claude_home: &Path, id: &str) -> Result<Vec<Value>, OpError> {
    let file = claude_home.join("plugins/installed_plugins.json");
    if !fsx::is_file(&file) {
        return Ok(Vec::new());
    }
    let doc = read_json(&file).ok_or_else(|| {
        OpError::failed(
            "install_list_unreadable",
            format!(
                "{} cannot be read as JSON, so nothing is uninstalled",
                file.display()
            ),
        )
    })?;
    Ok(match doc.get("plugins").and_then(|p| p.get(id)) {
        Some(Value::Array(list)) => list.clone(),
        Some(one) if one.is_object() => vec![one.clone()],
        _ => Vec::new(),
    })
}

fn scope_of(record: &Value) -> &str {
    record.get("scope").and_then(Value::as_str).unwrap_or(SCOPE)
}

fn listed_by_marketplace(claude_home: &Path, name: &str, marketplace: &str) -> bool {
    let mut roots = vec![claude_home.join("plugins/marketplaces").join(marketplace)];
    if let Some(location) = read_json(&claude_home.join("plugins/known_marketplaces.json"))
        .and_then(|doc| {
            doc.get(marketplace)?
                .get("installLocation")?
                .as_str()
                .map(PathBuf::from)
        })
    {
        roots.push(location);
    }
    roots.iter().any(|root| {
        read_json(&root.join(".claude-plugin/marketplace.json"))
            .and_then(|doc| {
                doc.get("plugins")?
                    .as_array()?
                    .iter()
                    .find(|p| p.get("name").and_then(Value::as_str) == Some(name))
                    .map(|_| ())
            })
            .is_some()
    })
}

/// Whether anything on this machine names the plugin: a marketplace that lists it, a cache folder,
/// or a setting for it. That tells "already uninstalled" from "no such plugin".
fn known(claude_home: &Path, name: &str, marketplace: &str, id: &str) -> bool {
    fsx::is_dir(&cache_dir(claude_home, name, marketplace))
        || read_json(&claude_home.join("settings.json"))
            .and_then(|doc| doc.get("enabledPlugins")?.get(id).map(|_| ()))
            .is_some()
        || listed_by_marketplace(claude_home, name, marketplace)
}

fn cache_dir(claude_home: &Path, name: &str, marketplace: &str) -> PathBuf {
    claude_home
        .join("plugins/cache")
        .join(marketplace)
        .join(name)
}

/// Where Claude Code keeps the plugin's persistent data: the id with every character outside
/// letters, digits, `_` and `-` replaced by `-`.
fn data_dir(claude_home: &Path, id: &str) -> PathBuf {
    let folder: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    claude_home.join("plugins/data").join(folder)
}

fn note(detail: String, path: Option<String>) -> Step {
    Step {
        op: "note",
        path,
        detail,
        keys: None,
        diff: None,
    }
}

fn folders_with_entry(data_dir: &Path, id: &str) -> Vec<String> {
    let control = control_name(id);
    ledger::load(data_dir)
        .controls
        .into_iter()
        .filter(|(_, controls)| controls.contains_key(&control))
        .map(|(folder, _)| folder)
        .collect()
}

fn command_text(id: &str) -> String {
    format!("claude plugin uninstall {id} --scope {SCOPE}")
}

pub fn run(world: &World, args: &Args, claude: &dyn Claude) -> Result<Value, OpError> {
    let id = args.id;
    let Some((name, marketplace)) = id
        .split_once('@')
        .filter(|(name, marketplace)| !name.is_empty() && !marketplace.is_empty())
        .filter(|_| valid_ident(id) && id.matches('@').count() == 1)
    else {
        return Err(OpError::usage(format!(
            "invalid plugin id: {id} (a plugin id is name@marketplace)"
        )));
    };
    let all = records(world.claude_home, id)?;
    let mine: Vec<&Value> = all.iter().filter(|r| scope_of(r) == SCOPE).collect();
    let elsewhere: Vec<String> = all
        .iter()
        .filter(|r| scope_of(r) != SCOPE)
        .map(|r| match r.get("projectPath").and_then(Value::as_str) {
            Some(path) => format!("{} ({path})", scope_of(r)),
            None => scope_of(r).to_string(),
        })
        .collect();
    let cache = cache_dir(world.claude_home, name, marketplace);
    let undo = format!("claude plugin install {id} --scope {SCOPE}");

    let Some(record) = mine.first() else {
        if elsewhere.is_empty() && !known(world.claude_home, name, marketplace, id) {
            return Err(OpError::not_found(format!(
                "{id} is not an installed or known plugin; `claude plugin list` shows the ids"
            )));
        }
        let reason = if elsewhere.is_empty() {
            format!("{id} is not installed")
        } else {
            format!(
                "{id} is not installed for your user; it is installed for {} only, and Toolport removes user installs only",
                elsewhere.join(", ")
            )
        };
        return Ok(json!({
            "id": id,
            "scope": SCOPE,
            "dryRun": !args.apply,
            "installed": false,
            "nothingToDo": true,
            "plan": PlanV1 {
                summary: format!("Nothing to do: {reason}"),
                steps: Vec::new(),
                effects: Effects::default(),
                warnings: Vec::new(),
                undo: String::new(),
            },
            "result": args.apply.then(|| ResultV1 {
                applied: false,
                changed: Vec::new(),
                undo: String::new(),
                backups: Vec::new(),
            }),
            "removes": Contents::default().json(),
            "otherScopes": elsewhere,
        }));
    };

    let version = record.get("version").and_then(Value::as_str);
    let install_path = record
        .get("installPath")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .or_else(|| version.map(|v| cache.join(v)));
    let brings = install_path
        .as_deref()
        .filter(|p| fsx::is_dir(p))
        .map(contents);

    let mut steps = vec![Step {
        op: "run",
        path: None,
        detail: format!(
            "{}: Claude Code removes the install record and the plugin's entry in your user settings",
            command_text(id)
        ),
        keys: None,
        diff: None,
    }];
    steps.push(note(
        match &brings {
            Some(found) if !found.is_empty() => format!("goes with it: {}", found.text()),
            Some(_) => "goes with it: no skills, agents, commands, hooks or MCP servers were found in its folder".to_string(),
            None => "goes with it: whatever the plugin brings; its folder could not be read, so it is not listed".to_string(),
        },
        install_path.as_deref().map(fsx::display),
    ));
    steps.push(note(
        format!(
            "its cache folder{} goes; Claude Code removes it, or clears it later as an orphan, and Toolport does not touch it",
            version.map(|v| format!(" (version {v})")).unwrap_or_default()
        ),
        Some(fsx::display(&cache)),
    ));
    let data = data_dir(world.claude_home, id);
    let has_data = fsx::is_dir(&data);
    if has_data {
        steps.push(note(
            "its persistent data folder goes too; `claude plugin uninstall --keep-data` would keep it, and Toolport does not pass that flag".to_string(),
            Some(fsx::display(&data)),
        ));
    }
    steps.push(note(
        format!(
            "stays: your own skills, agents, commands and hooks, every other plugin, the {marketplace} marketplace and the servers behind the Toolport gateway"
        ),
        None,
    ));

    let mut warnings = Vec::new();
    if !elsewhere.is_empty() {
        warnings.push(format!(
            "{id} is also installed for {}; those installs stay",
            elsewhere.join(", ")
        ));
    }
    let off = folders_with_entry(world.data_dir, id);
    if !off.is_empty() {
        let shown: Vec<&str> = off.iter().take(SHOWN_FOLDERS).map(String::as_str).collect();
        let more = off.len().saturating_sub(SHOWN_FOLDERS);
        warnings.push(format!(
            "`plugins off` still holds enabledPlugins.{id} = false in {} folder(s): {}{}; `toolportctl plugins on {id} --cwd <folder>` removes each entry",
            off.len(),
            shown.join(", "),
            if more > 0 { format!(", and {more} more") } else { String::new() }
        ));
    }
    if !args.apply && !claude.present() {
        warnings.push("claude was not found, so applying this would fail; install Claude Code or point TOOLPORT_CLAUDE_BIN at it".to_string());
    }
    warnings.push(RESTART.to_string());

    let mut changed = Vec::new();
    let mut cache_left = None;
    if args.apply {
        let out = claude
            .run(&["plugin", "uninstall", id, "--scope", SCOPE])
            .map_err(|e| OpError::failed("claude_failed", format!("{}: {e}", command_text(id))))?;
        if !out.ok() {
            let why = out.first_error_line();
            return Err(OpError::failed(
                "claude_failed",
                format!(
                    "{} exited {}{}; nothing was confirmed removed",
                    command_text(id),
                    out.code,
                    if why.is_empty() {
                        String::new()
                    } else {
                        format!(": {why}")
                    }
                ),
            ));
        }
        let still = records(world.claude_home, id)
            .map(|left| left.iter().any(|r| scope_of(r) == SCOPE))
            .map_err(|e| {
                OpError::failed(
                    "claude_failed",
                    format!(
                        "{} ran, but the result could not be checked: {}",
                        command_text(id),
                        e.message
                    ),
                )
            })?;
        if still {
            return Err(OpError::failed(
                "still_installed",
                format!(
                    "{} exited 0 but {id} is still on the install list for your user",
                    command_text(id)
                ),
            ));
        }
        changed.push(format!("uninstalled {id} (scope {SCOPE})"));
        let left = fsx::is_dir(&cache);
        if left {
            warnings.push(format!(
                "its cache folder {} is still there; Claude Code clears it later",
                cache.display()
            ));
        }
        cache_left = Some(left);
    }

    let plan = PlanV1 {
        summary: format!("Uninstall {id} for your user"),
        steps,
        effects: Effects::default(),
        warnings,
        undo: undo.clone(),
    };
    let result = args.apply.then(|| ResultV1 {
        applied: true,
        changed,
        undo,
        backups: Vec::new(),
    });
    Ok(json!({
        "id": id,
        "scope": SCOPE,
        "dryRun": !args.apply,
        "installed": true,
        "nothingToDo": false,
        "version": version,
        "installPath": install_path.as_deref().map(fsx::display),
        "cachePath": fsx::display(&cache),
        "dataPath": has_data.then(|| fsx::display(&data)),
        "cacheLeft": cache_left,
        "plan": plan,
        "result": result,
        "removes": brings.unwrap_or_default().json(),
        "otherScopes": elsewhere,
    }))
}
