//! A configured agent model changes the model field of the agent files it
//! names, on every runtime that has one, and no other byte.
mod support;

use std::collections::BTreeMap;

use mewkit_adapters::agent_models::{AgentModel, AgentModels};
use mewkit_adapters::antigravity::Antigravity;
use mewkit_adapters::claude_code::ClaudeCode;
use mewkit_adapters::codex::Codex;
use mewkit_adapters::cursor::Cursor;
use mewkit_adapters::omp::Omp;
use mewkit_adapters::{EmitRequest, Emitter, Scope};
use support::{kit, request, written};

/// Whether `text` has `line` as a whole line, whatever its line endings.
fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

/// Each runtime's planned files, without and with `models`.
fn both(
    emitter: &dyn Emitter,
    models: &AgentModels,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let kit = kit();
    let dir = tempfile::tempdir().unwrap();
    let scope = Scope::project(dir.path());
    let plain = emitter.prepare(&request(&kit, &scope, &[], &[])).unwrap();
    let req = EmitRequest {
        agent_models: models,
        ..request(&kit, &scope, &[], &[])
    };
    let configured = emitter.prepare(&req).unwrap();
    let text = |plan| {
        written(plan)
            .into_iter()
            .map(|(p, b)| (p.to_owned(), String::from_utf8_lossy(b).into_owned()))
            .collect()
    };
    (text(&plain), text(&configured))
}

fn one(agent: &str, model: AgentModel) -> AgentModels {
    BTreeMap::from([(agent.to_owned(), model)])
}

/// `text` without its model line (and Codex's effort line, which `inherit`
/// drops with it).
fn without_model(text: &str) -> String {
    text.lines()
        .filter(|l| {
            !l.starts_with("model:")
                && !l.starts_with("model =")
                && !l.starts_with("model_reasoning_effort")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Only `path` differs, only in its model line; returns that file's new text.
fn only_model_changed(
    plain: &BTreeMap<String, String>,
    configured: &BTreeMap<String, String>,
    path: &str,
) -> String {
    assert_eq!(
        plain.keys().collect::<Vec<_>>(),
        configured.keys().collect::<Vec<_>>()
    );
    let changed: Vec<_> = plain
        .iter()
        .filter(|(p, b)| configured[*p] != **b)
        .map(|(p, _)| p.as_str())
        .collect();
    assert_eq!(changed, [path]);
    assert_eq!(
        without_model(&plain[path]),
        without_model(&configured[path])
    );
    configured[path].clone()
}

fn pin(id: &str) -> AgentModel {
    AgentModel::Pin(id.to_owned())
}

#[test]
fn claude_code_replaces_the_frontmatter_model() {
    let (plain, conf) = both(&ClaudeCode, &one("tester", pin("claude-opus-5-5")));
    let file = only_model_changed(&plain, &conf, ".claude/agents/tester.md");
    assert!(has_line(&file, "model: claude-opus-5-5"));
    let (_, conf) = both(&ClaudeCode, &one("tester", AgentModel::Inherit));
    assert!(has_line(
        &conf[".claude/agents/tester.md"],
        "model: inherit"
    ));
}

#[test]
fn codex_replaces_the_model_and_inherit_drops_model_and_effort() {
    let path = ".codex/agents/tester.toml";
    let (plain, conf) = both(&Codex, &one("tester", pin("gpt-6-astra")));
    let file = only_model_changed(&plain, &conf, path);
    assert!(has_line(&file, "model = \"gpt-6-astra\""));
    let (plain, conf) = both(&Codex, &one("tester", AgentModel::Inherit));
    let file = only_model_changed(&plain, &conf, path);
    assert!(!file.contains("\nmodel"), "{file}");
}

#[test]
fn cursor_replaces_the_model_and_inherit_writes_inherit() {
    let path = ".cursor/agents/tester.md";
    let (plain, conf) = both(&Cursor, &one("tester", pin("claude-opus-5[effort=high]")));
    let file = only_model_changed(&plain, &conf, path);
    assert!(has_line(&file, "model: claude-opus-5[effort=high]"));
    let (_, conf) = both(&Cursor, &one("tester", AgentModel::Inherit));
    assert!(has_line(&conf[path], "model: inherit"));
}

#[test]
fn omp_adds_a_model_line_and_inherit_adds_none() {
    let path = ".omp/agents/tester.md";
    let (plain, conf) = both(&Omp, &one("tester", pin("@smol")));
    let file = only_model_changed(&plain, &conf, path);
    assert!(has_line(&file, "model: \"@smol\""));
    let (plain, conf) = both(&Omp, &one("tester", AgentModel::Inherit));
    assert_eq!(plain, conf);
}

#[test]
fn antigravity_replaces_its_model() {
    let path = ".agents/agents/tester.md";
    let (plain, conf) = both(&Antigravity, &one("tester", pin("pro")));
    let file = only_model_changed(&plain, &conf, path);
    assert!(has_line(&file, "model: pro"));
}

#[test]
fn an_agent_the_kit_does_not_ship_changes_nothing() {
    let (plain, conf) = both(&Codex, &one("no-such-agent", pin("gpt-6-astra")));
    assert_eq!(plain, conf);
}
