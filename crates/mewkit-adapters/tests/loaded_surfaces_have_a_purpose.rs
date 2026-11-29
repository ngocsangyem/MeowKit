//! Each passage an install puts in front of a model has a reviewed purpose,
//! the identifiers an agent needs to act stay where they are, and the product
//! name appears only inside such an identifier or with a recorded reason. On
//! every runtime, installed alone and all together.
//!
//! This reads the files an install writes. It is an artifact check: which of
//! them a host actually loads, and when, is a separate capture per host.
mod loaded_surfaces;
mod support;

use std::collections::{BTreeMap, BTreeSet};

use loaded_surfaces::check::{
    self, check_names, check_protected, check_purposes, parse_manifest, parse_protected,
    parse_reasons, stale_rows,
};
use loaded_surfaces::collect::{self, Load, Passage, kit_block, passages};
use loaded_surfaces::{Installed, LABEL, MANIFEST, PROTECTED, REASONS, install};
use mewkit_adapters::registry::emitted;
use support::kit;

fn report(failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{LABEL}: {} failure(s)\n{}\n\n{}",
        failures.len(),
        failures.join("\n"),
        HOW_TO_FIX
    );
}

/// What a failure needs to be fixed, shown under every report.
const HOW_TO_FIX: &str = "How to fix (files in crates/mewkit-adapters/tests/loaded_surfaces):
  purpose-manifest.tsv  one tab-separated row per passage: kind, key, tag, hash[,hash], reason.
    A new or edited passage fails until a row carries its current hash; when a passage
    was edited, replace its old hash with the new one: a hash no install produces any
    more fails as a stale row. Tags: task, safety, evidence, diagnostic, mechanics,
    self-description (needs a reason), promotion (never allowed: remove the passage).
  protected-identifiers.tsv  identifier, then the home surfaces that must keep it.
  name-reasons.tsv  surface, a snippet of the line, the reason the product name stays.";
/// The purpose, identifier and name rules over one runtime's loaded files.
fn check_install(
    one: &Installed,
    seen: &mut BTreeSet<String>,
    homes: &mut BTreeSet<String>,
    reasons_used: &mut BTreeSet<String>,
) -> Vec<String> {
    let (rows, protected, reasons) = (
        parse_manifest(MANIFEST),
        parse_protected(PROTECTED),
        parse_reasons(REASONS),
    );
    let name = one.runtime.name();
    let found = passages(&one.texts);
    let full: Vec<(String, String)> = one.texts.clone().into_iter().collect();
    let mut out = check_purposes(&found, &rows, seen);
    out.extend(check_protected(name, &found, &full, &protected, homes));
    out.extend(check_names(&found, &protected, &reasons, reasons_used));
    out.into_iter().map(|f| format!("{name}: {f}")).collect()
}

/// Bytes a host loads at session start, per always-loaded file.
fn sizes(one: &Installed) -> String {
    let mut parts = Vec::new();
    for (path, text) in &one.texts {
        if collect::load_of(path, text) == Some(Load::Always) {
            let bytes = collect::loaded_text(path, text).len();
            parts.push(format!("{path} {bytes} B"));
        }
    }
    format!("{}: {}", one.runtime.name(), parts.join(", "))
}

#[test]
fn every_passage_a_single_install_loads_has_a_purpose_and_keeps_its_identifiers() {
    let kit = kit();
    let (mut seen, mut homes, mut used) = Default::default();
    let mut failures = Vec::new();
    for runtime in emitted() {
        let one = install(&kit, &[runtime]).pop().unwrap();
        println!("{LABEL}: always-loaded size, {}", sizes(&one));
        failures.extend(check_install(&one, &mut seen, &mut homes, &mut used));
    }
    failures.extend(stale_rows(&parse_manifest(MANIFEST), &seen));
    for p in parse_protected(PROTECTED) {
        for home in p.homes.iter().filter(|h| !homes.contains(*h)) {
            failures.push(format!(
                "no install writes {home}, the home of {}",
                p.identifier
            ));
        }
    }
    for r in parse_reasons(REASONS) {
        if !used.contains(&format!("{}\t{}", r.surface, r.snippet)) {
            failures.push(format!("stale name reason: {} {}", r.surface, r.snippet));
        }
    }
    report(&failures);
}

