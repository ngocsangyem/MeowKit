//! What one install writes for each of the seven runtimes, checked the same way
//! for all of them: the skill listing, the agent definitions, the always-on
//! instruction text, the hook registration, and the coexistence rows `doctor`
//! reports for the runtime installed alone.
//!
//! These are file-level invariants of the install. They say nothing about what a
//! live host loads from those files; that needs the host and a model.
mod support;

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;
use support::kit::kit;
use support::temp_home::installed;
use support::{code, text};

/// Where one runtime keeps each emitted class, relative to the project.
struct Surface {
    runtime: &'static str,
    skills: &'static str,
    /// `mk:` for Claude Code, `mk-` for the rest.
    skill_prefix: &'static str,
    /// `(folder, extension)`; `None` for a host with no agent definitions.
    agents: Option<(&'static str, &'static str)>,
    /// The runtime reads the shared `AGENTS.md` block; Claude Code reads rules.
    agents_md: bool,
    /// File that registers the kit's guards.
    hook_file: &'static str,
    /// Text the registration must carry: the privacy guard and the ship check
    /// (for Pi and OMP the one module that routes both to the guard script).
    hook_mentions: &'static [&'static str],
}

const CLAUDE_CODE: Surface = Surface {
    runtime: "claude-code",
    skills: ".claude/skills",
    skill_prefix: "mk:",
    agents: Some((".claude/agents", "md")),
    agents_md: false,
    hook_file: ".claude/settings.json",
    hook_mentions: &["privacy-block", "pre-ship"],
};
const CODEX: Surface = Surface {
    runtime: "codex",
    skills: ".agents/skills",
    skill_prefix: "mk-",
    agents: Some((".codex/agents", "toml")),
    agents_md: true,
    hook_file: ".codex/hooks.json",
    hook_mentions: &["privacy-block", "pre-ship"],
};
const CURSOR: Surface = Surface {
    runtime: "cursor",
    skills: ".cursor/skills",
    skill_prefix: "mk-",
    agents: Some((".cursor/agents", "md")),
    agents_md: true,
    hook_file: ".cursor/hooks.json",
    hook_mentions: &["pre-ship"],
};
const GROK: Surface = Surface {
    runtime: "grok",
    skills: ".grok/skills",
    skill_prefix: "mk-",
    agents: None,
    agents_md: true,
    hook_file: ".grok/hooks/meowkit.json",
    hook_mentions: &["privacy-block", "pre-ship"],
};
const PI: Surface = Surface {
    runtime: "pi",
    skills: ".agents/skills",
    skill_prefix: "mk-",
    agents: Some((".agents/meowkit/agents", "md")),
    agents_md: true,
    hook_file: ".pi/extensions/meowkit.ts",
    hook_mentions: &["guard.cjs"],
};
const OMP: Surface = Surface {
    runtime: "omp",
    skills: ".agents/skills",
    skill_prefix: "mk-",
    agents: Some((".omp/agents", "md")),
    agents_md: true,
    hook_file: ".omp/hooks/pre/meowkit.ts",
    hook_mentions: &["guard.cjs"],
};
const ANTIGRAVITY: Surface = Surface {
    runtime: "antigravity",
    skills: ".agents/skills",
    skill_prefix: "mk-",
    agents: Some((".agents/agents", "md")),
    agents_md: true,
    hook_file: ".agents/hooks.json",
    hook_mentions: &["privacy-block", "pre-ship"],
};

const BEGIN: &str = "<!-- mewkit:begin meowkit -->\n";
const END: &str = "<!-- mewkit:end meowkit -->";

fn names_in(dir: &Path, only_dirs: bool) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .filter(|e| e.path().is_dir() == only_dirs)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// The value of one top-level frontmatter key, unquoted.
fn front(text: &str, key: &str) -> Option<String> {
    let body = text.strip_prefix("---\n")?;
    let block = &body[..body.find("\n---")?];
    let line = block
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{key}:")))?;
    Some(line.trim().trim_matches('"').to_owned())
}

fn files_named(root: &Path, base: &str, found: &mut bool) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        if path.is_dir() {
            files_named(&path, base, found);
        } else if path.file_name().is_some_and(|n| n == base) {
            *found = true;
        }
    }
}

