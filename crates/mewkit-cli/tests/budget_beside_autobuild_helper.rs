//! `mewkit budget` keeps reading the session history while the autobuild
//! budget helper runs in the same project. The helper keeps its own ledger
//! beside the run, so the history file stays the array the session-end handler
//! writes; a log an older helper appended to is still read, its helper lines
//! skipped.
//!
//! Runs the canonical helper with bash and the handler with node; without
//! either the first test says so and returns.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn mewkit_budget(project: &Path, home: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mewkit"))
        .arg("budget")
        .current_dir(project)
        .env("HOME", home)
        .env_remove("HOOK_SESSION_ID")
        .output()
        .unwrap()
}

fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p");
    let home = dir.path().join("home");
    std::fs::create_dir_all(root.join(".meowkit/state/ownership")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    (dir, root, home)
}

#[test]
fn helper_calls_leave_the_session_history_readable() {
    let present = |t: &str| {
        Command::new(t)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !(present("bash") && present("node")) {
        eprintln!("skipped: bash and node are needed to run the helper and the handler");
        return;
    }
    let (_dir, root, home) = project();
    let helper = repo().join(".claude/skills/autobuild/scripts/budget-tracker.sh");
    let run = |args: &[&str]| {
        let out = Command::new("bash")
            .arg(&helper)
            .args(args)
            .current_dir(&root)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &home)
            .env("MEOWKIT_RUN_ID", "r1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init"]);
    run(&["add", "2", "s1"]);
    std::fs::write(
        root.join(".meowkit/state/budget-state.json"),
        r#"{"estimated_cost_usd": 0.5, "estimated_input_tokens": 10, "estimated_output_tokens": 5}"#,
    )
    .unwrap();
    let handler = repo().join(".claude/hooks/handlers/post-session.cjs");
    let script = format!(
        "require({:?})({{ root: {:?}, session_id: 'sess-1' }}, {{}})",
        handler.display().to_string(),
        root.display().to_string()
    );
    let out = Command::new("node")
        .args(["-e", &script])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    run(&["add", "1", "s2"]);

    let log = std::fs::read_to_string(root.join(".meowkit/telemetry/cost-log.json")).unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&log).expect("the history is one JSON document");
    assert_eq!(parsed.as_array().map(Vec::len), Some(1), "{log}");
    let out = mewkit_budget(&root, &home);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Total estimated tokens"));
}

#[test]
fn a_history_an_older_helper_appended_to_is_still_read() {
    let (_dir, root, home) = project();
    std::fs::create_dir_all(root.join(".meowkit/telemetry")).unwrap();
    std::fs::write(
        root.join(".meowkit/telemetry/cost-log.json"),
        "[{\"date\": \"2026-11-28 10:00\", \"session_id\": \"s1\", \"model\": \"m\", \"cost_usd\": 0.5, \"tokens_in\": 10, \"tokens_out\": 5}]\n\
         {\"run_id\": \"current\", \"step\": \"s1\", \"usd\": 2.00, \"ts\": \"2026-11-28T10:05:00Z\"}\n",
    )
    .unwrap();
    let out = mewkit_budget(&root, &home);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Total estimated tokens"));

    std::fs::write(
        root.join(".meowkit/telemetry/cost-log.json"),
        "{\"runs\": {}}\n{\"run_id\": \"current\", \"step\": \"s1\", \"usd\": 2.00, \"ts\": \"t\"}\n",
    )
    .unwrap();
    let out = mewkit_budget(&root, &home);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("No cost entries recorded yet."));
}