/// Always-loaded sections by key. Listing lines are left out on purpose: a
/// skill root several runtimes share is written once in shared wording, so
/// its listing can differ from a single install's; it is held to the
/// purpose manifest instead.
fn always_sections(one: &Installed) -> BTreeMap<String, String> {
    passages(&one.texts)
        .into_iter()
        .filter(|p| p.load == Load::Always)
        .map(|p| (p.key, p.text))
        .collect()
}

#[test]
fn a_combined_install_loads_the_same_always_on_text_as_each_install_alone() {
    let kit = kit();
    let (mut seen, mut homes, mut used) = Default::default();
    let mut failures = Vec::new();
    for both in install(&kit, &emitted()) {
        let name = both.runtime.name();
        let alone = always_sections(&install(&kit, &[both.runtime]).pop().unwrap());
        let combined = always_sections(&both);
        for (key, text) in &alone {
            if combined.get(key) != Some(text) {
                failures.push(format!("{name}: {key} differs from the single install"));
            }
        }
        for key in combined.keys().filter(|k| !alone.contains_key(*k)) {
            failures.push(format!("{name}: {key} loads only in the combined install"));
        }
        failures.extend(check_install(&both, &mut seen, &mut homes, &mut used));
    }
    report(&failures);
}

// The negative cases run the real rules and data over one runtime's real
// installed files, with one thing changed.

fn codex_passages() -> (BTreeMap<String, String>, Vec<Passage>) {
    let texts = install(&kit(), &[mewkit_adapters::Runtime::Codex])
        .pop()
        .unwrap()
        .texts;
    let found = passages(&texts);
    (texts, found)
}

fn purpose_failures(found: &[Passage]) -> Vec<String> {
    check_purposes(found, &parse_manifest(MANIFEST), &mut BTreeSet::new())
}

#[test]
fn an_always_loaded_section_added_without_a_tag_fails() {
    let (mut texts, found) = codex_passages();
    assert!(purpose_failures(&found).is_empty(), "baseline passes");
    let block = texts.get_mut("AGENTS.md").unwrap();
    let end = collect::BLOCK_END;
    *block = block.replace(
        end,
        &format!("\n## Our approach\n\nThe toolkit works in seven phases.\n{end}"),
    );
    let failures = purpose_failures(&passages(&texts));
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("untagged section: AGENTS.md#Our approach"));
}

#[test]
fn an_edited_section_fails_until_its_tag_is_reviewed_again() {
    let (mut texts, _) = codex_passages();
    let block = texts.get_mut("AGENTS.md").unwrap();
    *block = block.replace("## Memory\n", "## Memory\n\nRead this first.\n");
    let failures = purpose_failures(&passages(&texts));
    assert!(
        failures
            .iter()
            .any(|f| f.contains("section AGENTS.md#Memory changed")),
        "{failures:?}"
    );
}

#[test]
fn promotion_and_self_description_without_a_reason_fail() {
    let (_, found) = codex_passages();
    let section = found.iter().find(|p| p.kind == "section").unwrap();
    let (kind, key) = check::manifest_key(section);
    let h = check::hash(&section.text);
    for (tag, reason, fails) in [
        ("promotion", "it is promotion", true),
        ("self-description", "", true),
        ("self-description", "names the kit's own phases", false),
        ("task", "", false),
    ] {
        let rows = parse_manifest(&format!("{kind}\t{key}\t{tag}\t{h}\t{reason}"));
        let failures = check_purposes(std::slice::from_ref(section), &rows, &mut BTreeSet::new());
        assert_eq!(
            !failures.is_empty(),
            fails,
            "{tag} / {reason:?}: {failures:?}"
        );
    }
}

