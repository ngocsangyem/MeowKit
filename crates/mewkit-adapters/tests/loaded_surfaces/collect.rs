//! What an install puts in front of a model, read from the files it writes.
//!
//! Each written path is sorted into how a host loads it: always (rule files,
//! the root instruction block, an always-applied Cursor rule), listed (a
//! skill's or agent's name and description), on use (skill bodies and
//! references, agent bodies, rubrics, triggered rules) or never (scripts,
//! hook source, caches, state, metadata). Never-loaded files are skipped.
use std::collections::BTreeMap;

use mewkit_adapters::contract::{Op, Plan};
use mewkit_core::yaml_doc::{parse_frontmatter, split_frontmatter};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Load {
    Always,
    Listed,
    OnUse,
}

/// One unit a purpose is judged on: a section of an always-loaded file, a
/// listing line, or a whole loaded-on-use file.
#[derive(Clone, Debug)]
pub struct Passage {
    pub load: Load,
    /// `section`, `skill`, `agent` or `file`.
    pub kind: &'static str,
    /// `path#heading` for a section, the name for a listing line, the path
    /// for a file.
    pub key: String,
    pub path: String,
    pub text: String,
}

const SKILL_ROOTS: &[&str] = &[
    ".claude/skills/",
    ".agents/skills/",
    ".cursor/skills/",
    ".grok/skills/",
];
const AGENT_DEF_ROOTS: &[&str] = &[
    ".claude/agents/",
    ".cursor/agents/",
    ".codex/agents/",
    ".omp/agents/",
    ".agents/agents/",
];
const ON_USE_ROOTS: &[&str] = &[
    ".agents/meowkit/agents/",
    ".grok/meowkit/agents/",
    ".codex/rubrics/",
    ".cursor/rubrics/",
    ".grok/meowkit/rubrics/",
    ".agents/meowkit/rubrics/",
    ".agents/rules/",
];

fn under(path: &str, roots: &[&str]) -> bool {
    roots.iter().any(|r| path.starts_with(r))
}

fn skill_part(path: &str) -> Option<&str> {
    SKILL_ROOTS
        .iter()
        .find_map(|r| path.strip_prefix(r))
        .filter(|rest| rest.contains('/'))
}

/// How a host loads `path`, or `None` when it never reaches a model.
pub fn load_of(path: &str, text: &str) -> Option<Load> {
    if path == "AGENTS.md" || (path.starts_with(".claude/rules/") && path.ends_with(".md")) {
        return Some(Load::Always);
    }
    if path.starts_with(".cursor/rules/") {
        return Some(if always_applied(text) {
            Load::Always
        } else {
            Load::OnUse
        });
    }
    if let Some(rest) = skill_part(path) {
        let inner = rest.split_once('/').map_or("", |(_, r)| r);
        return match inner {
            "SKILL.md" => Some(Load::Listed),
            i if i.starts_with("scripts/") || i.starts_with("bin/") || i.starts_with("eval/") => {
                None
            }
            _ => Some(Load::OnUse),
        };
    }
    let agent_def = under(path, AGENT_DEF_ROOTS)
        && !path[path.rfind('/').unwrap_or(0)..].contains("_INDEX")
        && path.matches('/').count() == 2
        && (path.ends_with(".md") || path.ends_with(".toml"));
    if agent_def {
        return Some(Load::Listed);
    }
    under(path, ON_USE_ROOTS).then_some(Load::OnUse)
}

fn always_applied(text: &str) -> bool {
    split_frontmatter(text).is_some_and(|(fm, _)| {
        fm.lines()
            .any(|l| l.trim().replace(' ', "") == "alwaysApply:true")
    })
}

/// A Markdown body cut at its `## ` headings; the text before the first one
/// is keyed by the `# ` title or `(intro)`.
pub fn sections(body: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut fenced = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if !fenced && line.starts_with("## ") {
            out.push((line[3..].trim().to_owned(), String::new()));
        } else if out.is_empty() {
            let title = line
                .strip_prefix("# ")
                .map_or("(intro)".to_owned(), |t| t.trim().to_owned());
            out.push((title, String::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        }
    }
    out.into_iter()
        .map(|(k, t)| (k, t.trim().to_owned()))
        .filter(|(_, t)| !t.is_empty())
        .collect()
}

fn body_of(text: &str) -> &str {
    split_frontmatter(text).map_or(text, |(_, b)| b)
}

pub const BLOCK_BEGIN: &str = "<!-- mewkit:begin meowkit -->";
pub const BLOCK_END: &str = "<!-- mewkit:end meowkit -->";

/// The kit's block of a root instruction file; the file as is when it holds
/// no markers (a plan's merged block is the content alone).
pub fn kit_block(text: &str) -> &str {
    match (text.find(BLOCK_BEGIN), text.find(BLOCK_END)) {
        (Some(b), Some(e)) if b < e => text[b + BLOCK_BEGIN.len()..e].trim(),
        _ => text.trim(),
    }
}

/// The text of a loaded file as a host sees it: the kit block of `AGENTS.md`,
/// the body of a file with frontmatter.
pub fn loaded_text<'a>(path: &str, text: &'a str) -> &'a str {
    if path == "AGENTS.md" {
        kit_block(text)
    } else {
        body_of(text)
    }
}

/// Every path a plan writes or merges a block into.
pub fn written_paths(plan: &Plan) -> Vec<String> {
    plan.ops
        .iter()
        .filter_map(|op| match op {
            Op::WriteFile { path, .. } | Op::MergeBlock { path, .. } => {
                Some(path.as_str().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// The name and description a host lists for a skill or agent file.
fn listing(path: &str, text: &str) -> Option<(String, String)> {
    if path.ends_with(".toml") {
        let doc: toml_edit::DocumentMut = text.parse().ok()?;
        let name = doc.get("name")?.as_str()?.to_owned();
        let desc = doc.get("description")?.as_str()?.to_owned();
        return Some((name, desc));
    }
    let fm = parse_frontmatter(text).ok()?;
    let name = fm.string("name")?.to_owned();
    let mut desc = fm
        .string("description")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if let Some(when) = fm.string("when_to_use") {
        desc.push_str("\nwhen_to_use: ");
        desc.push_str(when.trim());
    }
    Some((name, desc))
}

/// Every passage the files in `texts` put in front of a model.
pub fn passages(texts: &BTreeMap<String, String>) -> Vec<Passage> {
    let mut out = Vec::new();
    for (path, text) in texts {
        let Some(load) = load_of(path, text) else {
            continue;
        };
        match load {
            Load::Always => {
                for (heading, body) in sections(loaded_text(path, text)) {
                    out.push(Passage {
                        load,
                        kind: "section",
                        key: format!("{path}#{heading}"),
                        path: path.clone(),
                        text: body,
                    });
                }
            }
            Load::Listed => {
                let kind = if path.ends_with("SKILL.md") {
                    "skill"
                } else {
                    "agent"
                };
                if let Some((name, desc)) = listing(path, text) {
                    out.push(Passage {
                        load,
                        kind,
                        key: name,
                        path: path.clone(),
                        text: desc,
                    });
                }
                // The body loads when the skill is used or the agent spawned.
                out.push(Passage {
                    load: Load::OnUse,
                    kind: "file",
                    key: path.clone(),
                    path: path.clone(),
                    text: body_of(text).to_owned(),
                });
            }
            Load::OnUse => out.push(Passage {
                load,
                kind: "file",
                key: path.clone(),
                path: path.clone(),
                text: text.clone(),
            }),
        }
    }
    out
}
