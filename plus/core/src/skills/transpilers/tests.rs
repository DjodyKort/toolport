use super::agents_md::{self, html_escape};
use super::*;
use crate::skills::parser::{parse_skill_file, Skill, SkillType};
use crate::skills::transpiler::Transpiler;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use toolport_plus_api::memory::MemoryHost;
use toolport_plus_api::SettingsStore;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("skills-wave1-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn skill(root: &Path, dir: &str, front: &str, body: &str) -> Skill {
    let p = root.join(dir).join("SKILL.md");
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    if front.contains("hooks:") {
        let scripts = p.parent().unwrap().join("scripts");
        fs::create_dir_all(&scripts).unwrap();
        for f in ["a.sh", "b.sh"] {
            fs::write(scripts.join(f), "#!/bin/sh\n").unwrap();
        }
    }
    fs::write(&p, format!("---\n{front}---\n{body}\n")).unwrap();
    parse_skill_file(&p).unwrap()
}

#[test]
fn registry_order_follows_mcpm_import_order() {
    let reg = registry();
    let keys: Vec<&str> = reg.all().map(|t| t.client_key()).collect();
    assert_eq!(keys, ["agents-md", "claude-code"]);
}

#[test]
fn html_escape_matches_python() {
    assert_eq!(
        html_escape(r#"a & b < c > "d" 'e'"#),
        "a &amp; b &lt; c &gt; &quot;d&quot; &#x27;e&#x27;"
    );
}

#[test]
fn claude_rule_paths_is_a_flow_list() {
    let t = Tmp::new("rule");
    let mut s = skill(
        &t.0,
        "python-style",
        "name: python-style\ndescription: d\nglobs: \"**/*.py, src/**,, \"\n",
        "Body",
    );
    s.skill_type = SkillType::Rule;
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        "---\npaths: [\"**/*.py\", \"src/**\"]\n---\n\nBody\n"
    );
    assert!(out.output_path.ends_with(".claude/rules/python-style.md"));
}

#[test]
fn claude_rule_without_globs_has_no_frontmatter() {
    let t = Tmp::new("rule-plain");
    let mut s = skill(&t.0, "r", "name: r\ndescription: d\n", "Body");
    s.skill_type = SkillType::Rule;
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(out.content, "Body\n");
}

#[test]
fn claude_manual_skill_disables_model_invocation() {
    let t = Tmp::new("manual");
    let s = skill(
        &t.0,
        "m",
        "name: m\ndescription: d\nactivation: manual\nallowed-tools: Read\n",
        "Body",
    );
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        "---\nname: m\ndescription: \"d\"\nallowed-tools: Read\ndisable-model-invocation: true\n---\n\nBody\n"
    );
}

const HOOKED: &str = "name: h\ndescription: d\nhooks:\n  SessionStart:\n    command: scripts/a.sh\n  PreCompact:\n    command: scripts/b.sh\n    matcher: auto\n";

fn settings(root: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(root.join(".claude/settings.json")).unwrap()).unwrap()
}

const FOREIGN_SETTINGS: &str = "{\"theme\": \"dark\", \"hooks\": {\"PreCompact\": [{\"matcher\": \"*\", \"hooks\": [{\"type\": \"command\", \"command\": \"/u/keep.sh\"}]}]}}";

#[test]
fn hooks_install_is_idempotent_and_revocable() {
    let t = Tmp::new("hooks");
    let s = skill(&t.0, "h", HOOKED, "B");
    let dst = t.0.join(".claude/skills/h/scripts");
    fs::create_dir_all(&dst).unwrap();
    fs::write(dst.join("a.sh"), "#!/bin/sh\n").unwrap();
    fs::write(t.0.join(".claude/settings.json"), FOREIGN_SETTINGS).unwrap();
    let ct = claude_code::ClaudeCode;
    let store = MemoryHost::default();
    let ids = ct.install_hooks(&s, &t.0, &store).unwrap();
    assert_eq!(ids.len(), 2);
    let installed = fs::read_to_string(t.0.join(".claude/settings.json")).unwrap();
    assert_eq!(ct.install_hooks(&s, &t.0, &store).unwrap(), ids);
    assert_eq!(
        fs::read_to_string(t.0.join(".claude/settings.json")).unwrap(),
        installed
    );
    assert_eq!(
        settings(&t.0)["hooks"]["PreCompact"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dst.join("a.sh")).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0);
    }
    let removed = ct.uninstall_hooks(&t.0, &ids, &store).unwrap();
    assert_eq!(removed.len(), 2);
    let after = settings(&t.0);
    assert_eq!(after["theme"], "dark");
    assert_eq!(after["hooks"]["PreCompact"].as_array().unwrap().len(), 1);
    assert!(after["hooks"].get("SessionStart").is_none());
}