fn skills_are_listed_as_emitted(s: &Surface) {
    let env = installed(s.runtime);
    let root = env.project().join(s.skills);
    let listed = names_in(&root, true);
    let kit_skills = names_in(&kit().dir.join(".claude/skills"), true);
    // Claude Code keeps the kit's folder names and writes `mk:` in the
    // frontmatter; the others write `mk-` in both, since a colon is not valid
    // in their names.
    let claude = s.skill_prefix == "mk:";
    let folder = |n: &str| {
        if claude {
            n.to_owned()
        } else {
            format!("mk-{n}")
        }
    };
    let expected: BTreeSet<String> = kit_skills.iter().map(|n| folder(n)).collect();
    let missing: Vec<_> = expected.difference(&listed).collect();
    assert!(
        missing.is_empty(),
        "{}: skills not emitted {missing:?}",
        s.runtime
    );
    for dir in &listed {
        let md = std::fs::read_to_string(root.join(dir).join("SKILL.md"))
            .unwrap_or_else(|e| panic!("{} {dir}: {e}", s.runtime));
        let name = front(&md, "name").unwrap_or_default();
        let want = if claude {
            format!("mk:{dir}")
        } else {
            dir.clone()
        };
        assert_eq!(name, want, "{} {dir}: name matches the folder", s.runtime);
        assert!(
            front(&md, "description").is_some_and(|d| !d.is_empty()),
            "{} {dir}: a description is what the host lists",
            s.runtime
        );
    }
}

fn agents_are_listed_as_emitted(s: &Surface) {
    let env = installed(s.runtime);
    let project = env.project();
    let Some((dir, ext)) = s.agents else {
        // Grok has no agent definition format the kit writes to.
        assert!(
            !project.join(".grok/agents").exists(),
            "grok: no agents written"
        );
        return;
    };
    let kit_agents: BTreeSet<String> = names_in(&kit().dir.join(".claude/agents"), false)
        .into_iter()
        .filter_map(|f| f.strip_suffix(".md").map(str::to_owned))
        .filter(|n| !n.ends_with("_INDEX"))
        .collect();
    let emitted: BTreeSet<String> = names_in(&project.join(dir), false)
        .into_iter()
        .filter_map(|f| f.strip_suffix(&format!(".{ext}")).map(str::to_owned))
        .filter(|n| !n.ends_with("_INDEX"))
        .collect();
    let missing: Vec<_> = kit_agents.difference(&emitted).collect();
    assert!(
        missing.iter().all(|n| *n == "orchestrator") && !emitted.is_empty(),
        "{}: only the task router may be left out, missing {missing:?}",
        s.runtime
    );
    assert!(
        emitted.is_subset(&kit_agents),
        "{}: no agent the kit lacks",
        s.runtime
    );
    for name in &emitted {
        let body =
            std::fs::read_to_string(project.join(dir).join(format!("{name}.{ext}"))).unwrap();
        let named = if ext == "toml" {
            body.lines().any(|l| l == format!("name = \"{name}\""))
        } else {
            front(&body, "name").as_deref() == Some(name)
        };
        assert!(named, "{} {name}: the definition names itself", s.runtime);
    }
}

fn instructions_are_emitted(s: &Surface) {
    let env = installed(s.runtime);
    let project = env.project();
    if !s.agents_md {
        assert!(
            !project.join("AGENTS.md").exists(),
            "{}: reads rules, not AGENTS.md",
            s.runtime
        );
        let rules = names_in(&project.join(".claude/rules"), false);
        let source = names_in(&kit().dir.join(".claude/rules"), false);
        assert_eq!(rules, source, "{}: every rule file is emitted", s.runtime);
        return;
    }
    let file = std::fs::read_to_string(project.join("AGENTS.md")).expect("AGENTS.md");
    assert_eq!(
        file.matches(BEGIN).count(),
        1,
        "{}: one block start",
        s.runtime
    );
    assert_eq!(file.matches(END).count(), 1, "{}: one block end", s.runtime);
    let block = &file[file.find(BEGIN).unwrap() + BEGIN.len()..file.find(END).unwrap()];
    let shared = std::fs::read_to_string(kit().dir.join("kit/overlays/shared/AGENTS.md")).unwrap();
    assert_eq!(
        block, shared,
        "{}: the one always-on text, unedited",
        s.runtime
    );
}

/// Every `.cjs` file the registration names exists somewhere in the project.
fn script_names(registration: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (end, _) in registration.match_indices(".cjs") {
        let start = registration[..end]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "-_/.$".contains(c)))
            .map_or(0, |i| i + 1);
        let path = &registration[start..end + 4];
        out.insert(path.rsplit('/').next().unwrap().to_owned());
    }
    out
}

