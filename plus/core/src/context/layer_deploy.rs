//! Delivery of the folder layers: one marked block per layer in the `CLAUDE.local.md` of every
//! folder the layer names. Only the blocks are Toolport's; the rest of the file, including the
//! bundle block, is kept byte for byte. A folder layer with globs is a file of its own instead,
//! `<folder>/.claude/rules/<name>.md` with `paths:`; a file there that Toolport did not write is
//! never overwritten. A ledger in the data directory records what each block and file held, so a
//! sync can tell a library change from a change by hand, and `undo` puts back exactly what the
//! last deploy replaced.

use super::bundle_apply::{folder_key, BLOCK_FILE};
use super::bundle_io;
use super::fsx;
use super::hash::sha256_hex;
use super::layer_defs::{self, Delivery, LayerDef, Scope};
use super::layers::ensure_exclude_line;
use super::roots::Roots;
use crate::op::OpError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use toolport_plus_api::Host;

const IMPORT_CAP: usize = 256 * 1024;
const FILE_CAP: usize = 16 * 1024 * 1024;
const BEFORE_CAP: usize = 64 * 1024;
const IMPORT_EXTENSIONS: [&str; 3] = ["md", "markdown", "txt"];

fn begin(name: &str) -> String {
    format!("<!-- toolport:layer:begin {name} -->")
}

fn end(name: &str) -> String {
    format!("<!-- toolport:layer:end {name} -->")
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockRec {
    sha256: String,
    deployed_at: String,
    /// What the block held before the last deploy; `None` when there was no block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<String>,
    /// Blank lines this deploy put in front of a block that did not exist.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    prefix: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileRec {
    sha256: String,
    deployed_at: String,
    /// What the file held before the last deploy; `None` when the deploy created it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderRec {
    created_file: bool,
    layers: BTreeMap<String, BlockRec>,
    /// Rule files, by layer name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    rules: BTreeMap<String, FileRec>,
    /// Folders below this one a deploy created for its rule files, removed again once empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    created_dirs: Vec<String>,
}

impl FolderRec {
    fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.rules.is_empty()
    }
}

const RULE_DIRS: [&str; 2] = [".claude", ".claude/rules"];