#[test]
fn a_user_level_hook_goes_into_the_settings_of_the_config_dir() {
    let t = Tmp::new("hooks-moved");
    let profile = t.0.join("profile");
    let _paths = crate::fsx::enter(crate::fsx::Paths {
        home: Some(t.0.clone()),
        data_dir: None,
    });
    let _dir = crate::fsx::enter_claude_dir(&profile);
    let s = skill(&t.0, "h", HOOKED, "B");
    fs::create_dir_all(profile.join("skills/h/scripts")).unwrap();
    let ct = claude_code::ClaudeCode;
    let store = MemoryHost::default();
    let ids = ct.install_hooks(&s, &t.0, &store).unwrap();
    let real = fs::canonicalize(&profile).unwrap();
    assert!(ids.iter().all(|id| Path::new(id).starts_with(&real)));
    assert!(profile.join("settings.json").is_file());
    assert!(!t.0.join(".claude").exists());
    ct.uninstall_hooks(&t.0, &ids, &store).unwrap();
    assert!(!fs::read_to_string(profile.join("settings.json"))
        .unwrap()
        .contains("hooks"));
}

#[test]
fn uninstalling_the_last_hook_drops_the_hooks_key() {
    let t = Tmp::new("hooks-drop");
    let s = skill(&t.0, "h", HOOKED, "B");
    let ct = claude_code::ClaudeCode;
    let store = MemoryHost::default();
    let ids = ct.install_hooks(&s, &t.0, &store).unwrap();
    ct.uninstall_hooks(&t.0, &ids, &store).unwrap();
    assert!(settings(&t.0).get("hooks").is_none());
}

#[test]
fn malformed_settings_are_an_error_and_the_file_is_left_alone() {
    let t = Tmp::new("hooks-bad");
    fs::create_dir_all(t.0.join(".claude")).unwrap();
    fs::write(t.0.join(".claude/settings.json"), "{nope").unwrap();
    let s = skill(&t.0, "h", HOOKED, "B");
    let ct = claude_code::ClaudeCode;
    let store = MemoryHost::default();
    ct.install_hooks(&s, &t.0, &store).unwrap_err();
    ct.uninstall_hooks(&t.0, &["/x/a.sh".to_string()], &store)
        .unwrap_err();
    assert_eq!(
        fs::read_to_string(t.0.join(".claude/settings.json")).unwrap(),
        "{nope"
    );
}

#[test]
fn a_settings_file_that_is_not_an_object_is_refused() {
    let t = Tmp::new("hooks-array");
    fs::create_dir_all(t.0.join(".claude")).unwrap();
    fs::write(t.0.join(".claude/settings.json"), "[]").unwrap();
    let s = skill(&t.0, "h", HOOKED, "B");
    let err = claude_code::ClaudeCode
        .install_hooks(&s, &t.0, &MemoryHost::default())
        .unwrap_err();
    assert!(err.contains("top level is not an object"), "{err}");
    assert_eq!(
        fs::read_to_string(t.0.join(".claude/settings.json")).unwrap(),
        "[]"
    );
}

struct Conflicting(MemoryHost);

impl SettingsStore for Conflicting {
    fn claude_settings_paths(&self) -> Vec<PathBuf> {
        self.0.claude_settings_paths()
    }

    fn read_settings(&self, path: &Path) -> Result<(Value, Option<String>), String> {
        self.0.read_settings(path)
    }

    fn write_key(&self, path: &Path, _: Option<&str>, _: &Value, key: &str) -> Result<(), String> {
        Err(format!(
            "Client config conflict at {}: '{key}' changed. Config unchanged.",
            path.display()
        ))
    }
}

