//! Reading the model field of an installed agent file, per runtime: the
//! inverse of the writers in `projection::agent`, `claude_code`, `omp` and
//! `antigravity`.
//!
//! `masked` is the file without its model line. Two files with equal masks
//! differ in the model field at most, which is what tells a hand-edited model
//! (`edited-model`) from a file the user rewrote (`edited`).
use crate::agent_models::frontmatter_model;
use crate::contract::Runtime;

/// Where `runtime` installs agent `name`, relative to the scope root; `None`
/// for a runtime that writes no per-agent file.
pub fn agent_path(runtime: Runtime, name: &str) -> Option<String> {
    let dir = match runtime {
        Runtime::ClaudeCode => ".claude/agents",
        Runtime::Codex => return Some(format!(".codex/agents/{name}.toml")),
        Runtime::Cursor => ".cursor/agents",
        Runtime::Omp => ".omp/agents",
        Runtime::Antigravity => ".agents/agents",
        Runtime::Grok => ".grok/meowkit/agents",
        Runtime::Pi => return None,
    };
    Some(format!("{dir}/{name}.md"))
}

/// Codex agent files are TOML whose top-level `model = "…"` line precedes
/// the multi-line prompt; only that line is the field.
fn codex_model_line(text: &str) -> Option<&str> {
    text.lines()
        .take_while(|l| !l.starts_with("developer_instructions"))
        .find(|l| l.starts_with("model = ") || l.starts_with("model="))
}

/// The model `text` names, or `None` when it has no model field.
pub fn read_model(runtime: Runtime, text: &str) -> Option<String> {
    match runtime {
        Runtime::Codex => {
            let line = codex_model_line(text)?;
            let doc: toml_edit::DocumentMut = line.parse().ok()?;
            doc.get("model")?.as_str().map(str::to_owned)
        }
        _ => frontmatter_model(text),
    }
}

/// The indices of `text`'s lines (`split_inclusive('\n')`) that make up its
/// model field. On Codex that is the header's `model` and
/// `model_reasoning_effort` lines (the kit writes the pair with a pinned model
/// and drops both for `inherit`, so they are one setting); elsewhere the first
/// `model:` line of the frontmatter. Lines are matched whole, never by
/// substring, and never inside the prompt.
fn model_lines(runtime: Runtime, text: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    match runtime {
        Runtime::Codex => {
            let header = lines
                .iter()
                .position(|l| l.starts_with("developer_instructions"))
                .unwrap_or(lines.len());
            (0..header)
                .filter(|&i| {
                    let key = lines[i].split('=').next().unwrap_or("").trim();
                    key == "model" || key == "model_reasoning_effort"
                })
                .collect()
        }
        _ => {
            if lines.first().map(|l| l.trim_end()) != Some("---") {
                return Vec::new();
            }
            lines
                .iter()
                .enumerate()
                .skip(1)
                .take_while(|(_, l)| l.trim_end() != "---")
                .find(|(_, l)| l.starts_with("model:"))
                .map(|(i, _)| vec![i])
                .unwrap_or_default()
        }
    }
}

/// `text` without its model field.
pub fn masked(runtime: Runtime, text: &str) -> String {
    let drop = model_lines(runtime, text);
    text.split_inclusive('\n')
        .enumerate()
        .filter(|(i, _)| !drop.contains(i))
        .map(|(_, l)| l)
        .collect()
}

