//! Post-plan check of the text an emitter is about to install: Claude-only
//! tokens in another runtime's output, and installed paths that text names
//! but the plan does not write, whether named from the project root or by a
//! relative path that climbs (`../`) out of the file's own folder. Findings
//! are reported as plan notices.
use std::collections::BTreeSet;

use crate::contract::{Op, Plan};

/// Scan the text of every `WriteFile` and `MergeBlock` in `plan`.
/// `denied`: tokens that must not appear. `prefixes`: path prefixes of the
/// installed layout (e.g. `.agents/skills/`) whose references must resolve.
/// A file the plan merges into (a context file, a hook or settings file)
/// exists after the install as surely as one it writes.
pub fn check(plan: &Plan, denied: &[&str], prefixes: &[&str]) -> Vec<String> {
    let written: BTreeSet<&str> = plan
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::WriteFile { path, .. }
            | Op::MergeBlock { path, .. }
            | Op::MergeEntries { path, .. }
            | Op::MergeHooks { path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    let mut notices = Vec::new();
    for op in &plan.ops {
        let (path, text) = match op {
            Op::WriteFile { path, bytes, .. } => match std::str::from_utf8(bytes) {
                Ok(t) => (path.as_str(), t),
                Err(_) => continue,
            },
            Op::MergeBlock { path, content, .. } => (path.as_str(), content.as_str()),
            _ => continue,
        };
        for (n, line) in text.lines().enumerate() {
            for token in denied.iter().filter(|t| line.contains(**t)) {
                notices.push(format!("denied token `{token}` at {path}:{}", n + 1));
            }
            for reference in references(line, prefixes) {
                if !resolves(reference, &written) {
                    notices.push(format!(
                        "dangling reference `{reference}` at {path}:{}",
                        n + 1
                    ));
                }
            }
            for climb in climbs(line) {
                if !climb_resolves(path, climb, &written) {
                    notices.push(format!("dangling reference `{climb}` at {path}:{}", n + 1));
                }
            }
        }
    }
    notices
}

/// Path-like tokens in `line` that start with one of `prefixes`, skipping
/// placeholders (`<name>`, `*`, `{…}`, `$VAR`).
fn references<'a>(line: &'a str, prefixes: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    for prefix in prefixes {
        let mut from = 0;
        while let Some(i) = line[from..].find(prefix) {
            let start = from + i;
            // Only at a token boundary: `x.codex/` is not a reference.
            let boundary = line[..start].chars().next_back().is_none_or(|c| {
                !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '/')
            });
            let end = line[start..]
                .find(|c: char| c.is_whitespace() || "`'\"()[]<>,;|".contains(c))
                .map_or(line.len(), |j| start + j);
            let token = line[start..end].trim_end_matches(['.', ':', '!', '?']);
            if boundary
                && token.len() > prefix.len()
                && !token.contains(['*', '{', '$', '<'])
                && !token.ends_with("...")
            {
                out.push(token);
            }
            from = end.max(start + prefix.len());
        }
    }
    out
}

/// Relative paths in `line` that start by climbing (`../`) out of the folder
/// of the file that holds them. A climb counts when it starts a token, or
/// follows a command substitution that names the script's own folder
/// (`$(dirname "$0")/../x`): the shell resolves both from that folder. A climb
/// after a folder name (`a/../b`) or a variable (`$DIR/../b`) is skipped,
/// since where it lands is not known from the text.
fn climbs(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = line[from..].find("../") {
        let start = from + i;
        let before = &line[..start];
        let starts_token = before
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '/'));
        let after_substitution = before.ends_with(")/");
        let end = line[start..]
            .find(|c: char| c.is_whitespace() || "`'\"()[]<>,;|#".contains(c))
            .map_or(line.len(), |j| start + j);
        let token = line[start..end].trim_end_matches(['.', ':', '!', '?']);
        let names_something = token.split('/').any(|s| !s.is_empty() && s != "..");
        if (starts_token || after_substitution)
            && names_something
            && !token.contains(['*', '{', '$', '<'])
            && !token.ends_with("...")
        {
            out.push(token);
        }
        from = end.max(start + 3);
    }
    out
}

/// Whether `climb` lands on a path the plan writes. A script reads it from its
/// own folder. Markdown inside a skill may also mean the skill's folder, the
/// base the kit's skills give for paths in their other files, so it resolves
/// when either reading lands on a written path. A climb above the install root
/// lands on nothing the install owns.
fn climb_resolves(file: &str, climb: &str, written: &BTreeSet<&str>) -> bool {
    let mut folder: Vec<&str> = file.split('/').collect();
    folder.pop();
    if resolve_from(&folder, climb, written) {
        return true;
    }
    if (file.ends_with(".md") || file.ends_with(".mdc"))
        && let Some(i) = folder.iter().position(|p| *p == "skills")
        && i + 2 < folder.len()
    {
        return resolve_from(&folder[..i + 2], climb, written);
    }
    false
}

fn resolve_from(folder: &[&str], climb: &str, written: &BTreeSet<&str>) -> bool {
    let mut parts = folder.to_vec();
    for segment in climb.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return false;
                }
            }
            s => parts.push(s),
        }
    }
    resolves(&parts.join("/"), written)
}

/// Host files a user owns, which the kit may name without installing them.
/// Cursor's MCP config: https://cursor.com/docs/mcp#using-mcp-json
const USER_FILES: [&str; 1] = [".cursor/mcp.json"];