#[test]
fn a_refused_write_leaves_the_file_and_reports_the_conflict() {
    let t = Tmp::new("hooks-conflict");
    let s = skill(&t.0, "h", HOOKED, "B");
    fs::create_dir_all(t.0.join(".claude")).unwrap();
    fs::write(t.0.join(".claude/settings.json"), FOREIGN_SETTINGS).unwrap();
    let store = Conflicting(MemoryHost::default());
    let err = claude_code::ClaudeCode
        .install_hooks(&s, &t.0, &store)
        .unwrap_err();
    assert!(err.contains("Client config conflict"), "{err}");
    assert_eq!(
        fs::read_to_string(t.0.join(".claude/settings.json")).unwrap(),
        FOREIGN_SETTINGS
    );
}

#[test]
fn agents_md_block_roundtrip_and_clean() {
    let t = Tmp::new("agents");
    fs::write(t.0.join("AGENTS.md"), "# Mine\n\nKeep this.\n").unwrap();
    let s = skill(&t.0, "q", "name: q\ndescription: a \"b\" & c\n", "B");
    let out = agents_md::AgentsMd
        .transpile_all(std::slice::from_ref(&s), &t.0)
        .unwrap()
        .unwrap();
    assert!(out
        .content
        .contains("<skill name=\"q\" description=\"a &quot;b&quot; &amp; c\" />"));
    fs::write(&out.output_path, &out.content).unwrap();
    assert_eq!(agents_md::clean(&t.0).unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(t.0.join("AGENTS.md")).unwrap(),
        "# Mine\n\nKeep this.\n"
    );
}

const MULTI_LINE_FRONT: &str = "name: handoff-notes\ndescription: |-\n  Write a handoff note at the end of a session.\n  Use when the user says \"wrap up\" or \"stop for today\".\n\n  Do not use it for mid-session summaries.\nallowed-tools: Read, Write\n";

#[test]
fn claude_multi_line_description_is_an_indented_block_byte_for_byte() {
    let t = Tmp::new("multiline");
    let s = skill(
        &t.0,
        "handoff-notes",
        MULTI_LINE_FRONT,
        "# Handoff notes\n\nSummarise what is in flight.",
    );
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        concat!(
            "---\n",
            "name: handoff-notes\n",
            "description: |-\n",
            "  Write a handoff note at the end of a session.\n",
            "  Use when the user says \"wrap up\" or \"stop for today\".\n",
            "\n",
            "  Do not use it for mid-session summaries.\n",
            "allowed-tools: Read, Write\n",
            "---\n",
            "\n",
            "# Handoff notes\n",
            "\n",
            "Summarise what is in flight.\n",
        )
    );
    assert!(out
        .output_path
        .ends_with(".claude/skills/handoff-notes/SKILL.md"));
}

#[test]
fn claude_description_forms_of_the_library_are_emitted_in_one_canonical_shape() {
    let t = Tmp::new("multiline-forms");
    let want = "---\nname: n\ndescription: |-\n  First line.\n  Second line with it's \"quotes\".\n---\n\nB\n";
    for (tag, description) in [
        (
            "literal",
            "|-\n  First line.\n  Second line with it's \"quotes\".\n",
        ),
        (
            "single-quoted",
            "'First line.\n\n  Second line with it''s \"quotes\".'\n",
        ),
        (
            "double-quoted",
            "\"First line.\\nSecond line with it's \\\"quotes\\\".\"\n",
        ),
    ] {
        let s = skill(
            &t.0,
            tag,
            &format!("name: n\ndescription: {description}"),
            "B",
        );
        let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
        assert_eq!(out.content, want, "{tag}");
    }
}

#[test]
fn claude_description_with_a_trailing_newline_keeps_it_in_a_clip_block() {
    let t = Tmp::new("multiline-clip");
    let s = skill(
        &t.0,
        "n",
        "name: n\ndescription: |\n  Line one.\n  Line two.\n",
        "B",
    );
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        "---\nname: n\ndescription: |\n  Line one.\n  Line two.\n---\n\nB\n"
    );
}

#[test]
fn claude_one_line_description_keeps_mcpm_bytes_even_with_yaml_syntax_inside() {
    let t = Tmp::new("oneline");
    let s = skill(
        &t.0,
        "n",
        "name: n\ndescription: 'Use when: asked # not a comment'\n",
        "B",
    );
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        "---\nname: n\ndescription: \"Use when: asked # not a comment\"\n---\n\nB\n"
    );
}

