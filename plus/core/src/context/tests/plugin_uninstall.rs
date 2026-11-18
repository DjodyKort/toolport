use crate::context::bundle_ledger::{self as ledger, ControlRec};
use crate::context::fsx;
use crate::context::plugin_uninstall::{self, Args, Claude, World};
use crate::context::testkit::{tree_snapshot, ScratchDir};
use crate::op::{ErrorKind, OpError};
use crate::skills::gitexec::CmdOutput;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

const ID: &str = "ecc@ecc";

#[derive(Clone, Copy)]
enum Answer {
    Removes,
    RemovesAndClearsCache,
    ExitsWith(i32),
    ExitsZeroButKeeps,
    NotFound,
}

struct FakeClaude {
    answer: Answer,
    home: PathBuf,
    calls: RefCell<Vec<Vec<String>>>,
}

impl Claude for FakeClaude {
    fn run(&self, args: &[&str]) -> Result<CmdOutput, String> {
        self.calls
            .borrow_mut()
            .push(args.iter().map(|a| a.to_string()).collect());
        let list = self.home.join(".claude/plugins/installed_plugins.json");
        let drop_record = || {
            let mut doc: Value =
                serde_json::from_str(&std::fs::read_to_string(&list).unwrap()).unwrap();
            doc["plugins"].as_object_mut().unwrap().remove(ID);
            std::fs::write(&list, doc.to_string()).unwrap();
        };
        match self.answer {
            Answer::Removes => drop_record(),
            Answer::RemovesAndClearsCache => {
                drop_record();
                std::fs::remove_dir_all(self.home.join(".claude/plugins/cache/ecc/ecc")).unwrap();
            }
            Answer::ExitsWith(code) => {
                return Ok(CmdOutput {
                    code,
                    stdout: String::new(),
                    stderr: "\nError: plugin store is locked\nmore\n".into(),
                })
            }
            Answer::ExitsZeroButKeeps => {}
            Answer::NotFound => return Err("claude was not found (claude)".into()),
        }
        Ok(CmdOutput::default())
    }
}