fn resolves(reference: &str, written: &BTreeSet<&str>) -> bool {
    let r = reference.trim_end_matches('/');
    USER_FILES.contains(&r)
        || written.contains(r)
        || written
            .range(format!("{r}/").as_str()..)
            .next()
            .is_some_and(|w| w.starts_with(&format!("{r}/")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit_files::rel;

    fn write(path: &str, text: &str) -> Op {
        Op::WriteFile {
            path: rel(path).unwrap(),
            bytes: text.as_bytes().to_vec(),
            mode: None,
        }
    }

    #[test]
    fn reports_denied_tokens_and_dangling_references_with_lines() {
        let plan = Plan {
            ops: vec![
                write(
                    ".agents/skills/a/SKILL.md",
                    "ok\nrun `node .agents/skills/a/scripts/x.cjs`\nsee .agents/skills/b/SKILL.md.\nedit CLAUDE.md",
                ),
                write(".agents/skills/a/scripts/x.cjs", ""),
                write(
                    ".codex/hooks/lib/core/p.cjs",
                    "require('.codex/hooks/lib/')",
                ),
            ],
            ..Plan::default()
        };
        let notices = check(&plan, &["CLAUDE.md"], &[".agents/skills/", ".codex/"]);
        assert_eq!(
            notices,
            [
                "dangling reference `.agents/skills/b/SKILL.md` at .agents/skills/a/SKILL.md:3",
                "denied token `CLAUDE.md` at .agents/skills/a/SKILL.md:4",
            ]
        );
    }

    #[test]
    fn a_climb_after_the_scripts_own_folder_is_read_from_that_folder() {
        // The budget helper's reader line as projected for Codex: the climb
        // follows `$(dirname "$0")/`, where the scan for rooted paths stops at `)`.
        let line =
            r#"config_reader="$(dirname "$0")/../../../../.codex/scripts/bin/config-get.cjs""#;
        let script = ".agents/skills/mk-autobuild/scripts/budget-tracker.sh";
        let without = Plan {
            ops: vec![write(script, line)],
            ..Plan::default()
        };
        assert_eq!(
            check(&without, &[], &[".agents/", ".codex/"]),
            [format!(
                "dangling reference `../../../../.codex/scripts/bin/config-get.cjs` at {script}:1"
            )]
        );
        let with = Plan {
            ops: vec![
                write(script, line),
                write(".codex/scripts/bin/config-get.cjs", ""),
            ],
            ..Plan::default()
        };
        assert!(check(&with, &[], &[".agents/", ".codex/"]).is_empty());
    }

    #[test]
    fn a_new_broken_climb_is_reported_and_a_working_one_is_not() {
        let plan = Plan {
            ops: vec![
                write(
                    ".agents/skills/mk-a/SKILL.md",
                    "see ../mk-b/references/x.md and ../../agents/nobody.md",
                ),
                write(
                    ".agents/skills/mk-a/references/deep.md",
                    "from the skill folder: ../mk-b/references/x.md; gone: ../mk-c/y.md",
                ),
                write(".agents/skills/mk-b/references/x.md", ""),
                write(
                    ".agents/meowkit/scripts/bin/tool.cjs",
                    "require('../lib/missing.cjs'); require('./here.cjs')",
                ),
            ],
            ..Plan::default()
        };
        assert_eq!(
            check(&plan, &[], &[".agents/"]),
            [
                "dangling reference `../../agents/nobody.md` at .agents/skills/mk-a/SKILL.md:1",
                "dangling reference `../mk-c/y.md` at .agents/skills/mk-a/references/deep.md:1",
                "dangling reference `../lib/missing.cjs` at .agents/meowkit/scripts/bin/tool.cjs:1",
            ]
        );
    }

    #[test]
    fn a_link_to_an_agent_file_the_plan_does_not_write_is_dangling() {
        let plan = Plan {
            ops: vec![
                write(".codex/agents/jira-issue.toml", ""),
                write(
                    ".agents/skills/mk-jira-issue/SKILL.md",
                    "- Agent: `.codex/agents/jira-issue.toml`\n- Agent: `.codex/agents/jira-nobody.toml`",
                ),
            ],
            ..Plan::default()
        };
        assert_eq!(
            check(&plan, &[], &[".agents/", ".codex/"]),
            [
                "dangling reference `.codex/agents/jira-nobody.toml` at .agents/skills/mk-jira-issue/SKILL.md:2"
            ]
        );
    }

    #[test]
    fn a_file_the_plan_merges_into_counts_as_installed() {
        let plan = Plan {
            ops: vec![
                write(
                    ".cursor/hooks/lib/policy.cjs",
                    "// registered in ../../hooks.json",
                ),
                Op::MergeBlock {
                    path: rel(".cursor/hooks.json").unwrap(),
                    id: "k".into(),
                    content: String::new(),
                },
            ],
            ..Plan::default()
        };
        assert!(check(&plan, &[], &[".cursor/"]).is_empty());
    }

    #[test]
    fn climbs_after_a_folder_or_variable_or_above_the_root_are_handled() {
        assert_eq!(
            climbs("a/../b $DIR/../c x ../d/e.md#part ../.. ../{x}/y"),
            ["../d/e.md"]
        );
        let written: BTreeSet<&str> = ["a/d/e.md"].into();
        assert!(climb_resolves("a/b/f.cjs", "../d/e.md", &written));
        assert!(!climb_resolves("f.cjs", "../d/e.md", &written));
    }

    #[test]
    fn skips_placeholders_and_non_boundaries() {
        let refs = references(
            "`.agents/skills/<name>/x` .agents/skills/*/y a.codex/z $HOME/.codex/c .agents/skills/",
            &[".agents/skills/", ".codex/"],
        );
        assert!(refs.is_empty(), "{refs:?}");
    }
}
