//! Profile installs and upgrades retain the lifecycle contracts and route dependencies.
mod support;

use serde_json::Value;
use support::temp_home::TempHome;
use support::{code, copy_tree, kit, text};

fn test_kit() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&kit::kit().dir, temp.path());
    for name in ["workflow-evidence-rules.md", "advice-supervision-rules.md"] {
        let path = format!(".claude/skills/cook/references/{name}");
        std::fs::copy(kit::repo().join(&path), temp.path().join(path)).unwrap();
    }
    temp
}

fn assert_file(env: &TempHome, path: &str) {
    assert!(env.project().join(path).is_file(), "missing {path}");
}

fn assert_lifecycle(env: &TempHome) {
    for path in [
        ".claude/skills/scout/SKILL.md",
        ".claude/skills/cook/references/workflow-evidence-rules.md",
        ".claude/skills/cook/references/advice-supervision-rules.md",
        ".claude/skills/advise/references/workflow-evidence-rules.md",
        ".claude/skills/advise/references/advice-supervision-rules.md",
    ] {
        assert_file(env, path);
    }
    let pointer = std::fs::read_to_string(
        env.project()
            .join(".claude/skills/advise/references/workflow-evidence-rules.md"),
    )
    .unwrap();
    assert!(pointer.contains(".claude/skills/cook/references/workflow-evidence-rules.md"));
}

#[test]
fn installed_profiles_include_required_routes_and_contracts() {
    let kit = test_kit();
    let kit_path = kit.path().to_str().unwrap();
    for profile in [
        "core",
        "developer",
        "product",
        "atlassian",
        "security",
        "research",
        "full",
    ] {
        let env = TempHome::new();
        let out = env.mewkit(&[
            "init",
            "--target",
            "claude-code",
            "--profile",
            profile,
            "--kit-dir",
            kit_path,
            "--allow-unverified-kit",
        ]);
        assert_eq!(code(&out), 0, "{profile}: {}", text(&out));
        assert_lifecycle(&env);
        if profile == "atlassian" || profile == "product" || profile == "full" {
            assert_file(&env, ".claude/skills/intake/SKILL.md");
        }
        if profile == "product" || profile == "atlassian" || profile == "full" {
            for path in [
                ".claude/skills/jira/SKILL.md",
                ".claude/skills/jira-issue/SKILL.md",
                ".claude/skills/jira-search/SKILL.md",
                ".claude/agents/jira-issue.md",
                ".claude/agents/jira-search.md",
                ".claude/skills/jira/scripts/jql-sanitize.sh",
            ] {
                assert_file(&env, path);
            }
        }
    }
}

#[test]
fn upgrade_adds_dependencies_to_an_existing_narrow_profile() {
    let current = test_kit();
    let temp = tempfile::tempdir().unwrap();
    let old = temp.path().join("old-kit");
    copy_tree(current.path(), &old);
    for name in ["workflow-evidence-rules.md", "advice-supervision-rules.md"] {
        let legacy = old.join(format!(".claude/skills/advise/references/{name}"));
        let canonical = old.join(format!(".claude/skills/cook/references/{name}"));
        std::fs::copy(&canonical, legacy).unwrap();
        std::fs::remove_file(canonical).unwrap();
    }
    let manifest = old.join(".meowkit/pack-manifest.json");
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    doc["packs"]["lifecycle-core"]
        .as_object_mut()
        .unwrap()
        .remove("artifactsAdd");
    doc["base"]["globs"]
        .as_array_mut()
        .unwrap()
        .retain(|v| !v.as_str().unwrap().starts_with("skills/advise/references/"));
    std::fs::write(manifest, serde_json::to_vec(&doc).unwrap()).unwrap();
    let env = TempHome::new();
    let old_path = old.to_str().unwrap();
    let out = env.mewkit(&[
        "init",
        "--target",
        "claude-code",
        "--profile",
        "core",
        "--kit-dir",
        old_path,
        "--allow-unverified-kit",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(!env.project().join(".claude/skills/scout/SKILL.md").exists());
    let out = env.mewkit(&[
        "upgrade",
        "--kit-dir",
        current.path().to_str().unwrap(),
        "--allow-unverified-kit",
    ]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert_lifecycle(&env);
}