struct Case {
    _scratch: ScratchDir,
    home: PathBuf,
    data: PathBuf,
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Case {
    fn new(tag: &str) -> Self {
        let scratch = ScratchDir::new(tag);
        let base = fsx::canonical(scratch.path());
        let home = base.join("home");
        let data = base.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let claude = home.join(".claude");
        let install = claude.join("plugins/cache/ecc/ecc/1.2.0");
        put(
            &claude.join("plugins/installed_plugins.json"),
            &json!({
                "version": 2,
                "plugins": {
                    ID: [{"scope": "user", "version": "1.2.0", "installPath": install}],
                    "mine@own": [{"scope": "user"}],
                }
            })
            .to_string(),
        );
        put(
            &claude.join("settings.json"),
            &json!({"enabledPlugins": {ID: true}}).to_string(),
        );
        put(&claude.join("plugins/data/ecc-ecc/state.json"), "{}");
        put(
            &install.join("skills/tdd/SKILL.md"),
            "---\nname: tdd\n---\n",
        );
        put(
            &install.join("skills/review/SKILL.md"),
            "---\nname: review\n---\n",
        );
        put(&install.join("agents/planner.md"), "planner\n");
        put(&install.join("commands/plan.md"), "plan\n");
        put(&install.join("commands/ship.md"), "ship\n");
        put(
            &install.join("hooks/hooks.json"),
            &json!({"hooks": {
                "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "a"}, {"type": "command", "command": "b"}]}],
                "Stop": [{"hooks": [{"type": "command", "command": "c"}]}],
            }})
            .to_string(),
        );
        put(
            &install.join(".mcp.json"),
            &json!({"mcpServers": {"docs": {"command": "x"}}}).to_string(),
        );
        put(
            &claude.join("plugins/marketplaces/ecc/.claude-plugin/marketplace.json"),
            &json!({"name": "ecc", "plugins": [{"name": "ecc", "source": "./"}]}).to_string(),
        );
        Self {
            _scratch: scratch,
            home,
            data,
        }
    }

    fn claude(&self, answer: Answer) -> FakeClaude {
        FakeClaude {
            answer,
            home: self.home.clone(),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn run_id(&self, id: &str, apply: bool, claude: &FakeClaude) -> Result<Value, OpError> {
        let claude_home = self.home.join(".claude");
        plugin_uninstall::run(
            &World {
                claude_home: &claude_home,
                data_dir: &self.data,
            },
            &Args { id, apply },
            claude,
        )
    }

    fn run(&self, apply: bool, claude: &FakeClaude) -> Result<Value, OpError> {
        self.run_id(ID, apply, claude)
    }

    fn list(&self) -> Value {
        serde_json::from_str(
            &std::fs::read_to_string(self.home.join(".claude/plugins/installed_plugins.json"))
                .unwrap(),
        )
        .unwrap()
    }
}

fn details(data: &Value) -> String {
    data["plan"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["detail"].as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn warnings(data: &Value) -> String {
    data["plan"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" | ")
}

#[test]
fn plan_names_what_goes_and_stays_and_runs_nothing() {
    let w = Case::new("un-plan");
    let claude = w.claude(Answer::Removes);
    let before = tree_snapshot(&w.home);
    let plan = w.run(false, &claude).unwrap();
    assert_eq!(plan["dryRun"], true);
    assert_eq!(plan["result"], Value::Null);
    assert_eq!(plan["removes"]["skills"], json!(["review", "tdd"]));
    assert_eq!(plan["removes"]["agents"], json!(["planner"]));
    assert_eq!(plan["removes"]["commands"], json!(["plan", "ship"]));
    assert_eq!(plan["removes"]["hooks"], 3);
    assert_eq!(plan["removes"]["mcpServers"], json!(["docs"]));
    let steps = details(&plan);
    assert!(steps.contains("claude plugin uninstall ecc@ecc --scope user"));
    assert!(steps.contains("goes with it: 2 skills (review, tdd), 1 agent (planner), 2 commands (plan, ship), 3 hook handlers, 1 MCP server (docs)"));
    assert!(steps.contains("its cache folder (version 1.2.0) goes"));
    assert!(steps.contains("its persistent data folder goes too"));
    assert_eq!(
        plan["dataPath"],
        json!(w
            .home
            .join(".claude/plugins/data/ecc-ecc")
            .display()
            .to_string())
    );
    assert!(steps.contains("stays:") && steps.contains("the ecc marketplace"));
    assert_eq!(
        plan["cachePath"],
        json!(w
            .home
            .join(".claude/plugins/cache/ecc/ecc")
            .display()
            .to_string())
    );
    assert_eq!(
        plan["plan"]["undo"],
        "claude plugin install ecc@ecc --scope user"
    );
    assert!(
        claude.calls.borrow().is_empty(),
        "a preview never runs claude"
    );
    assert_eq!(tree_snapshot(&w.home), before);
}

#[test]
fn apply_runs_the_user_scope_uninstall_and_checks_the_list() {
    let w = Case::new("un-apply");
    let claude = w.claude(Answer::RemovesAndClearsCache);
    let done = w.run(true, &claude).unwrap();
    assert_eq!(
        *claude.calls.borrow(),
        vec![vec!["plugin", "uninstall", ID, "--scope", "user"]]
    );
    assert_eq!(done["dryRun"], false);
    assert_eq!(done["result"]["applied"], true);
    assert_eq!(
        done["result"]["changed"],
        json!(["uninstalled ecc@ecc (scope user)"])
    );
    assert_eq!(done["cacheLeft"], false);
    assert!(w.list()["plugins"].get(ID).is_none());
    assert!(w.list()["plugins"].get("mine@own").is_some());
}

#[test]
fn a_cache_folder_that_stays_is_said_not_deleted() {
    let w = Case::new("un-cache");
    let claude = w.claude(Answer::Removes);
    let done = w.run(true, &claude).unwrap();
    assert_eq!(done["cacheLeft"], true);
    assert!(warnings(&done).contains("is still there; Claude Code clears it later"));
    assert!(w.home.join(".claude/plugins/cache/ecc/ecc/1.2.0").is_dir());
}

#[test]
fn an_id_nobody_knows_is_not_found_and_a_bad_id_is_usage() {
    let w = Case::new("un-unknown");
    let claude = w.claude(Answer::Removes);
    let err = w.run_id("ghost@x", true, &claude).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(err
        .message
        .contains("ghost@x is not an installed or known plugin"));
    for bad in ["ecc", "a@b@c", "bad id@x", "@x", "x@"] {
        let err = w.run_id(bad, true, &claude).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Usage, "{bad}");
        assert!(err.message.contains("invalid plugin id"), "{bad}");
    }
    assert!(claude.calls.borrow().is_empty());
}

#[test]
fn a_plugin_that_is_gone_is_nothing_to_do_and_runs_nothing() {
    let w = Case::new("un-again");
    let first = w.claude(Answer::Removes);
    w.run(true, &first).unwrap();
    let claude = w.claude(Answer::Removes);
    for apply in [false, true] {
        let again = w.run(apply, &claude).unwrap();
        assert_eq!(again["nothingToDo"], true);
        assert_eq!(again["installed"], false);
        assert!(again["plan"]["summary"]
            .as_str()
            .unwrap()
            .contains("ecc@ecc is not installed"));
        assert_eq!(again["plan"]["steps"], json!([]));
    }
    assert!(claude.calls.borrow().is_empty());
}

#[test]
fn a_failing_claude_is_an_error_and_the_list_is_untouched() {
    let w = Case::new("un-fail");
    let list = w.list();
    let claude = w.claude(Answer::ExitsWith(3));
    let err = w.run(true, &claude).unwrap_err();
    assert_eq!(err.code(), "claude_failed");
    assert!(err
        .message
        .contains("exited 3: Error: plugin store is locked"));
    assert_eq!(w.list(), list);

    let missing = w.claude(Answer::NotFound);
    let err = w.run(true, &missing).unwrap_err();
    assert_eq!(err.code(), "claude_failed");
    assert!(err.message.contains("claude was not found"));
}

#[test]
fn exit_zero_with_the_plugin_still_listed_is_not_success() {
    let w = Case::new("un-still");
    let claude = w.claude(Answer::ExitsZeroButKeeps);
    let err = w.run(true, &claude).unwrap_err();
    assert_eq!(err.code(), "still_installed");
    assert!(err.message.contains("is still on the install list"));
}

#[test]
fn other_scopes_stay_and_a_project_only_install_is_nothing_to_do() {
    let w = Case::new("un-scopes");
    let list = w.home.join(".claude/plugins/installed_plugins.json");
    put(
        &list,
        &json!({"version": 2, "plugins": {ID: [
            {"scope": "user", "installPath": "/gone"},
            {"scope": "project", "projectPath": "/work/app"},
        ]}})
        .to_string(),
    );
    let claude = w.claude(Answer::Removes);
    let plan = w.run(false, &claude).unwrap();
    assert_eq!(plan["otherScopes"], json!(["project (/work/app)"]));
    assert!(warnings(&plan).contains("also installed for project (/work/app); those installs stay"));
    assert!(details(&plan).contains("its folder could not be read"));

    put(
        &list,
        &json!({"version": 2, "plugins": {ID: [{"scope": "project", "projectPath": "/work/app"}]}})
            .to_string(),
    );
    let only = w.run(true, &claude).unwrap();
    assert_eq!(only["nothingToDo"], true);
    assert!(only["plan"]["summary"]
        .as_str()
        .unwrap()
        .contains("installed for project (/work/app) only"));
    assert!(claude.calls.borrow().is_empty());
}

#[test]
fn folders_that_plugins_off_wrote_to_are_named() {
    let w = Case::new("un-off-entries");
    ledger::update(&w.data, |all| {
        all.controls
            .entry("/work/app".into())
            .or_default()
            .insert("off:ecc@ecc".into(), ControlRec::default());
    })
    .unwrap();
    let plan = w.run(false, &w.claude(Answer::Removes)).unwrap();
    assert!(warnings(&plan).contains("in 1 folder(s): /work/app"));
    assert!(warnings(&plan).contains("plugins on ecc@ecc --cwd <folder>"));
}

#[test]
fn an_unreadable_install_list_stops_before_anything_runs() {
    let w = Case::new("un-unreadable");
    put(
        &w.home.join(".claude/plugins/installed_plugins.json"),
        "{ nope",
    );
    let claude = w.claude(Answer::Removes);
    let err = w.run(true, &claude).unwrap_err();
    assert_eq!(err.code(), "install_list_unreadable");
    assert!(claude.calls.borrow().is_empty());
}
