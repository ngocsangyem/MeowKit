//! `upgrade` over an agent file whose model line was edited by hand: the new
//! kit's prompt arrives and the hand model stays. Proven only against the
//! previous kit from the cache, so both kits are installed from archives.
mod support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::temp_home::TempHome;
use support::{code, copy_tree, read, text, write, zip_tree};

const PROMPT: &str = "You are the Tester";
const NEW_PROMPT: &str = "You are the new Tester";

/// This checkout's kit at `version`, with the tester prompt changed when `changed`.
fn kit_zip(scratch: &Path, version: &str, changed: bool) -> (PathBuf, String) {
    let dir = scratch.join(format!("kit-{version}"));
    copy_tree(&support::kit::kit().dir, &dir);
    let contract = dir.join(".claude/kit-contract.json");
    let mut doc: Value =
        serde_json::from_str(&std::fs::read_to_string(&contract).unwrap()).unwrap();
    doc["kitVersion"] = json!(version);
    std::fs::write(&contract, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
    if changed {
        let agent = dir.join(".claude/agents/tester.md");
        let text = std::fs::read_to_string(&agent).unwrap();
        std::fs::write(&agent, text.replacen(PROMPT, NEW_PROMPT, 1)).unwrap();
    }
    zip_tree(&dir, &scratch.join(format!("kit-{version}.zip")))
}

fn with_archive(env: &TempHome, zip: &(PathBuf, String), args: &[&str]) -> std::process::Output {
    let path = zip.0.to_string_lossy().into_owned();
    let mut all = args.to_vec();
    all.extend([
        "--kit-archive",
        &path,
        "--kit-sha256",
        &zip.1,
        "--allow-unverified-kit",
    ]);
    env.mewkit(&all)
}

struct Setup {
    env: TempHome,
    next: (PathBuf, String),
    path: &'static str,
    _scratch: tempfile::TempDir,
}

fn agent_file(target: &str) -> &'static str {
    match target {
        "codex" => ".codex/agents/tester.toml",
        "cursor" => ".cursor/agents/tester.md",
        _ => ".claude/agents/tester.md",
    }
}

/// `target` installed from the previous kit, the tester's model line set by
/// hand to `hand-model` (plus `extra` appended to the file).
fn setup(target: &str, extra: &str) -> Setup {
    let scratch = tempfile::tempdir().unwrap();
    let prev = kit_zip(scratch.path(), "9.0.0", false);
    let next = kit_zip(scratch.path(), "9.1.0", true);
    let env = TempHome::new();
    let out = with_archive(&env, &prev, &["init", "--target", target, "--yes"]);
    assert_eq!(code(&out), 0, "init: {}", text(&out));
    let path = agent_file(target);
    let file = read(&env.project(), path);
    let line = file
        .lines()
        .find(|l| l.starts_with("model:") || l.starts_with("model = "))
        .unwrap_or_else(|| panic!("no model line in {path}"))
        .to_owned();
    let hand = if target == "codex" {
        "model = \"hand-model\""
    } else {
        "model: hand-model"
    };
    write(
        &env.project(),
        path,
        &format!("{}{extra}", file.replacen(&line, hand, 1)),
    );
    Setup {
        env,
        next,
        path,
        _scratch: scratch,
    }
}

#[test]
fn upgrade_delivers_the_new_prompt_and_keeps_a_hand_edited_model() {
    for target in ["claude-code", "codex", "cursor"] {
        let s = setup(target, "");
        let out = with_archive(&s.env, &s.next, &["upgrade", "--target", target]);
        assert_eq!(code(&out), 0, "{target}: {}", text(&out));
        let file = read(&s.env.project(), s.path);
        assert!(file.contains(NEW_PROMPT), "{target}: {file}");
        assert!(file.contains("hand-model"), "{target}: {file}");
        assert!(
            text(&out).contains("model `hand-model` kept"),
            "{target}: {}",
            text(&out)
        );
    }
}

#[test]
fn a_file_edited_beyond_its_model_is_kept_whole() {
    let s = setup("codex", "\n# mine\n");
    let before = read(&s.env.project(), s.path);
    let out = with_archive(&s.env, &s.next, &["upgrade", "--target", "codex"]);
    assert_eq!(code(&out), 6, "{}", text(&out));
    assert_eq!(read(&s.env.project(), s.path), before);
}

#[test]
fn force_takes_the_kit_file_and_uninstall_keeps_a_hand_edited_one() {
    let s = setup("claude-code", "");
    let out = with_archive(
        &s.env,
        &s.next,
        &["upgrade", "--target", "claude-code", "--force", "--yes"],
    );
    assert_eq!(code(&out), 0, "{}", text(&out));
    let file = read(&s.env.project(), s.path);
    assert!(
        file.contains(NEW_PROMPT) && !file.contains("hand-model"),
        "{file}"
    );

    let s = setup("claude-code", "");
    let out = s
        .env
        .mewkit(&["uninstall", "--target", "claude-code", "--yes"]);
    assert!(code(&out) == 0 || code(&out) == 6, "{}", text(&out));
    assert!(
        s.env.project().join(s.path).is_file(),
        "uninstall removed a hand-edited agent file"
    );
}