#[test]
fn claude_one_line_description_with_quotes_is_single_quoted() {
    let t = Tmp::new("quotes");
    let s = skill(
        &t.0,
        "n",
        "name: n\ndescription: 'Say \"hi\" and don''t panic'\n",
        "B",
    );
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        "---\nname: n\ndescription: 'Say \"hi\" and don''t panic'\n---\n\nB\n"
    );
}

#[test]
fn claude_skill_paths_that_yaml_cannot_read_unquoted_are_quoted() {
    let t = Tmp::new("paths");
    let s = skill(
        &t.0,
        "n",
        "name: n\ndescription: d\nglobs: \"**/*.py\"\n",
        "B",
    );
    let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
    assert_eq!(
        out.content,
        "---\nname: n\ndescription: \"d\"\npaths: \"**/*.py\"\n---\n\nB\n"
    );
}

#[test]
fn claude_allowed_tools_are_quoted_only_when_yaml_would_misread_them() {
    let t = Tmp::new("tools");
    for (tools, want) in [
        (
            "Read, Grep, Bash(git diff:*)",
            "Read, Grep, Bash(git diff:*)",
        ),
        ("Bash(git log: --oneline)", "\"Bash(git log: --oneline)\""),
        ("Read # and more", "\"Read # and more\""),
    ] {
        let s = skill(
            &t.0,
            "n",
            &format!("name: n\ndescription: d\nallowed-tools: '{tools}'\n"),
            "B",
        );
        let out = claude_code::ClaudeCode.transpile(&s, &t.0).unwrap();
        assert!(
            out.content.contains(&format!("\nallowed-tools: {want}\n")),
            "{tools}: {}",
            out.content
        );
    }
}

#[test]
fn hooks_install_applies_a_changed_matcher_to_the_hook_it_installed() {
    let t = Tmp::new("hooks-matcher");
    let first = skill(&t.0, "h", HOOKED, "B");
    let dst = t.0.join(".claude/skills/h/scripts");
    fs::create_dir_all(&dst).unwrap();
    fs::write(dst.join("b.sh"), "#!/bin/sh\n").unwrap();
    fs::write(t.0.join(".claude/settings.json"), FOREIGN_SETTINGS).unwrap();
    let ct = claude_code::ClaudeCode;
    let store = MemoryHost::default();
    ct.install_hooks(&first, &t.0, &store).unwrap();
    let changed = skill(
        &t.0,
        "h",
        &HOOKED.replace("matcher: auto", "matcher: manual"),
        "B",
    );
    ct.install_hooks(&changed, &t.0, &store).unwrap();
    let entries = settings(&t.0)["hooks"]["PreCompact"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(
        entries[0]["matcher"], "*",
        "the hook that is not ours keeps its matcher"
    );
    assert_eq!(entries[1]["matcher"], "manual");
}

#[test]
fn hooks_install_moves_its_hook_out_of_an_entry_it_shares_when_the_matcher_changes() {
    let t = Tmp::new("hooks-shared");
    let s = skill(&t.0, "h", HOOKED, "B");
    let ct = claude_code::ClaudeCode;
    let store = MemoryHost::default();
    let ids = ct.install_hooks(&s, &t.0, &store).unwrap();
    let ours = ids.iter().find(|id| id.ends_with("b.sh")).unwrap();
    let shared = format!(
        "{{\"hooks\": {{\"PreCompact\": [{{\"matcher\": \"*\", \"hooks\": [{{\"type\": \"command\", \"command\": \"/u/keep.sh\"}}, {{\"type\": \"command\", \"command\": {ours:?}}}]}}]}}}}"
    );
    fs::write(t.0.join(".claude/settings.json"), shared).unwrap();
    ct.install_hooks(&s, &t.0, &store).unwrap();
    let entries = settings(&t.0)["hooks"]["PreCompact"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        entries[0]["hooks"].as_array().unwrap().len(),
        1,
        "{entries:?}"
    );
    assert_eq!(entries[0]["hooks"][0]["command"], "/u/keep.sh");
    assert_eq!(entries[1]["matcher"], "auto");
    assert_eq!(entries[1]["hooks"][0]["command"], ours.as_str());
}