fn hooks_are_registered_as_emitted(s: &Surface) {
    let env = installed(s.runtime);
    let project = env.project();
    let registration = std::fs::read_to_string(project.join(s.hook_file))
        .unwrap_or_else(|e| panic!("{} {}: {e}", s.runtime, s.hook_file));
    for needle in s.hook_mentions {
        assert!(
            registration.contains(needle),
            "{}: registers {needle}",
            s.runtime
        );
    }
    let scripts = script_names(&registration);
    assert!(
        !scripts.is_empty(),
        "{}: the registration names scripts",
        s.runtime
    );
    for base in &scripts {
        let mut found = false;
        files_named(&project, base, &mut found);
        assert!(
            found,
            "{}: registered script {base} is installed",
            s.runtime
        );
    }
}

fn coexistence_alone_reports_no_clash(s: &Surface) {
    let env = installed(s.runtime);
    let out = env.mewkit(&["doctor", "--json", "--target", s.runtime]);
    assert_eq!(code(&out), 0, "{}: {}", s.runtime, text(&out));
    let rows: Vec<Value> = serde_json::from_slice(&out.stdout).expect("rows");
    let status = |name: &str| {
        rows.iter()
            .find(|r| r["name"] == name)
            .unwrap_or_else(|| panic!("{}: no row {name}", s.runtime))["status"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    for name in [
        "coexistence: agent names",
        "coexistence: foreign hooks",
        "coexistence: skill listing",
        "coexistence: cross-runtime load",
        "guards: integrity",
    ] {
        assert_eq!(status(name), "ok", "{} {name}: {rows:#?}", s.runtime);
    }
    // Pi reads one extra rule file in every session; the row says so.
    let expected = if s.runtime == "pi" { "warn" } else { "ok" };
    assert_eq!(
        status("coexistence: instruction files"),
        expected,
        "{}",
        s.runtime
    );
}

macro_rules! per_runtime {
    ($($name:ident => $check:ident($surface:ident);)*) => {
        $(#[test] fn $name() { $check(&$surface); })*
    };
}

per_runtime! {
    claude_code_skills_are_listed_as_emitted => skills_are_listed_as_emitted(CLAUDE_CODE);
    codex_skills_are_listed_as_emitted => skills_are_listed_as_emitted(CODEX);
    cursor_skills_are_listed_as_emitted => skills_are_listed_as_emitted(CURSOR);
    grok_skills_are_listed_as_emitted => skills_are_listed_as_emitted(GROK);
    pi_skills_are_listed_as_emitted => skills_are_listed_as_emitted(PI);
    omp_skills_are_listed_as_emitted => skills_are_listed_as_emitted(OMP);
    antigravity_skills_are_listed_as_emitted => skills_are_listed_as_emitted(ANTIGRAVITY);

    claude_code_agents_are_listed_as_emitted => agents_are_listed_as_emitted(CLAUDE_CODE);
    codex_agents_are_listed_as_emitted => agents_are_listed_as_emitted(CODEX);
    cursor_agents_are_listed_as_emitted => agents_are_listed_as_emitted(CURSOR);
    grok_agents_are_listed_as_emitted => agents_are_listed_as_emitted(GROK);
    pi_agents_are_listed_as_emitted => agents_are_listed_as_emitted(PI);
    omp_agents_are_listed_as_emitted => agents_are_listed_as_emitted(OMP);
    antigravity_agents_are_listed_as_emitted => agents_are_listed_as_emitted(ANTIGRAVITY);

    claude_code_instructions_are_emitted => instructions_are_emitted(CLAUDE_CODE);
    codex_instructions_are_emitted => instructions_are_emitted(CODEX);
    cursor_instructions_are_emitted => instructions_are_emitted(CURSOR);
    grok_instructions_are_emitted => instructions_are_emitted(GROK);
    pi_instructions_are_emitted => instructions_are_emitted(PI);
    omp_instructions_are_emitted => instructions_are_emitted(OMP);
    antigravity_instructions_are_emitted => instructions_are_emitted(ANTIGRAVITY);

    claude_code_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(CLAUDE_CODE);
    codex_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(CODEX);
    cursor_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(CURSOR);
    grok_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(GROK);
    pi_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(PI);
    omp_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(OMP);
    antigravity_hooks_are_registered_as_emitted => hooks_are_registered_as_emitted(ANTIGRAVITY);

    claude_code_alone_reports_no_clash => coexistence_alone_reports_no_clash(CLAUDE_CODE);
    codex_alone_reports_no_clash => coexistence_alone_reports_no_clash(CODEX);
    cursor_alone_reports_no_clash => coexistence_alone_reports_no_clash(CURSOR);
    grok_alone_reports_no_clash => coexistence_alone_reports_no_clash(GROK);
    pi_alone_reports_no_clash => coexistence_alone_reports_no_clash(PI);
    omp_alone_reports_no_clash => coexistence_alone_reports_no_clash(OMP);
    antigravity_alone_reports_no_clash => coexistence_alone_reports_no_clash(ANTIGRAVITY);
}
