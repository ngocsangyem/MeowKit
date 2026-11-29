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
