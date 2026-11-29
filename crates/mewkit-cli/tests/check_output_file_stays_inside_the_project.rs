//! The development rule tells the agent to write a reported check's output to a
//! file in `.meowkit/tmp/`, so the write stays inside the project root (injection
//! Rule 6) and never shows up as a change to commit. A fresh install must name that
//! location in the rule and must keep the folder out of `git status`.
mod support;

use std::process::Command;

use support::temp_home::TempHome;
use support::{code, read, text, write};

const LOCATION: &str = "`.meowkit/tmp/`";

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn a_fresh_install_names_the_location_and_git_ignores_it() {
    let env = TempHome::new();
    let project = env.project();
    git(&project, &["init", "-q"]);
    let out = env.with_kit(&["init", "--target", "claude-code"]);
    assert_eq!(code(&out), 0, "init: {}", text(&out));

    let rule = read(&project, ".claude/rules/development-rules.md");
    assert!(
        rule.lines()
            .any(|l| l.contains(LOCATION) && l.contains("exit status")),
        "the check-output rule names {LOCATION}"
    );
    assert!(
        !rule.contains("outside the repo"),
        "no text sends the write outside the project"
    );
    let boundary = read(&project, ".claude/rules/injection-rules.md");
    assert!(boundary.contains("BLOCK writes outside the project root"));

    write(
        &project,
        ".meowkit/tmp/check-output.log",
        "error: 1 failed\n",
    );
    let status = git(
        &project,
        &["status", "--porcelain", "--untracked-files=all"],
    );
    assert!(
        !status.contains(".meowkit/tmp"),
        "the check output is ignored by git: {status}"
    );
    assert!(
        git(&project, &["check-ignore", ".meowkit/tmp/check-output.log"])
            .contains("check-output.log"),
        "git names the file as ignored"
    );
}