/// `into` with its model field replaced by `from`'s, line for line: how an
/// upgrade carries a hand-edited model into the new kit's file. The carried
/// lines take `into`'s line ending, so a CRLF disk file never leaves mixed
/// endings in an LF kit file (or the reverse). `None` when `into` has no
/// place for the field (a markdown file with no frontmatter).
pub fn carry_model(runtime: Runtime, from: &str, into: &str) -> Option<String> {
    let eol = if into.contains("\r\n") { "\r\n" } else { "\n" };
    let carried: Vec<String> = {
        let lines: Vec<&str> = from.split_inclusive('\n').collect();
        model_lines(runtime, from)
            .into_iter()
            .map(|i| {
                let bare = lines[i].trim_end_matches('\n').trim_end_matches('\r');
                format!("{bare}{eol}")
            })
            .collect()
    };
    let mut lines: Vec<&str> = into.split_inclusive('\n').collect();
    let drop = model_lines(runtime, into);
    let at = match drop.first() {
        Some(&i) => i,
        // No field yet: before the prompt (Codex) or the closing fence.
        None => match runtime {
            Runtime::Codex => lines
                .iter()
                .position(|l| l.starts_with("developer_instructions"))
                .unwrap_or(lines.len()),
            _ => {
                (lines.first().map(|l| l.trim_end()) == Some("---")).then_some(())?;
                1 + lines[1..].iter().position(|l| l.trim_end() == "---")?
            }
        },
    };
    for &i in drop.iter().rev() {
        lines.remove(i);
    }
    let at = at.min(lines.len());
    for (k, line) in carried.iter().enumerate() {
        lines.insert(at + k, line);
    }
    Some(lines.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = "name = \"t\"\nmodel = \"gpt-6-luna\"\nmodel_reasoning_effort = \"low\"\n\
                        developer_instructions = \"\"\"\nmodel = \"not this\"\n\"\"\"\n";
    const MD: &str = "---\nname: t\nmodel: \"@smol\"\n---\n\nmodel: not this\n";

    #[test]
    fn the_model_is_read_from_the_field_only() {
        assert_eq!(
            read_model(Runtime::Codex, TOML).as_deref(),
            Some("gpt-6-luna")
        );
        assert_eq!(read_model(Runtime::Omp, MD).as_deref(), Some("@smol"));
        let bare = TOML.replace("model = \"gpt-6-luna\"\n", "");
        assert_eq!(read_model(Runtime::Codex, &bare), None);
    }

    #[test]
    fn the_mask_drops_the_model_line_and_keeps_the_rest() {
        assert_eq!(
            masked(Runtime::Codex, TOML),
            TOML.replace("model = \"gpt-6-luna\"\n", "")
                .replace("model_reasoning_effort = \"low\"\n", "")
        );
        assert_eq!(
            masked(Runtime::Cursor, MD),
            MD.replace("model: \"@smol\"\n", "")
        );
        let other = TOML.replace("gpt-6-luna", "gpt-x");
        assert_eq!(masked(Runtime::Codex, TOML), masked(Runtime::Codex, &other));
        // `inherit` drops the model and effort lines; a hand-added model is
        // still only a model edit.
        let inherit = TOML
            .replace("model = \"gpt-6-luna\"\n", "")
            .replace("model_reasoning_effort = \"low\"\n", "");
        let hand = inherit.replace("name = \"t\"\n", "name = \"t\"\nmodel = \"gpt-x\"\n");
        assert_eq!(
            masked(Runtime::Codex, &inherit),
            masked(Runtime::Codex, &hand)
        );
    }

    #[test]
    fn a_carried_model_replaces_only_the_model_field() {
        let new = TOML.replace("t\"", "t2\"");
        let mine = TOML.replace("gpt-6-luna", "gpt-mine");
        let out = carry_model(Runtime::Codex, &mine, &new).unwrap();
        assert_eq!(out, new.replace("gpt-6-luna", "gpt-mine"));
        let md_new = MD.replace("name: t", "name: t2");
        let md_mine = MD.replace("\"@smol\"", "opus");
        let out = carry_model(Runtime::Cursor, &md_mine, &md_new).unwrap();
        assert_eq!(out, md_new.replace("\"@smol\"", "opus"));
        // A file with no field gets the carried one before the closing fence.
        let bare = "---\nname: t\n---\nbody\n";
        assert_eq!(
            carry_model(Runtime::Omp, &md_mine, bare).unwrap(),
            "---\nname: t\nmodel: opus\n---\nbody\n"
        );
        assert_eq!(
            carry_model(Runtime::Omp, &md_mine, "no frontmatter\n"),
            None
        );
    }

    #[test]
    fn a_carried_model_line_takes_the_target_files_line_ending() {
        let mine_crlf = MD.replace("\"@smol\"", "opus").replace('\n', "\r\n");
        let new_lf = MD.replace("name: t", "name: t2");
        let out = carry_model(Runtime::Cursor, &mine_crlf, &new_lf).unwrap();
        assert_eq!(out, new_lf.replace("\"@smol\"", "opus"));
        let mine_lf = TOML.replace("gpt-6-luna", "gpt-mine");
        let new_crlf = TOML.replace('\n', "\r\n");
        let out = carry_model(Runtime::Codex, &mine_lf, &new_crlf).unwrap();
        assert_eq!(out, new_crlf.replace("gpt-6-luna", "gpt-mine"));
    }

    #[test]
    fn every_runtime_but_pi_has_an_agent_path() {
        assert_eq!(
            agent_path(Runtime::Codex, "tester").as_deref(),
            Some(".codex/agents/tester.toml")
        );
        assert_eq!(agent_path(Runtime::Pi, "tester"), None);
    }
}
