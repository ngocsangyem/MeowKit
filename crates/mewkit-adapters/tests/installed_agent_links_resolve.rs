//! A skill that names its agent brief names the brief its own runtime installs.
//!
//! The authored text says `.claude/agents/<name>.md`; projection rewrites it to
//! the runtime's agent file (`.codex/agents/<name>.toml`,
//! `.grok/meowkit/agents/<name>.md`, `.agents/meowkit/agents/<name>.md`, ...).
//! Each runtime is installed alone and then all of them together, against this
//! checkout's own kit, and every such link in an installed skill must land on
//! a file the install wrote. Runtimes that load no agents of their own (Pi,
//! Grok) still install the brief a skill reads at that path.
mod support;

use std::path::Path;

use mewkit_adapters::contract::{OwnershipIndex, Scope};
use mewkit_adapters::registry::emitted;
use mewkit_core::ownership::Origin;
use support::{install, kit};

/// Backtick-quoted agent file paths in `text`: `` `<folder>/agents/<name>.<ext>` ``.
fn agent_links(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|t| {
            let file = t.rsplit('/').next().unwrap_or("");
            t.contains("/agents/")
                && !t.contains([' ', '*', '<', '{', '$'])
                && (file.ends_with(".md") || file.ends_with(".toml"))
        })
        .map(str::to_owned)
        .collect()
}

/// The links of every installed `SKILL.md` under `root`, with the file that holds each.
fn skill_links(root: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.file_name().is_some_and(|n| n == "SKILL.md") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    for skills in [".claude", ".cursor", ".grok", ".agents"] {
        walk(&root.join(skills), &mut files);
    }
    files
        .iter()
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            let rel = f.strip_prefix(root).unwrap().display().to_string();
            agent_links(&text)
                .into_iter()
                .map(move |l| (rel.clone(), l))
        })
        .collect()
}

/// Links that name a file `root` does not hold.
fn missing(root: &Path, links: &[(String, String)]) -> Vec<String> {
    links
        .iter()
        .filter(|(_, l)| !root.join(l).is_file())
        .map(|(f, l)| format!("{f}: {l}"))
        .collect()
}

/// Every forked leaf skill, `evaluate`, `rubric` and `sprint-contract` link at
/// least one agent, so a runtime that links fewer has lost the text, not the files.
const LEAST_LINKS: usize = 26;

#[test]
fn each_runtime_alone_installs_the_agent_file_its_skills_link() {
    let kit = kit();
    for runtime in emitted() {
        let dir = tempfile::tempdir().unwrap();
        let scope = Scope::project(dir.path());
        install(
            runtime,
            &kit,
            &scope,
            &mut OwnershipIndex::new("0.0.0-test", "1", Origin::LocalDir),
        );
        let links = skill_links(dir.path());
        assert!(
            links.len() >= LEAST_LINKS,
            "{}: only {} agent links in installed skills",
            runtime.name(),
            links.len()
        );
        assert_eq!(
            missing(dir.path(), &links),
            Vec::<String>::new(),
            "{}: skill links to an agent file the install lacks",
            runtime.name()
        );
    }
}

#[test]
fn every_runtime_together_installs_every_agent_file_the_shared_skills_link() {
    let kit = kit();
    let dir = tempfile::tempdir().unwrap();
    let scope = Scope::project(dir.path());
    let mut index = OwnershipIndex::new("0.0.0-test", "1", Origin::LocalDir);
    for runtime in emitted() {
        install(runtime, &kit, &scope, &mut index);
    }
    let links = skill_links(dir.path());
    assert!(links.len() >= LEAST_LINKS * 2, "{} links", links.len());
    assert_eq!(missing(dir.path(), &links), Vec::<String>::new());
}

#[test]
fn a_link_to_an_agent_the_install_lacks_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codex/agents")).unwrap();
    std::fs::write(dir.path().join(".codex/agents/jira-issue.toml"), "").unwrap();
    let text = "- Agent: `.codex/agents/jira-issue.toml`\n- Agent: `.codex/agents/jira-nobody.toml`\n\
                | `.claude/agents/<name>.md` | a placeholder, not a link |";
    let links: Vec<_> = agent_links(text)
        .into_iter()
        .map(|l| ("f".into(), l))
        .collect();
    assert_eq!(links.len(), 2);
    assert_eq!(
        missing(dir.path(), &links),
        ["f: .codex/agents/jira-nobody.toml"]
    );
}