#[test]
fn a_protected_identifier_removed_from_its_home_fails() {
    let (mut texts, found) = codex_passages();
    let protected = parse_protected(PROTECTED);
    let mut homes = BTreeSet::new();
    let full: Vec<(String, String)> = texts.clone().into_iter().collect();
    assert!(check_protected("codex", &found, &full, &protected, &mut homes).is_empty());
    let block = texts.get_mut("AGENTS.md").unwrap();
    *block = block.replace("mewkit note", "the note command");
    let full: Vec<(String, String)> = texts.clone().into_iter().collect();
    let failures = check_protected("codex", &passages(&texts), &full, &protected, &mut homes);
    assert!(
        failures
            .iter()
            .any(|f| f.contains("AGENTS.md no longer carries mewkit note")),
        "{failures:?}"
    );
}

#[test]
fn a_product_name_needs_a_protected_identifier_or_a_recorded_reason() {
    let (mut texts, _) = codex_passages();
    let line = "Run MeowKit diagnostics first.";
    let block = texts.get_mut("AGENTS.md").unwrap();
    *block = block.replace("## Memory\n", &format!("## Memory\n\n{line}\n"));
    let found = passages(&texts);
    let protected = parse_protected(PROTECTED);
    let mut used = BTreeSet::new();

    let failures = check_names(&found, &protected, &parse_reasons(REASONS), &mut used);
    assert_eq!(failures.len(), 1, "fails with no reason: {failures:?}");
    assert!(failures[0].contains(line), "{failures:?}");

    let reasons = parse_reasons(&format!(
        "{REASONS}AGENTS.md\tRun MeowKit diagnostics\tdiagnostic: the user must know which product's doctor to run\n"
    ));
    let failures = check_names(&found, &protected, &reasons, &mut used);
    assert!(
        failures.is_empty(),
        "a recorded diagnostic reason passes: {failures:?}"
    );

    let unreasoned = parse_reasons(&format!("{REASONS}AGENTS.md\tRun MeowKit diagnostics\t\n"));
    let failures = check_names(&found, &protected, &unreasoned, &mut used);
    assert_eq!(
        failures.len(),
        1,
        "a row with an empty reason is no reason: {failures:?}"
    );
}

#[test]
fn the_name_scan_matches_every_spelling_and_case() {
    for text in [
        "MeowKit", "MEOWKIT", "meow kit", "Meow-Kit", "meow_kit", "Mewkit",
    ] {
        assert_eq!(check::name_hits(text).len(), 1, "{text}");
    }
    assert!(check::name_hits("homework kit").is_empty());
    assert_eq!(
        kit_block("x\n<!-- mewkit:begin meowkit -->\nA\n<!-- mewkit:end meowkit -->\n"),
        "A"
    );
}

#[test]
fn a_rules_folder_in_the_surface_table_is_classified_by_what_its_files_declare() {
    let always = "---\ntrigger: always_on\n---\nRule\n";
    let glob = "---\ntrigger: glob\nglobs: \"*.rs\"\n---\nRule\n";
    for (path, text, want) in [
        (".agents/rules/a.md", always, Load::Always),
        (".agents/rules/a.md", glob, Load::OnUse),
        (".omp/rules/a.md", "Rule\n", Load::Always),
        (".claude/rules/a.md", "Rule\n", Load::Always),
        (
            ".cursor/rules/a.mdc",
            "---\nalwaysApply: true\n---\nR\n",
            Load::Always,
        ),
        (
            ".cursor/rules/a.mdc",
            "---\nalwaysApply: false\n---\nR\n",
            Load::OnUse,
        ),
        (
            ".cursor/rules/a.mdc",
            "---\ndescription: d\n---\nR\n",
            Load::OnUse,
        ),
    ] {
        assert_eq!(collect::load_of(path, text), Some(want), "{path}: {text}");
    }
    // Not a rules folder: a sibling that merely shares the prefix.
    assert_eq!(collect::load_of(".agents/rules-old/a.md", always), None);
}
