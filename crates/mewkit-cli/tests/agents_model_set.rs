//! `mewkit agents model set|reset` end to end: the config edit, the agent
//! file it rewrites, the round trip, and the refusals.
mod support;

use support::temp_home::TempHome;
use support::{code, read, text, write};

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

fn config(env: &TempHome) -> String {
    std::fs::read_to_string(env.project().join(".meowkit/config.yaml")).unwrap_or_default()
}

#[test]
fn set_then_reset_leaves_the_config_and_the_agent_file_as_they_were() {
    let env = installed("claude-code");
    let p = env.project();
    let (before, agent) = (config(&env), read(&p, ".claude/agents/tester.md"));
    let out = env.with_kit(&[
        "agents",
        "model",
        "set",
        "tester",
        "--target",
        "claude-code",
        "--model",
        "opus",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        config(&env).ends_with("claudeCodeModels:\n  tester: opus\n"),
        "{}",
        config(&env)
    );
    assert!(has_line(
        &read(&p, ".claude/agents/tester.md"),
        "model: opus"
    ));
    assert!(text(&out).contains("committed file"), "{}", text(&out));
    let out = env.with_kit(&[
        "agents",
        "model",
        "reset",
        "tester",
        "--target",
        "claude-code",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(config(&env), before);
    assert_eq!(read(&p, ".claude/agents/tester.md"), agent);
    let out = env.with_kit(&[
        "agents",
        "model",
        "reset",
        "tester",
        "--target",
        "claude-code",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("nothing to reset"), "{}", text(&out));
}

#[test]
fn an_unusable_value_or_unknown_name_exits_2_and_changes_nothing() {
    let env = installed("codex");
    let before = read(&env.project(), ".codex/agents/tester.toml");
    for args in [
        ["tester", "--model", "sonnet"], // a tier name is not a Codex model id
        ["nobody", "--model", "gpt-7"],  // not a tier, not a kit agent
    ] {
        let mut all = vec!["agents", "model", "set"];
        all.extend(args);
        all.extend(["--target", "codex"]);
        let out = env.with_kit(&all);
        assert_eq!(code(&out), 2, "{}", text(&out));
    }
    assert_eq!(config(&env), "");
    assert_eq!(read(&env.project(), ".codex/agents/tester.toml"), before);
}

#[test]
fn a_user_key_under_a_project_key_is_written_and_named_as_outranked() {
    let env = installed("codex");
    write(
        &env.project(),
        ".meowkit/config.yaml",
        "codexModels:\n  tester: gpt-project\n",
    );
    let out = env.with_kit(&[
        "agents", "model", "set", "tester", "--target", "codex", "--model", "gpt-mine", "--scope",
        "user",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let user = std::fs::read_to_string(env.home().join(".meowkit/config.yaml")).unwrap();
    assert!(user.contains("  tester: gpt-mine\n"), "{user}");
    assert!(
        text(&out).contains("project config still decides tester"),
        "{}",
        text(&out)
    );
}

#[test]
fn a_tier_set_writes_every_agent_of_that_tier() {
    let env = installed("codex");
    let out = env.with_kit(&[
        "agents",
        "model",
        "set",
        "sonnet",
        "--target",
        "codex",
        "--model",
        "gpt-7-test",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(read(&env.project(), ".codex/agents/tester.toml").contains("model = \"gpt-7-test\""));
    let dry = env.with_kit(&[
        "agents",
        "model",
        "reset",
        "sonnet",
        "--target",
        "codex",
        "--dry-run",
    ]);
    assert_eq!(code(&dry), 0, "{}", text(&dry));
    assert!(config(&env).contains("sonnet: gpt-7-test"));
}

#[test]
fn adopt_records_a_hand_edited_model_and_the_file_reads_in_sync() {
    let env = installed("claude-code");
    let p = env.project();
    let file = read(&p, ".claude/agents/tester.md");
    write(
        &p,
        ".claude/agents/tester.md",
        &file.replacen("model: sonnet", "model: opus", 1),
    );
    let listed = env.with_kit(&["agents", "model", "list", "--target", "claude-code"]);
    assert!(
        text(&listed).contains("model adopt tester --target claude-code"),
        "{}",
        text(&listed)
    );
    let out = env.with_kit(&[
        "agents",
        "model",
        "adopt",
        "tester",
        "--target",
        "claude-code",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        config(&env).contains("claudeCodeModels:\n  tester: opus\n"),
        "{}",
        config(&env)
    );
    let out = env.with_kit(&[
        "agents",
        "model",
        "explain",
        "tester",
        "--target",
        "claude-code",
        "--json",
    ]);
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["status"], "in-sync");
    assert_eq!(doc["level"], "project-agent");
    // The index now records the adopted bytes: nothing is pending, no restamp left.
    let out = env.with_kit(&["agents", "model", "apply", "--target", "claude-code"]);
    assert!(text(&out).contains("nothing written"), "{}", text(&out));
    // A second adopt has nothing to record.
    let out = env.with_kit(&[
        "agents",
        "model",
        "adopt",
        "tester",
        "--target",
        "claude-code",
    ]);
    assert_eq!(code(&out), 2, "{}", text(&out));
}

#[test]
fn a_retry_with_yes_writes_the_files_a_stopped_apply_left() {
    let env = installed("claude-code");
    let p = env.project();
    let file = read(&p, ".claude/agents/tester.md");
    write(
        &p,
        ".claude/agents/tester.md",
        &file.replacen("model: sonnet", "model: haiku", 1),
    );
    let set = [
        "agents",
        "model",
        "set",
        "sonnet",
        "--target",
        "claude-code",
        "--model",
        "opus",
    ];
    let out = env.with_kit(&set);
    assert_eq!(
        code(&out),
        1,
        "an edited-model file needs --yes: {}",
        text(&out)
    );
    assert!(
        config(&env).contains("  sonnet: opus\n"),
        "{}",
        config(&env)
    );
    let mut retry = set.to_vec();
    retry.push("--yes");
    let out = env.with_kit(&retry);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("already opus"), "{}", text(&out));
    assert!(has_line(
        &read(&p, ".claude/agents/tester.md"),
        "model: opus"
    ));
    assert!(has_line(
        &read(&p, ".claude/agents/researcher.md"),
        "model: opus"
    ));
}

const USER_SET: [&str; 9] = [
    "agents", "model", "set", "tester", "--target", "codex", "--model", "gpt-mine", "--scope",
];

#[cfg(unix)]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn a_project_config_keeps_its_mode_and_a_new_user_dir_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let env = installed("codex");
    let project = env.project().join(".meowkit/config.yaml");
    write(&env.project(), ".meowkit/config.yaml", "# mine\n");
    std::fs::set_permissions(&project, std::fs::Permissions::from_mode(0o640)).unwrap();
    let mut args = USER_SET.to_vec();
    args.push("project");
    let out = env.with_kit(&args);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        config(&env).contains("tester: gpt-mine"),
        "{}",
        config(&env)
    );
    assert_eq!(mode(&project), 0o640);

    let dir = env.home().join(".meowkit");
    assert!(
        !dir.exists(),
        "the test needs a home with no ~/.meowkit yet"
    );
    let mut args = USER_SET.to_vec();
    args.push("user");
    let out = env.with_kit(&args);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&dir.join("config.yaml")), 0o600);
}

#[cfg(unix)]
#[test]
fn a_symlinked_user_config_is_written_through_to_its_target() {
    let env = installed("codex");
    let dotfiles = env.home().join("dotfiles");
    std::fs::create_dir_all(&dotfiles).unwrap();
    std::fs::write(dotfiles.join("meowkit.yaml"), "# managed\n").unwrap();
    std::fs::create_dir_all(env.home().join(".meowkit")).unwrap();
    let link = env.home().join(".meowkit/config.yaml");
    std::os::unix::fs::symlink("../dotfiles/meowkit.yaml", &link).unwrap();
    let mut args = USER_SET.to_vec();
    args.push("user");
    let out = env.with_kit(&args);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let target = std::fs::read_to_string(dotfiles.join("meowkit.yaml")).unwrap();
    assert!(target.starts_with("# managed\n"), "{target}");
    assert!(target.contains("  tester: gpt-mine\n"), "{target}");
}

#[test]
fn a_user_config_write_waits_for_the_lock_beside_that_config() {
    let env = installed("codex");
    let lock = env.home().join(".meowkit/config.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let held = mewkit_core::lock::ScopeLock::acquire(&lock).unwrap();
    let mut args = USER_SET.to_vec();
    args.push("user");
    let out = env.with_kit(&args);
    assert_eq!(code(&out), 1, "{}", text(&out));
    assert!(
        text(&out).contains("another mewkit run holds"),
        "{}",
        text(&out)
    );
    assert!(!env.home().join(".meowkit/config.yaml").exists());
    drop(held);
    let out = env.with_kit(&args);
    assert_eq!(code(&out), 0, "{}", text(&out));
}
