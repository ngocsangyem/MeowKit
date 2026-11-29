//! Upgrading each runtime from an older kit to this checkout's kit. The older kit
//! is this kit with three release-to-release differences: a skill it does not have
//! yet, a skill it still has that the current kit retired, and older text in the
//! always-on instructions. After `upgrade` the project must hold what a fresh
//! install of the current kit writes, with one exception: the older kit is not in
//! the cache here (it was installed from a folder), so `upgrade` cannot prove it
//! owned the retired skill and keeps it, names it, and exits 6. With the older
//! kit in the cache, `upgrade` says it removes a dropped file; that path is not
//! exercised here.
//!
//! `lifecycle_matrix.rs` upgrades with the same kit it installed; this file covers
//! a content change between kits, which is what a real release brings.
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use support::kit::{kit, sha_tree};
use support::temp_home::TempHome;
use support::{code, copy_tree, text};

/// A skill the older kit does not ship yet.
const ADDED: &str = "careful";
/// A skill the older kit ships and the current kit no longer has.
const RETIRED: &str = "retired-check";
const OLD_LINE: &str = "\nOlder release text that the current kit replaced.\n";

/// The current kit with the three differences above, under `dest`.
fn older_kit(dest: &Path) -> PathBuf {
    let dir = dest.join("older-kit");
    copy_tree(&kit().dir, &dir);
    let skills = dir.join(".claude/skills");
    std::fs::remove_dir_all(skills.join(ADDED)).unwrap();
    let template = std::fs::read_to_string(skills.join("freeze/SKILL.md")).unwrap();
    std::fs::create_dir_all(skills.join(RETIRED)).unwrap();
    std::fs::write(
        skills.join(RETIRED).join("SKILL.md"),
        template.replacen("name: mk:freeze", &format!("name: mk:{RETIRED}"), 1),
    )
    .unwrap();
    for always_on in [
        ".claude/rules/core-behaviors.md",
        "kit/overlays/shared/AGENTS.md",
    ] {
        let path = dir.join(always_on);
        let mut body = std::fs::read_to_string(&path).unwrap();
        body.push_str(OLD_LINE);
        std::fs::write(&path, body).unwrap();
    }
    dir
}

/// The project tree without mewkit's own state.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, String> {
    sha_tree(root)
        .into_iter()
        .filter(|(k, _)| !k.starts_with(".meowkit"))
        .collect()
}

fn mentions(root: &Path, needle: &str) -> Vec<PathBuf> {
    snapshot(root)
        .into_keys()
        .filter(|p| p.to_string_lossy().contains(needle))
        .collect()
}

fn upgrade_from_older_kit(runtime: &str) {
    let env = TempHome::new();
    let project = env.project();
    let old = older_kit(&env.home());
    let out = env.mewkit(&[
        "init",
        "--target",
        runtime,
        "--kit-dir",
        &old.to_string_lossy(),
        "--allow-unverified-kit",
    ]);
    assert_eq!(
        code(&out),
        0,
        "{runtime} init from the older kit: {}",
        text(&out)
    );
    assert!(
        !mentions(&project, RETIRED).is_empty(),
        "{runtime}: the older kit's retired skill is installed"
    );
    assert!(
        mentions(&project, ADDED).is_empty(),
        "{runtime}: the older kit lacks the added skill"
    );

    let out = env.with_kit(&["upgrade", "--target", runtime]);
    assert_eq!(
        code(&out),
        6,
        "{runtime} upgrade keeps what it cannot prove it owns: {}",
        text(&out)
    );
    assert!(
        text(&out)
            .lines()
            .any(|l| l.contains("kept") && l.contains(RETIRED)),
        "{runtime}: the kept retired skill is named: {}",
        text(&out)
    );

    let fresh = TempHome::new();
    let out = fresh.with_kit(&["init", "--target", runtime]);
    assert_eq!(code(&out), 0, "{runtime} fresh init: {}", text(&out));
    let upgraded = snapshot(&project);
    let expected = snapshot(&fresh.project());
    let extra: Vec<_> = upgraded
        .keys()
        .filter(|k| !expected.contains_key(*k))
        .filter(|k| !k.to_string_lossy().contains(RETIRED))
        .collect();
    let missing: Vec<_> = expected
        .keys()
        .filter(|k| !upgraded.contains_key(*k))
        .collect();
    let changed: Vec<_> = expected
        .iter()
        .filter(|(k, v)| upgraded.get(*k).is_some_and(|u| u != *v))
        .map(|(k, _)| k)
        .collect();
    assert!(
        extra.is_empty() && missing.is_empty() && changed.is_empty(),
        "{runtime}: upgrade differs from a fresh install\n  left over {extra:?}\n  not added {missing:?}\n  not updated {changed:?}"
    );
}

macro_rules! per_runtime {
    ($($name:ident: $runtime:literal;)*) => {
        $(#[test] fn $name() { upgrade_from_older_kit($runtime); })*
    };
}

per_runtime! {
    claude_code_upgrades_from_an_older_kit: "claude-code";
    codex_upgrades_from_an_older_kit: "codex";
    cursor_upgrades_from_an_older_kit: "cursor";
    grok_upgrades_from_an_older_kit: "grok";
    pi_upgrades_from_an_older_kit: "pi";
    omp_upgrades_from_an_older_kit: "omp";
    antigravity_upgrades_from_an_older_kit: "antigravity";
}