fn rule_file(name: &str) -> String {
    format!(".claude/rules/{name}.md")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Ledger {
    version: u32,
    folders: BTreeMap<String, FolderRec>,
}

impl Default for Ledger {
    fn default() -> Self {
        Self {
            version: 1,
            folders: BTreeMap::new(),
        }
    }
}

fn ledger_path(data_dir: &Path) -> PathBuf {
    data_dir.join("plus").join("layer-ledger.json")
}

fn load_ledger(data_dir: &Path) -> Ledger {
    bundle_io::read_exact(&ledger_path(data_dir))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_ledger(data_dir: &Path, ledger: &Ledger) -> Result<(), String> {
    let text = serde_json::to_string_pretty(ledger).map_err(|e| e.to_string())? + "\n";
    crate::fsx::atomic_write(
        &ledger_path(data_dir),
        &text,
        crate::fsx::Mode::KeepOrDefault,
    )
    .map_err(|e| format!("{}: {e}", ledger_path(data_dir).display()))
}

pub(super) struct Env {
    pub home: PathBuf,
    pub data_dir: PathBuf,
    pub roots: Roots,
    pub clients_root: PathBuf,
}

pub(super) fn env(host: &dyn Host) -> Result<Env, OpError> {
    let home = host
        .home_dir()
        .ok_or_else(|| OpError::failed("no_home", "home directory could not be resolved"))?;
    let data_dir = host.data_dir().ok_or_else(|| {
        OpError::failed("no_data_dir", "the data directory could not be resolved")
    })?;
    let roots = Roots::from_home(&home);
    let config = crate::sources::config::load(&roots.context_config_path());
    let clients_root = crate::sources::Places::from_env(&roots, &config).clients_root;
    Ok(Env {
        home,
        data_dir,
        roots,
        clients_root,
    })
}

fn span(text: &str, name: &str) -> Option<(usize, usize)> {
    let start = text.find(&begin(name))?;
    let close = end(name);
    let stop = start + text[start..].find(&close)? + close.len();
    let stop = if text[stop..].starts_with('\n') {
        stop + 1
    } else {
        stop
    };
    Some((start, stop))
}

fn home_relative(home: &Path, path: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// An import the layer may bring in: a text file below the home folder. A layer can come from a
/// tap, so what it reads is limited to files that are meant to be read as instructions.
fn import_file(env: &Env, layer: &LayerDef, raw: &str) -> Result<PathBuf, String> {
    let given = env.roots.expand_user(raw);
    let path = if given.is_absolute() {
        given
    } else {
        layer
            .path
            .parent()
            .map_or_else(|| given.clone(), |dir| dir.join(&given))
    };
    let real = fsx::canonical(&path);
    let extension = real
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !IMPORT_EXTENSIONS.contains(&extension.as_str()) {
        return Err(format!(
            "import {raw} is not a text file (.md, .markdown or .txt)"
        ));
    }
    if !real.starts_with(fsx::canonical(&env.home)) {
        return Err(format!("import {raw} is outside the home folder"));
    }
    if !fsx::is_file(&real) {
        return Err(format!("import {raw} does not exist"));
    }
    Ok(real)
}

/// The layer's body and its imports, as a block or a rule file carries them.
fn content(env: &Env, layer: &LayerDef) -> Result<String, String> {
    let mut out = format!("{}\n", layer.body.trim());
    for raw in &layer.imports {
        let file = import_file(env, layer, raw)?;
        match layer.delivery {
            Delivery::Import => out.push_str(&format!("\n@{}\n", home_relative(&env.home, &file))),
            Delivery::Copy => {
                let text = fsx::read_text(&file, IMPORT_CAP)
                    .ok_or_else(|| format!("import {raw} cannot be read"))?;
                out.push_str(&format!(
                    "\n<!-- from {} -->\n{}\n",
                    home_relative(&env.home, &file),
                    text.trim()
                ));
            }
        }
    }
    Ok(out)
}

fn block_text(env: &Env, layer: &LayerDef) -> Result<String, String> {
    let name = &layer.name;
    Ok(format!(
        "{}\n<!-- Deployed by `toolportctl context sync` from the layer {name}; change the layer, not this block. -->\n\n{}{}\n",
        begin(name),
        content(env, layer)?,
        end(name)
    ))
}

fn rule_text(env: &Env, layer: &LayerDef) -> Result<String, String> {
    let paths = crate::skills::transpilers::claude_code::paths_list(&layer.globs.join(","));
    Ok(format!(
        "---\npaths: {paths}\n---\n\n<!-- Deployed by `toolportctl context sync` from the layer {}; change the layer, not this file. -->\n\n{}",
        layer.name,
        content(env, layer)?
    ))
}

/// What a folder layer writes: its rule file or its block.
fn layer_text(env: &Env, layer: &LayerDef) -> Result<String, String> {
    if layer.lands_as_rule() {
        rule_text(env, layer)
    } else {
        block_text(env, layer)
    }
}

#[derive(Clone, Debug)]
struct Row {
    layer: String,
    folder: String,
    action: &'static str,
    reason: Option<String>,
    before: Option<String>,
    after: Option<String>,
}

impl Row {
    fn value(&self, file: &str, dry_run: bool) -> Value {
        let mut row = json!({
            "layer": self.layer, "folder": self.folder, "file": file, "action": self.action,
        });
        if let Some(reason) = &self.reason {
            row["reason"] = json!(reason);
        }
        if matches!(self.action, "update" | "replace" | "add" | "remove") {
            row["diff"] = json!({
                "before": self.before.clone().unwrap_or_default(),
                "after": self.after.clone().unwrap_or_default(),
            });
            row["applied"] = json!(!dry_run);
        }
        row
    }
}

/// A folder's file as the deploy will leave it, and what happened to each of its blocks.
struct FolderPlan {
    folder: String,
    file: PathBuf,
    before: Option<String>,
    after: String,
    rows: Vec<Row>,
    rec: FolderRec,
    backups: Vec<(String, String)>,
}

fn separator(text: &str) -> &'static str {
    if text.is_empty() || text.ends_with("\n\n") {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}

fn remove_block(text: &mut String, name: &str, prefix: &str) -> Option<String> {
    let (start, stop) = span(text, name)?;
    let removed = text[start..stop].to_string();
    let from = if !prefix.is_empty() && text[..start].ends_with(prefix) {
        start - prefix.len()
    } else {
        start
    };
    text.replace_range(from..stop, "");
    Some(removed)
}

#[derive(Clone, Copy)]
struct Mode {
    /// A person confirmed this run: a block that was changed by hand is replaced (its text is
    /// kept) and a block nothing asks for any more is removed. An unattended run holds both.
    attended: bool,
}

type Wanted<'a> = Vec<(&'a LayerDef, Result<String, String>)>;

fn plan_folder(
    mode: Mode,
    folder: &Path,
    wanted: &[(&LayerDef, Result<String, String>)],
    ledger: &Ledger,
    now: &str,
) -> FolderPlan {
    let key = folder_key(folder);
    let file = folder.join(BLOCK_FILE);
    let before = fsx::read_text(&file, FILE_CAP);
    let mut text = before.clone().unwrap_or_default();
    let mut rec = ledger
        .folders
        .get(&key)
        .cloned()
        .unwrap_or_else(|| FolderRec {
            created_file: before.is_none(),
            ..Default::default()
        });
    let wanted_names: BTreeSet<&str> = wanted
        .iter()
        .filter(|(l, _)| !l.lands_as_rule())
        .map(|(l, _)| l.name.as_str())
        .collect();
    let mut rows = Vec::new();
    let mut backups = Vec::new();

    for (layer, built) in wanted.iter().filter(|(l, _)| !l.lands_as_rule()) {
        let name = layer.name.clone();
        let row =
            |action, reason: Option<String>, before: Option<String>, after: Option<String>| Row {
                layer: name.clone(),
                folder: key.clone(),
                action,
                reason,
                before,
                after,
            };
        let desired = match built {
            Ok(text) => text,
            Err(reason) => {
                rows.push(row("failed", Some(reason.clone()), None, None));
                continue;
            }
        };
        let current = span(&text, &name).map(|(a, b)| text[a..b].to_string());
        let recorded = rec.layers.get(&name).map(|r| r.sha256.clone());
        match current {
            None => {
                let prefix = separator(&text).to_string();
                text.push_str(&prefix);
                text.push_str(desired);
                rec.layers.insert(
                    name.clone(),
                    BlockRec {
                        sha256: sha256_hex(desired),
                        deployed_at: now.to_string(),
                        before: None,
                        prefix,
                    },
                );
                rows.push(row("add", None, None, Some(desired.clone())));
            }
            Some(block) if block == *desired => {
                if recorded.as_deref() != Some(sha256_hex(&block).as_str()) {
                    rec.layers.insert(
                        name.clone(),
                        BlockRec {
                            sha256: sha256_hex(&block),
                            deployed_at: now.to_string(),
                            ..Default::default()
                        },
                    );
                }
                rows.push(row("unchanged", None, None, None));
            }
            Some(block) => {
                let by_hand = recorded.as_deref() != Some(sha256_hex(&block).as_str());
                if by_hand && !mode.attended {
                    rows.push(row(
                        "held",
                        Some("changed by hand since the last deploy; the next sync you confirm replaces it and keeps a copy".into()),
                        Some(block),
                        Some(desired.clone()),
                    ));
                    continue;
                }
                let prefix = rec
                    .layers
                    .get(&name)
                    .map(|r| r.prefix.clone())
                    .unwrap_or_default();
                let (start, stop) = span(&text, &name).unwrap_or((0, 0));
                text.replace_range(start..stop, desired);
                if by_hand {
                    backups.push((name.clone(), block.clone()));
                }
                rec.layers.insert(
                    name.clone(),
                    BlockRec {
                        sha256: sha256_hex(desired),
                        deployed_at: now.to_string(),
                        before: (block.len() <= BEFORE_CAP).then(|| block.clone()),
                        prefix,
                    },
                );
                let action = if by_hand { "replace" } else { "update" };
                let reason = by_hand.then(|| "changed by hand since the last deploy".to_string());
                rows.push(row(action, reason, Some(block), Some(desired.clone())));
            }
        }
    }

    let stale: Vec<String> = rec
        .layers
        .keys()
        .filter(|name| !wanted_names.contains(name.as_str()))
        .cloned()
        .collect();
    for name in stale {
        let row = |action, reason: Option<String>, before: Option<String>| Row {
            layer: name.clone(),
            folder: key.clone(),
            action,
            reason,
            before,
            after: None,
        };
        let Some((start, stop)) = span(&text, &name) else {
            rec.layers.remove(&name);
            continue;
        };
        let block = text[start..stop].to_string();
        let ours = rec
            .layers
            .get(&name)
            .is_some_and(|r| r.sha256 == sha256_hex(&block));
        if !mode.attended {
            rows.push(row(
                "held",
                Some(
                    "no layer asks for this block any more; the next sync you confirm removes it"
                        .into(),
                ),
                Some(block),
            ));
            continue;
        }
        if !ours {
            backups.push((name.clone(), block.clone()));
        }
        let prefix = rec
            .layers
            .get(&name)
            .map(|r| r.prefix.clone())
            .unwrap_or_default();
        remove_block(&mut text, &name, &prefix);
        rec.layers.remove(&name);
        let reason = (!ours).then(|| "changed by hand since the last deploy".to_string());
        rows.push(row("remove", reason, Some(block)));
    }
    if text.trim().is_empty() && rec.created_file && rec.layers.is_empty() {
        text.clear();
    }
    FolderPlan {
        folder: key,
        file,
        before,
        after: text,
        rows,
        rec,
        backups,
    }
}

/// One rule file as the deploy will leave it: `after` is its new text, `None` removes it.
struct RuleChange {
    file: PathBuf,
    after: Option<String>,
    writes: bool,
    row: Row,
    backup: Option<(String, String)>,
    /// What the ledger held for the file before this run, put back when the write fails.
    previous: Option<FileRec>,
}

fn plan_rules(
    mode: Mode,
    folder: &Path,
    wanted: &[(&LayerDef, Result<String, String>)],
    rec: &mut FolderRec,
    now: &str,
) -> Vec<RuleChange> {
    let key = folder_key(folder);
    let wanted: Vec<_> = wanted.iter().filter(|(l, _)| l.lands_as_rule()).collect();
    let names: BTreeSet<&str> = wanted.iter().map(|(l, _)| l.name.as_str()).collect();
    let mut out = Vec::new();
    let change = |name: &str,
                  action: &'static str,
                  reason: Option<&str>,
                  before: Option<String>,
                  after: Option<String>| Row {
        layer: name.to_string(),
        folder: key.clone(),
        action,
        reason: reason.map(String::from),
        before,
        after,
    };
    for (layer, built) in wanted {
        let name = layer.name.as_str();
        let file = folder.join(rule_file(name));
        let previous = rec.rules.get(name).cloned();
        let mut push = |row: Row, after: Option<String>, writes, backup| {
            out.push(RuleChange {
                file: file.clone(),
                after,
                writes,
                row,
                backup,
                previous: previous.clone(),
            });
        };
        let desired = match built {
            Ok(text) => text,
            Err(reason) => {
                push(
                    change(name, "failed", Some(reason), None, None),
                    None,
                    false,
                    None,
                );
                continue;
            }
        };
        let current = fsx::read_text(&file, FILE_CAP);
        let recorded = previous.as_ref().map(|r| r.sha256.clone());
        let record = |before: Option<String>| FileRec {
            sha256: sha256_hex(desired),
            deployed_at: now.to_string(),
            before,
        };
        match current {
            None => {
                for dir in RULE_DIRS {
                    if !fsx::is_dir(&folder.join(dir)) && !rec.created_dirs.iter().any(|d| d == dir)
                    {
                        rec.created_dirs.push(dir.to_string());
                    }
                }
                rec.rules.insert(name.to_string(), record(None));
                let row = change(name, "add", None, None, Some(desired.clone()));
                push(row, Some(desired.clone()), true, None);
            }
            Some(text) if text == *desired => {
                if recorded.as_deref() != Some(sha256_hex(&text).as_str()) {
                    rec.rules.insert(name.to_string(), record(None));
                }
                push(
                    change(name, "unchanged", None, None, None),
                    None,
                    false,
                    None,
                );
            }
            Some(text) if recorded.is_none() => {
                let reason = "a file Toolport did not write has this name; it is never overwritten, rename or remove it";
                let row = change(
                    name,
                    "held",
                    Some(reason),
                    Some(text),
                    Some(desired.clone()),
                );
                push(row, None, false, None);
            }
            Some(text) => {
                let by_hand = recorded.as_deref() != Some(sha256_hex(&text).as_str());
                if by_hand && !mode.attended {
                    let reason = "changed by hand since the last deploy; the next sync you confirm replaces it and keeps a copy";
                    let row = change(
                        name,
                        "held",
                        Some(reason),
                        Some(text),
                        Some(desired.clone()),
                    );
                    push(row, None, false, None);
                    continue;
                }
                let backup = by_hand.then(|| (name.to_string(), text.clone()));
                rec.rules.insert(
                    name.to_string(),
                    record((text.len() <= BEFORE_CAP).then(|| text.clone())),
                );
                let action = if by_hand { "replace" } else { "update" };
                let reason = by_hand.then_some("changed by hand since the last deploy");
                let row = change(name, action, reason, Some(text), Some(desired.clone()));
                push(row, Some(desired.clone()), true, backup);
            }
        }
    }

    let stale: Vec<String> = rec
        .rules
        .keys()
        .filter(|name| !names.contains(name.as_str()))
        .cloned()
        .collect();
    for name in stale {
        let file = folder.join(rule_file(&name));
        let Some(text) = fsx::read_text(&file, FILE_CAP) else {
            rec.rules.remove(&name);
            continue;
        };
        let previous = rec.rules.get(&name).cloned();
        let ours = previous
            .as_ref()
            .is_some_and(|r| r.sha256 == sha256_hex(&text));
        if !mode.attended {
            let reason =
                "no layer asks for this file any more; the next sync you confirm removes it";
            out.push(RuleChange {
                file,
                after: None,
                writes: false,
                row: change(&name, "held", Some(reason), Some(text), None),
                backup: None,
                previous,
            });
            continue;
        }
        rec.rules.remove(&name);
        let reason = (!ours).then_some("changed by hand since the last deploy");
        out.push(RuleChange {
            file,
            after: None,
            writes: true,
            row: change(&name, "remove", reason, Some(text.clone()), None),
            backup: (!ours).then(|| (name.clone(), text)),
            previous,
        });
    }
    out
}

/// Removes the folders a deploy made for rule files once nothing is left in them.
fn prune_rule_dirs(folder: &Path, rec: &mut FolderRec) {
    for dir in RULE_DIRS.iter().rev() {
        if !rec.created_dirs.iter().any(|d| d == dir) {
            continue;
        }
        let path = folder.join(dir);
        let empty = std::fs::read_dir(&path).is_ok_and(|mut it| it.next().is_none());
        if empty && std::fs::remove_dir(&path).is_ok() || !fsx::is_dir(&path) {
            rec.created_dirs.retain(|d| d != dir);
        }
    }
}

fn apply_rule(
    data_dir: &Path,
    now: i64,
    folder: &Path,
    change: &RuleChange,
) -> Result<Vec<String>, String> {
    let backups = match &change.backup {
        Some(backup) => write_backups(
            data_dir,
            now,
            &folder_key(folder),
            std::slice::from_ref(backup),
        )?,
        None => Vec::new(),
    };
    let shown = || format!("{}", change.file.display());
    match &change.after {
        Some(text) => {
            crate::fsx::atomic_write(&change.file, text, crate::fsx::Mode::KeepOrDefault)
                .map_err(|e| format!("{}: {e}", shown()))?;
            let rel = rule_file(&change.row.layer);
            ensure_exclude_line(folder, &rel).map_err(|e| e.to_string())?;
        }
        None => std::fs::remove_file(&change.file).map_err(|e| format!("{}: {e}", shown()))?,
    }
    Ok(backups)
}

fn wanted_layers(env: &Env, defs: &[LayerDef]) -> Vec<(PathBuf, usize, Result<String, String>)> {
    let home = fsx::canonical(&env.home);
    let mut out = Vec::new();
    for (index, layer) in defs.iter().enumerate() {
        if layer.scope != Scope::Folder {
            continue;
        }
        for folder in layer_defs::resolve_folders(layer, &env.roots, &env.clients_root) {
            let built = if fsx::canonical(&folder).starts_with(&home) {
                layer_text(env, layer)
            } else {
                Err(format!(
                    "{} is outside the home folder; a layer is delivered below it only",
                    folder.display()
                ))
            };
            out.push((folder, index, built));
        }
    }
    out
}

fn backup_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("plus").join("context-backups").join("layers")
}

fn write_backups(
    data_dir: &Path,
    now: i64,
    folder: &str,
    backups: &[(String, String)],
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (index, (layer, text)) in backups.iter().enumerate() {
        let slug: String = folder
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let path = backup_dir(data_dir).join(format!("{now}-{index}-{layer}-{slug}.md"));
        crate::fsx::atomic_write(&path, text, crate::fsx::Mode::Private)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        out.push(fsx::display(&path));
    }
    Ok(out)
}

/// Deploys the folder layers, or with `dry_run` lists what it would do. A folder that cannot be
/// written does not stop the others; its rows say `failed`.
pub fn deploy(host: &dyn Host, dry_run: bool, attended: bool) -> Result<Value, OpError> {
    let env = env(host)?;
    let defs = layer_defs::list(&env.roots);
    let mut ledger = load_ledger(&env.data_dir);
    let now_secs = host.now_unix();
    let now = fsx::zulu(now_secs);
    let wanted = wanted_layers(&env, &defs);
    let mut by_folder: BTreeMap<PathBuf, Wanted> = BTreeMap::new();
    for (folder, index, built) in wanted {
        by_folder
            .entry(folder)
            .or_default()
            .push((&defs[index], built));
    }
    for key in ledger.folders.keys() {
        let path = PathBuf::from(key);
        if fsx::is_dir(&path) {
            by_folder.entry(path).or_default();
        }
    }
    let mode = Mode { attended };
    let mut rows = Vec::new();
    let mut files = Vec::new();
    let mut changed = Vec::new();
    let mut backups = Vec::new();
    let mut up_to_date = 0;
    for (folder, wanted) in &by_folder {
        let mut plan = plan_folder(mode, folder, wanted, &ledger, &now);
        let rule_changes = plan_rules(mode, folder, wanted, &mut plan.rec, &now);
        let file = fsx::display(&plan.file);
        let writes = plan.before.as_deref().unwrap_or_default() != plan.after;
        let mut failure: Option<String> = None;
        if writes && !dry_run {
            let kept = write_backups(&env.data_dir, now_secs, &plan.folder, &plan.backups)
                .and_then(|made| {
                    backups.extend(made);
                    if plan.after.is_empty() && plan.before.is_some() {
                        std::fs::remove_file(&plan.file)
                            .map_err(|e| format!("{}: {e}", plan.file.display()))
                    } else {
                        crate::fsx::atomic_write(
                            &plan.file,
                            &plan.after,
                            crate::fsx::Mode::KeepOrDefault,
                        )
                        .map_err(|e| format!("{}: {e}", plan.file.display()))
                    }
                })
                .and_then(|()| {
                    ensure_exclude_line(folder, BLOCK_FILE)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                });
            failure = kept.err();
        }
        for row in &plan.rows {
            if row.action == "unchanged" {
                up_to_date += 1;
                continue;
            }
            let mut value = row.value(&file, dry_run);
            if let (Some(why), true) = (&failure, row.action != "held" && row.action != "failed") {
                value["action"] = json!("failed");
                value["reason"] = json!(why);
                value["applied"] = json!(false);
            }
            rows.push(value);
        }
        for change in &rule_changes {
            let rule = fsx::display(&change.file);
            if change.row.action == "unchanged" {
                up_to_date += 1;
                continue;
            }
            let mut value = change.row.value(&rule, dry_run);
            if change.writes {
                files.push(rule.clone());
            }
            if change.writes && !dry_run {
                match apply_rule(&env.data_dir, now_secs, folder, change) {
                    Ok(made) => {
                        backups.extend(made);
                        changed.push(rule);
                    }
                    Err(why) => {
                        value["action"] = json!("failed");
                        value["reason"] = json!(why);
                        value["applied"] = json!(false);
                        let name = change.row.layer.clone();
                        match &change.previous {
                            Some(previous) => plan.rec.rules.insert(name, previous.clone()),
                            None => plan.rec.rules.remove(&name),
                        };
                    }
                }
            }
            rows.push(value);
        }
        if writes && failure.is_none() {
            files.push(file.clone());
        }
        if !dry_run {
            prune_rule_dirs(folder, &mut plan.rec);
            let rec = if failure.is_none() {
                if writes {
                    changed.push(file);
                }
                plan.rec.clone()
            } else {
                // The block file was not written, but the rule files were.
                let mut kept = ledger
                    .folders
                    .get(&plan.folder)
                    .cloned()
                    .unwrap_or_default();
                kept.rules = plan.rec.rules.clone();
                kept.created_dirs = plan.rec.created_dirs.clone();
                kept
            };
            if rec.is_empty() {
                ledger.folders.remove(&plan.folder);
            } else {
                ledger.folders.insert(plan.folder.clone(), rec);
            }
        }
    }
    if !dry_run {
        save_ledger(&env.data_dir, &ledger).map_err(|e| OpError::failed("ledger", e))?;
    }
    Ok(json!({
        "rows": rows,
        "upToDate": up_to_date,
        "files": files,
        "changed": changed,
        "backups": backups,
        "undo": if changed.is_empty() { Value::Null } else { json!("toolportctl context layers undo") },
    }))
}

/// Puts back what the last deploy replaced and removes the blocks it added, in every folder
/// where the block still is what the deploy wrote. A block changed since is left and named.
pub fn undo(host: &dyn Host, dry_run: bool) -> Result<Value, OpError> {
    let env = env(host)?;
    let mut ledger = load_ledger(&env.data_dir);
    let mut rows = Vec::new();
    let mut changed = Vec::new();
    for (key, rec) in ledger.folders.clone() {
        let folder = PathBuf::from(&key);
        let mut kept = rec.clone();
        for (name, made) in &rec.rules {
            let path = folder.join(rule_file(name));
            let Some(current) = fsx::read_text(&path, FILE_CAP) else {
                kept.rules.remove(name);
                continue;
            };
            if sha256_hex(&current) != made.sha256 {
                rows.push(json!({
                    "layer": name, "folder": key, "action": "left",
                    "reason": "the file was changed by hand after the deploy",
                }));
                continue;
            }
            if !dry_run {
                match &made.before {
                    Some(before) => {
                        crate::fsx::atomic_write(&path, before, crate::fsx::Mode::KeepOrDefault)
                    }
                    None => std::fs::remove_file(&path),
                }
                .map_err(|e| OpError::failed("write", format!("{}: {e}", path.display())))?;
            }
            kept.rules.remove(name);
            changed.push(fsx::display(&path));
            rows.push(json!({
                "layer": name, "folder": key,
                "action": if made.before.is_some() { "restore" } else { "remove" },
            }));
        }
        if !dry_run {
            prune_rule_dirs(&folder, &mut kept);
        }
        let file = folder.join(BLOCK_FILE);
        let Some(original) = fsx::read_text(&file, FILE_CAP) else {
            kept.layers.clear();
            if kept.is_empty() {
                ledger.folders.remove(&key);
            } else {
                ledger.folders.insert(key, kept);
            }
            continue;
        };
        let mut text = original.clone();
        for (name, block) in &rec.layers {
            let Some((start, stop)) = span(&text, name) else {
                kept.layers.remove(name);
                continue;
            };
            if sha256_hex(&text[start..stop]) != block.sha256 {
                rows.push(json!({
                    "layer": name, "folder": key, "action": "left",
                    "reason": "the block was changed by hand after the deploy",
                }));
                continue;
            }
            match &block.before {
                Some(before) => text.replace_range(start..stop, before),
                None => {
                    remove_block(&mut text, name, &block.prefix);
                }
            }
            kept.layers.remove(name);
            rows.push(json!({
                "layer": name, "folder": key,
                "action": if block.before.is_some() { "restore" } else { "remove" },
            }));
        }
        if text.trim().is_empty() && rec.created_file && kept.layers.is_empty() {
            text.clear();
        }
        if text != original {
            if !dry_run {
                if text.is_empty() {
                    std::fs::remove_file(&file).map_err(|e| {
                        OpError::failed("write", format!("{}: {e}", file.display()))
                    })?;
                } else {
                    crate::fsx::atomic_write(&file, &text, crate::fsx::Mode::KeepOrDefault)
                        .map_err(|e| {
                            OpError::failed("write", format!("{}: {e}", file.display()))
                        })?;
                }
            }
            changed.push(fsx::display(&file));
        }
        if kept.is_empty() {
            ledger.folders.remove(&key);
        } else {
            ledger.folders.insert(key, kept);
        }
    }
    if !dry_run {
        save_ledger(&env.data_dir, &ledger).map_err(|e| OpError::failed("ledger", e))?;
    }
    Ok(json!({ "dryRun": dry_run, "rows": rows, "changed": changed }))
}

/// For `layers ls`: where each folder layer lands and what state its blocks are in.
pub(super) struct Landing {
    pub folders: Vec<String>,
    pub deployed: usize,
    pub edited: usize,
    pub outdated: usize,
    pub missing: usize,
    /// Rule files with this layer's name that Toolport did not write.
    pub shadowed: usize,
    pub problem: Option<String>,
}

pub(super) fn landing(env: &Env, layer: &LayerDef) -> Landing {
    let ledger = load_ledger(&env.data_dir);
    let wanted = layer_text(env, layer);
    let folders = layer_defs::resolve_folders(layer, &env.roots, &env.clients_root);
    let (mut deployed, mut edited, mut outdated, mut missing, mut shadowed) = (0, 0, 0, 0, 0);
    for folder in &folders {
        let rec = ledger.folders.get(&folder_key(folder));
        let (found, recorded) = if layer.lands_as_rule() {
            let found = fsx::read_text(&folder.join(rule_file(&layer.name)), FILE_CAP);
            (
                found,
                rec.and_then(|rec| rec.rules.get(&layer.name))
                    .map(|r| r.sha256.as_str()),
            )
        } else {
            let text = fsx::read_text(&folder.join(BLOCK_FILE), FILE_CAP).unwrap_or_default();
            let found = span(&text, &layer.name).map(|(a, b)| text[a..b].to_string());
            (
                found,
                rec.and_then(|rec| rec.layers.get(&layer.name))
                    .map(|r| r.sha256.as_str()),
            )
        };
        match found.as_deref() {
            None => missing += 1,
            Some(block) => {
                let same = wanted.as_ref().is_ok_and(|w| w == block);
                if same {
                    deployed += 1;
                } else if recorded == Some(sha256_hex(block).as_str()) {
                    outdated += 1;
                } else if layer.lands_as_rule() && recorded.is_none() {
                    shadowed += 1;
                } else {
                    edited += 1;
                }
            }
        }
    }
    Landing {
        folders: folders.iter().map(|f| fsx::display(f)).collect(),
        deployed,
        edited,
        outdated,
        missing,
        shadowed,
        problem: wanted.err(),
    }
}
