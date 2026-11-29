//! A hook-coverage cell that points at AGENTS.md holds only when the AGENTS.md
//! each runtime's install writes contains the text the cell relies on.
//!
//! AGENTS.md exists after every install, so its name proves nothing; the cell
//! names the text in `carries`. The kit's node test checks that text against
//! the kit source the block is merged from; this one installs each runtime and
//! reads the file the install wrote, so a runtime that rewrites, drops or never
//! writes the block fails here.
mod support;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use mewkit_adapters::contract::{OwnershipIndex, Scope};
use mewkit_adapters::hook_coverage;
use mewkit_adapters::registry::emitted;
use mewkit_core::ownership::Origin;
use serde_json::{Value, json};
use support::{install, kit};

/// Each emitted runtime's installed AGENTS.md, or `None` when it writes none.
fn installed_agents_md() -> &'static BTreeMap<String, Option<String>> {
    static AGENTS: OnceLock<BTreeMap<String, Option<String>>> = OnceLock::new();
    AGENTS.get_or_init(|| {
        let kit = kit();
        emitted()
            .into_iter()
            .map(|runtime| {
                let dir = tempfile::tempdir().unwrap();
                let scope = Scope::project(dir.path());
                let mut index = OwnershipIndex::new("0.0.0-test", "1", Origin::LocalDir);
                install(runtime, &kit, &scope, &mut index);
                let text = std::fs::read_to_string(dir.path().join("AGENTS.md")).ok();
                (runtime.name().to_owned(), text)
            })
            .collect()
    })
}

/// `(row, runtime, where, carries)` for every cell other than not-ported, from
/// both the safety rows (`row.<runtime>.where`) and the handler rows
/// (`row.where.<runtime>`).
fn cells(doc: &Value) -> Vec<(String, String, String, Value)> {
    let mut out = Vec::new();
    for (name, row) in doc["safety"].as_object().into_iter().flatten() {
        for (runtime, cell) in row.as_object().into_iter().flatten() {
            if cell["status"] == "not-ported" {
                continue;
            }
            if let Some(w) = cell["where"].as_str() {
                out.push((
                    name.clone(),
                    runtime.clone(),
                    w.to_owned(),
                    cell["carries"].clone(),
                ));
            }
        }
    }
    for (name, row) in doc["handlers"].as_object().into_iter().flatten() {
        for (runtime, w) in row["where"].as_object().into_iter().flatten() {
            if row[runtime] == "not-ported" {
                continue;
            }
            if let Some(w) = w.as_str() {
                out.push((
                    name.clone(),
                    runtime.clone(),
                    w.to_owned(),
                    row["carries"][runtime].clone(),
                ));
            }
        }
    }
    out
}

/// Why each AGENTS.md cell does not hold for the install it names.
fn problems(doc: &Value, agents: &BTreeMap<String, Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for (name, runtime, place, carries) in cells(doc) {
        if place.split_whitespace().next() != Some("AGENTS.md") {
            continue;
        }
        let Some(text) = carries.as_str().filter(|t| !t.trim().is_empty()) else {
            out.push(format!(
                "{name}.{runtime}: names AGENTS.md but no carries text"
            ));
            continue;
        };
        match agents.get(&runtime) {
            Some(Some(installed)) if installed.contains(text) => {}
            Some(Some(_)) => out.push(format!(
                "{name}.{runtime}: the installed AGENTS.md does not contain: {text}"
            )),
            _ => out.push(format!("{name}.{runtime}: the install writes no AGENTS.md")),
        }
    }
    out
}

#[test]
fn every_agents_md_cell_holds_in_the_file_its_runtime_installs() {
    let doc = hook_coverage::read(&support::repo()).expect("hook-coverage.json");
    let found = problems(&doc, installed_agents_md());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_cell_relying_on_text_the_install_lacks_fails() {
    let agents = installed_agents_md();
    let (runtime, installed) = agents
        .iter()
        .find_map(|(r, t)| t.as_ref().map(|t| (r.clone(), t.clone())))
        .expect("some runtime installs AGENTS.md");
    let heading = installed
        .lines()
        .find(|l| l.starts_with("## "))
        .expect("the installed block has a heading")
        .to_owned();
    let doc = |carries: Value| {
        json!({ "handlers": { "h": {
            runtime.as_str(): "equivalent",
            "where": { runtime.as_str(): "AGENTS.md (block written at install)" },
            "carries": { runtime.as_str(): carries }
        } } })
    };
    assert!(problems(&doc(json!(heading)), agents).is_empty());
    assert_eq!(
        problems(&doc(json!("Text no install writes")), agents),
        vec![format!(
            "h.{runtime}: the installed AGENTS.md does not contain: Text no install writes"
        )]
    );
    assert_eq!(
        problems(&doc(Value::Null), agents),
        vec![format!("h.{runtime}: names AGENTS.md but no carries text")]
    );
}

#[test]
fn a_cell_pointing_at_agents_md_on_a_runtime_that_writes_none_fails() {
    let mut agents = installed_agents_md().clone();
    agents.insert("codex".into(), None);
    let doc = json!({ "safety": { "s": { "codex": {
        "status": "equivalent", "where": "AGENTS.md", "carries": "anything"
    } } } });
    assert_eq!(
        problems(&doc, &agents),
        vec!["s.codex: the install writes no AGENTS.md".to_owned()]
    );
}
