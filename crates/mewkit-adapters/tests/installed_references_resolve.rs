//! Text an emitter installs names a file under the runtime's own folders, or
//! climbs to one with a relative path, only when the install puts that file
//! there, against this checkout's own kit.
//!
//! References known to be broken today are listed one by one in
//! `fixtures/dangling-references-baseline.json`, each with where it was seen,
//! what it costs and how a fix is proven. The list must match exactly: a new
//! broken reference fails, and so does a listed one that no longer breaks, so
//! it leaves the list when it is fixed and fails again if it ever comes back.
//! An entry stands for one occurrence in its file unless it says
//! `occurrences`, so a second copy of a listed reference also fails.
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

/// How many times an entry says its reference occurs in its file.
fn occurrences(entry: &Value) -> usize {
    entry["occurrences"].as_u64().map_or(1, |n| n as usize)
}

/// Keys found but not listed, keys listed but not found, and keys whose count
/// differs from the listed occurrences, as `(key, found, listed)`.
type Drift<'a> = (Vec<&'a Key>, Vec<&'a Key>, Vec<(&'a Key, usize, usize)>);

fn compare<'a, T>(
    found: &'a BTreeMap<Key, (T, usize)>,
    listed: &'a BTreeMap<Key, Value>,
) -> Drift<'a> {
    let new = found.keys().filter(|k| !listed.contains_key(*k)).collect();
    let fixed = listed.keys().filter(|k| !found.contains_key(*k)).collect();
    let recounted = found
        .iter()
        .filter_map(|(k, (_, n))| {
            let want = occurrences(listed.get(k)?);
            (*n != want).then_some((k, *n, want))
        })
        .collect();
    (new, fixed, recounted)
}

/// Where a reference lands: from the file's folder, or for Markdown inside a
/// skill (`.md`, or Cursor's `.mdc`) also from the skill's folder, the same two
/// readings the emitters' own check gives a climbing path.
fn landings(file: &str, reference: &str) -> Vec<String> {
    let mut folder: Vec<&str> = file.split('/').collect();
    folder.pop();
    let mut bases = vec![folder.clone()];
    if (file.ends_with(".md") || file.ends_with(".mdc"))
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
    let mut found: BTreeMap<Key, (Value, usize)> = BTreeMap::new();
    for runtime in emitted() {
        let plan = emitter(runtime)
            .unwrap()
            .prepare(&request(&kit, &scope, &[], &[]))
            .unwrap();
        for notice in &plan.notices {
            if let Some(key) = key_of(runtime.name(), notice) {
                let brief = brief_elsewhere(&plan, &key.2);
                found.entry(key).or_insert((brief, 0)).1 += 1;
            }
        }
    }
    let (new, fixed, recounted) = compare(&found, &listed);
    let printed = |keys: &[&Key]| {
        keys.iter()
            .map(|(r, f, x)| {
                json!({"runtime": r, "file": f, "reference": x, "brief": found.get(&(r.clone(), f.clone(), x.clone())).map(|(b, _)| b)})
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
    assert!(
        recounted.is_empty(),
        "these listed references occur a different number of times than listed (key, found, listed); \
         fix the new copy, or set `occurrences` on the entry:\n{recounted:?}"
    );
    // Where the brief an agent link means actually lives, as recorded.
    for (key, (brief, _)) in &found {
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

#[test]
fn a_second_copy_of_a_listed_reference_in_the_same_file_is_reported() {
    let key: Key = ("codex".into(), "a/SKILL.md".into(), "../x.md".into());
    let listed = BTreeMap::from([(key.clone(), json!({}))]);
    let once = BTreeMap::from([(key.clone(), ((), 1))]);
    let twice = BTreeMap::from([(key.clone(), ((), 2))]);
    assert!(compare(&once, &listed).2.is_empty());
    assert_eq!(compare(&twice, &listed).2, vec![(&key, 2, 1)]);
    let listed_twice = BTreeMap::from([(key.clone(), json!({"occurrences": 2}))]);
    assert!(compare(&twice, &listed_twice).2.is_empty());
}

#[test]
fn a_path_in_cursor_markdown_in_a_skill_also_lands_from_the_skill_folder() {
    let wanted = ".cursor/skills/mk-x/scripts/s.sh".to_owned();
    for file in [
        ".cursor/skills/mk-x/references/r.mdc",
        ".cursor/skills/mk-x/references/r.md",
    ] {
        assert!(landings(file, "scripts/s.sh").contains(&wanted), "{file}");
    }
    assert_eq!(
        landings(".cursor/skills/mk-x/references/a.sh", "scripts/s.sh"),
        vec![".cursor/skills/mk-x/references/scripts/s.sh".to_owned()]
    );
}
