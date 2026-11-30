//! `mewkit agents model list|explain|apply` end to end against this
//! checkout's kit, in a temp home and project: the JSON shape scripts read,
//! the statuses a config change and a hand edit produce, and the exit codes.
mod support;

use serde_json::Value;
use support::skill_store::{changed_kit, with_kit_dir};
use support::temp_home::TempHome;
use support::{code, json, read, text, write};

/// Whether `text` has `line` as a whole line, whatever its line endings.
fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

fn installed(targets: &str) -> TempHome {
    let env = TempHome::new();
    let out = env.with_kit(&["init", "--target", targets, "--yes"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    env
}

fn rows(env: &TempHome, target: &str) -> Vec<Value> {
    let out = env.with_kit(&["agents", "model", "list", "--target", target, "--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    json(&out)[0]["agents"].as_array().unwrap().clone()
}

fn agent<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    rows.iter().find(|r| r["agent"] == name).unwrap()
}

fn add_config(env: &TempHome, text: &str) {
    let p = env.project();
    // Only a Claude Code install writes the config stub.
    let config = std::fs::read_to_string(p.join(".meowkit/config.yaml")).unwrap_or_default();
    write(&p, ".meowkit/config.yaml", &format!("{config}{text}"));
}

#[test]
fn the_list_json_shape_is_stable() {
    let env = installed("codex");
    let out = env.with_kit(&["agents", "model", "list", "--json"]);
    let doc = json(&out);
    let runtime = doc[0].as_object().unwrap();
    let keys: Vec<&str> = runtime.keys().map(String::as_str).collect();
    assert_eq!(keys, ["target", "scope", "agents", "warnings"]);
    let row = agent(runtime["agents"].as_array().unwrap(), "tester");
    let keys: Vec<&str> = row
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "target",
            "agent",
            "tier",
            "path",
            "model_in_file",
            "resolved_model",
            "level",
            "status"
        ]
    );
    assert_eq!(row["status"], "in-sync");
    assert_eq!(row["level"], "kit");
    assert_eq!(row["path"], ".codex/agents/tester.toml");
}

#[test]
fn a_tier_key_makes_files_pending_and_apply_writes_them() {
    let env = installed("codex");
    add_config(&env, "codexModels:\n  sonnet: gpt-7-test\n  testr: x\n");
    let listed = rows(&env, "codex");
    let tester = agent(&listed, "tester");
    assert_eq!(tester["status"], "pending");
    assert_eq!(tester["level"], "project-tier");
    assert_eq!(tester["resolved_model"], "gpt-7-test");
    let out = env.with_kit(&["agents", "model", "list", "--target", "codex", "--json"]);
    let warnings = json(&out)[0]["warnings"].to_string();
    assert!(warnings.contains("codexModels.testr"), "{warnings}");

    let out = env.with_kit(&["agents", "model", "apply", "--target", "codex"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let file = read(&env.project(), ".codex/agents/tester.toml");
    assert!(file.contains("model = \"gpt-7-test\""), "{file}");
    assert_eq!(agent(&rows(&env, "codex"), "tester")["status"], "in-sync");
}

#[test]
fn a_hand_edited_model_needs_confirmation_and_an_edited_file_is_never_written() {
    let env = installed("claude-code");
    let p = env.project();
    let tester = read(&p, ".claude/agents/tester.md");
    write(
        &p,
        ".claude/agents/tester.md",
        &tester.replacen("model: sonnet", "model: opus", 1),
    );
    let reviewer = read(&p, ".claude/agents/reviewer.md");
    write(
        &p,
        ".claude/agents/reviewer.md",
        &format!("{reviewer}\nmine\n"),
    );
    let listed = rows(&env, "claude-code");
    assert_eq!(agent(&listed, "tester")["status"], "edited-model");
    assert_eq!(agent(&listed, "reviewer")["status"], "edited");

    let out = env.with_kit(&["agents", "model", "apply", "--json"]);
    assert_eq!(code(&out), 1, "{}", text(&out));
    assert_eq!(
        json(&out)["need_confirmation"][0],
        ".claude/agents/tester.md"
    );

    let out = env.with_kit(&["agents", "model", "apply", "--yes"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(has_line(
        &read(&p, ".claude/agents/tester.md"),
        "model: sonnet"
    ));
    assert!(read(&p, ".claude/agents/reviewer.md").ends_with("\nmine\n"));
}

#[test]
fn explain_names_the_deciding_level_and_refuses_an_unknown_agent() {
    let env = installed("codex");
    add_config(
        &env,
        "codexModels:\n  tester: haiku\n  sonnet: gpt-7-test\n",
    );
    let out = env.with_kit(&[
        "agents", "model", "explain", "tester", "--target", "codex", "--json",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let doc = json(&out);
    // The agent key holds a tier name, which Codex cannot use: the tier key answers.
    assert_eq!(doc["level"], "project-tier");
    assert!(
        doc["levels"][0]["unusable"]
            .as_str()
            .unwrap()
            .contains("a tier")
    );
    assert_eq!(
        doc["next"],
        "mewkit agents model apply tester --target codex"
    );
    let out = env.with_kit(&["agents", "model", "explain", "nobody", "--target", "codex"]);
    assert_eq!(code(&out), 2, "{}", text(&out));
}

#[test]
fn a_global_install_ignores_the_project_config() {
    let env = TempHome::new();
    let out = env.with_kit(&["init", "--target", "codex", "--global", "--yes"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    write(
        &env.project(),
        ".meowkit/config.yaml",
        "codexModels:\n  sonnet: from-project\n",
    );
    let out = env.with_kit(&["agents", "model", "list", "--global", "--json"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let rows = json(&out)[0]["agents"].as_array().unwrap().clone();
    assert_eq!(agent(&rows, "tester")["level"], "kit");
}

#[test]
fn upgrade_writes_a_configured_model_and_keeps_it() {
    let env = installed("codex");
    add_config(&env, "codexModels:\n  tester: gpt-7-test\n");
    let out = env.with_kit(&["upgrade", "--target", "codex"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let file = read(&env.project(), ".codex/agents/tester.toml");
    assert!(file.contains("model = \"gpt-7-test\""), "{file}");
    // A second upgrade with the same config leaves the configured model.
    let out = env.with_kit(&["upgrade", "--target", "codex"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let tester = agent(&rows(&env, "codex"), "tester").clone();
    assert_eq!(tester["status"], "in-sync");
    assert_eq!(tester["model_in_file"], "gpt-7-test");
}

#[test]
fn upgrade_to_a_changed_kit_keeps_the_configured_model_and_takes_the_new_prompt() {
    let env = installed("codex");
    add_config(&env, "codexModels:\n  tester: gpt-7-test\n");
    let kit = changed_kit(|root| {
        let path = root.join(".claude/agents/tester.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            text.replacen("You are the Tester", "You are the new Tester", 1),
        )
        .unwrap();
    });
    let out = with_kit_dir(&env, kit.path(), &["upgrade", "--target", "codex"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let file = read(&env.project(), ".codex/agents/tester.toml");
    assert!(file.contains("You are the new Tester"), "{file}");
    assert!(file.contains("model = \"gpt-7-test\""), "{file}");
}
