//! Text an emitter installs names a file under the runtime's own folders, or
//! climbs to one with a relative path, only when the install puts that file
//! there, against this checkout's own kit.
//!
//! References known to be broken today are listed one by one in
//! `fixtures/dangling-references-baseline.json`, each with where it was seen,
//! what it costs and how a fix is proven. The list must match exactly: a new
//! broken reference fails, and so does a listed one that no longer breaks, so
//! it leaves the list when it is fixed and fails again if it ever comes back.
mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use mewkit_adapters::contract::{OwnershipIndex, Plan, Scope};
use mewkit_adapters::registry::{emitted, emitter};
use mewkit_core::ownership::Origin;
use serde_json::{Value, json};
use support::{install, kit, request, written};

const BASELINE: &str = "crates/mewkit-adapters/tests/fixtures/dangling-references-baseline.json";

/// `(runtime, file, reference)` for one dangling-reference notice.
type Key = (String, String, String);

fn key_of(runtime: &str, notice: &str) -> Option<Key> {
    let rest = notice.strip_prefix("dangling reference `")?;
    let (reference, rest) = rest.split_once("` at ")?;
    let (file, _line) = rest.rsplit_once(':')?;
    Some((runtime.into(), file.into(), reference.into()))
}

fn baseline() -> (Value, BTreeMap<Key, Value>) {
    let doc: Value =
        serde_json::from_slice(&std::fs::read(support::repo().join(BASELINE)).unwrap()).unwrap();
    let mut entries = BTreeMap::new();
    for group in doc["groups"].as_array().unwrap() {
        for e in group["entries"].as_array().unwrap() {
            let key = (
                e["runtime"].as_str().unwrap().to_owned(),
                e["file"].as_str().unwrap().to_owned(),
                e["reference"].as_str().unwrap().to_owned(),
            );
            let mut e = e.clone();
            e["group"] = group["id"].clone();
            e["kind"] = group["kind"].clone();
            assert!(
                entries.insert(key.clone(), e).is_none(),
                "listed twice: {key:?}"
            );
        }
    }
    (doc, entries)
}

/// Where a reference lands: from the file's folder, or for Markdown inside a
/// skill also from the skill's folder.
fn landings(file: &str, reference: &str) -> Vec<String> {
    let mut folder: Vec<&str> = file.split('/').collect();
    folder.pop();
    let mut bases = vec![folder.clone()];
    if file.ends_with(".md")
        && let Some(i) = folder.iter().position(|p| *p == "skills")
        && i + 2 < folder.len()
    {
        bases.push(folder[..i + 2].to_vec());
    }
    bases
        .into_iter()
        .filter_map(|mut parts| {
            for s in reference.split('/') {
                match s {
                    "" | "." => {}
                    ".." => {
                        parts.pop()?;
                    }
                    s => parts.push(s),
                }
            }
            Some(parts.join("/"))
        })
        .collect()
}

/// For a link to an agent brief, the brief this plan installs for that agent
/// somewhere else, if any.
fn brief_elsewhere(plan: &Plan, reference: &str) -> Value {
    let Some(name) = reference
        .rsplit('/')
        .next()
        .and_then(|f| f.strip_suffix(".md"))
        .filter(|_| reference.contains("agents/"))
    else {
        return Value::Null;
    };
    written(plan)
        .into_keys()
        .find(|p| {
            !p.contains("/skills/")
                && p.rsplit_once('/').is_some_and(|(dir, f)| {
                    dir.ends_with("agents") && f.split_once('.').is_some_and(|(n, _)| n == name)
                })
        })
        .map_or(Value::Null, |p| json!(p))
}

#[test]
fn no_installed_text_names_a_path_the_install_lacks_beyond_the_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let scope = Scope::project(dir.path());
    let kit = kit();
    let (_, listed) = baseline();
    let mut found: BTreeMap<Key, Value> = BTreeMap::new();
    for runtime in emitted() {
        let plan = emitter(runtime)
            .unwrap()
            .prepare(&request(&kit, &scope, &[], &[]))
            .unwrap();
        for notice in &plan.notices {
            if let Some(key) = key_of(runtime.name(), notice) {
                found.insert(key.clone(), brief_elsewhere(&plan, &key.2));
            }
        }
    }
    let new: Vec<_> = found.keys().filter(|k| !listed.contains_key(*k)).collect();
    let fixed: Vec<_> = listed.keys().filter(|k| !found.contains_key(*k)).collect();
    let printed = |keys: &[&Key]| {
        keys.iter()
            .map(|(r, f, x)| {
                json!({"runtime": r, "file": f, "reference": x, "brief": found.get(&(r.clone(), f.clone(), x.clone()))})
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        new.is_empty(),
        "new broken references: reword the source so it holds on every runtime, or map the path in projection:\n{}",
        printed(&new)
    );
    assert!(
        fixed.is_empty(),
        "these listed references resolve now: remove them from {BASELINE}, so a new break fails:\n{fixed:?}"
    );
    // Where the brief an agent link means actually lives, as recorded.
    for (key, brief) in &found {
        assert_eq!(
            &listed[key]["brief"], brief,
            "{key:?}: the installed brief moved; update the entry"
        );
        let kind = listed[key]["kind"].as_str().unwrap();
        if kind == "agent-brief-elsewhere" {
            assert!(
                !brief.is_null(),
                "{key:?}: no brief installed anywhere; list it as no-target"
            );
        }
        if kind == "no-target" {
            assert!(
                brief.is_null(),
                "{key:?}: a brief is installed elsewhere; list it as agent-brief-elsewhere"
            );
        }
    }
}

#[test]
fn the_baseline_records_what_a_combined_install_leaves_broken() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let scope = Scope::project(root);
    let kit = kit();
    for runtime in emitted() {
        install(
            runtime,
            &kit,
            &scope,
            &mut OwnershipIndex::new("0.0.0-test", "1", Origin::LocalDir),
        );
    }
    let (_, listed) = baseline();
    let exists = |rel: &str| Path::new(root).join(rel).exists();
    let mut wrong = Vec::new();
    for ((runtime, file, reference), entry) in &listed {
        if !exists(file) {
            wrong.push(format!("{runtime}: {file} is not in the combined install"));
            continue;
        }
        let state = if landings(file, reference).iter().any(|p| exists(p)) {
            "resolves"
        } else {
            "missing"
        };
        if entry["combined"] != state {
            wrong.push(format!(
                "{runtime}: {reference} at {file} is {state} in a combined install, listed {}",
                entry["combined"]
            ));
        }
    }
    let wrong: BTreeSet<_> = wrong.into_iter().collect();
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn every_baseline_group_says_what_it_costs_and_how_a_fix_is_proven() {
    let (doc, _) = baseline();
    for group in doc["groups"].as_array().unwrap() {
        for field in ["id", "kind", "impact", "fix_test"] {
            assert!(
                group[field].as_str().is_some_and(|s| !s.trim().is_empty()),
                "group {} lacks {field}",
                group["id"]
            );
        }
        assert!(
            [
                "agent-brief-elsewhere",
                "no-target",
                "example-text",
                "helper-not-shipped"
            ]
            .contains(&group["kind"].as_str().unwrap()),
            "group {} has an unknown kind",
            group["id"]
        );
        assert_eq!(
            group["count"].as_u64(),
            Some(group["entries"].as_array().unwrap().len() as u64),
            "group {} count",
            group["id"]
        );
    }
}
