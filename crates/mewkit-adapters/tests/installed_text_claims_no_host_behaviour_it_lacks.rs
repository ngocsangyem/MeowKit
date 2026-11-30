//! Text every runtime installs must not claim a host behaviour only some
//! runtimes have: a tool limit that is structural, or a host that injects a
//! skill into a forked agent. Claude Code projects both; the other runtimes
//! drop the frontmatter that asks for the fork, and Grok and Pi read an agent
//! as a brief with no tool list behind it.
mod support;

use mewkit_adapters::contract::Scope;
use mewkit_adapters::registry::{emitted, emitter};
use support::{kit, request, written};

const UNCONDITIONAL: &[&str] = &[
    "structural, not a promise",
    "host runtime injects this content",
];

#[test]
fn no_runtime_installs_an_unconditional_tool_limit_or_fork_claim() {
    let dir = tempfile::tempdir().unwrap();
    let scope = Scope::project(dir.path());
    let kit = kit();
    let mut found = Vec::new();
    for runtime in emitted() {
        let plan = emitter(runtime)
            .unwrap()
            .prepare(&request(&kit, &scope, &[], &[]))
            .unwrap();
        for (path, bytes) in written(&plan) {
            let text = String::from_utf8_lossy(bytes);
            for claim in UNCONDITIONAL.iter().filter(|c| text.contains(**c)) {
                found.push(format!("{}: {path}: {claim}", runtime.name()));
            }
        }
    }
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn skill_scoped_guards_explain_runtime_limits_in_every_install() {
    let dir = tempfile::tempdir().unwrap();
    let scope = Scope::project(dir.path());
    let kit = kit();
    assert_eq!(emitted().len(), 7);
    for runtime in emitted() {
        let plan = emitter(runtime)
            .unwrap()
            .prepare(&request(&kit, &scope, &[], &[]))
            .unwrap();
        let files = written(&plan);
        for skill in ["careful", "freeze", "investigate"] {
            let matches: Vec<_> = files
                .iter()
                .filter(|(path, _)| {
                    path.ends_with(&format!("/{skill}/SKILL.md"))
                        || path.ends_with(&format!("/mk-{skill}/SKILL.md"))
                })
                .collect();
            assert_eq!(matches.len(), 1, "{}: {skill}", runtime.name());
            let text = String::from_utf8_lossy(matches[0].1);
            let frontmatter = text.split("\n---\n").next().unwrap();
            assert_eq!(
                frontmatter.contains("\nhooks:"),
                runtime.name() == "claude-code",
                "{}: {skill} hook registration",
                runtime.name()
            );
            for required in [
                "Claude Code",
                "Codex, Cursor, Grok, Pi, OMP and Antigravity",
                "enforcement is required and cannot be confirmed",
            ] {
                assert!(
                    text.contains(required),
                    "{}: {skill} lacks {required}",
                    runtime.name()
                );
            }
            assert!(
                text.contains("not register") || text.contains("not registered"),
                "{}: {skill} must identify missing hook registration",
                runtime.name()
            );
        }
    }
}
