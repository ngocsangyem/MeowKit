//! Reading the model field of an installed agent file, per runtime: the
//! inverse of the writers in `projection::agent`, `claude_code`, `omp` and
//! `antigravity`.
//!
//! `masked` is the file without its model line. Two files with equal masks
//! differ in the model field at most, which is what tells a hand-edited model
//! (`edited-model`) from a file the user rewrote (`edited`).
use crate::agent_models::{frontmatter_model, with_frontmatter_model};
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

/// `text` without its model line. On Codex the header's
/// `model_reasoning_effort` line goes too: the kit writes it with a pinned
/// model and drops it for `inherit`, so the pair is one setting. Only header
/// lines (before the prompt) are dropped, matched whole, never by substring.
pub fn masked(runtime: Runtime, text: &str) -> String {
    match runtime {
        Runtime::Codex => {
            let mut in_header = true;
            text.split_inclusive('\n')
                .filter(|l| {
                    in_header &= !l.starts_with("developer_instructions");
                    let key = l.split('=').next().unwrap_or("").trim();
                    !(in_header && (key == "model" || key == "model_reasoning_effort"))
                })
                .collect()
        }
        _ => with_frontmatter_model(text, None),
    }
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
    fn every_runtime_but_pi_has_an_agent_path() {
        assert_eq!(
            agent_path(Runtime::Codex, "tester").as_deref(),
            Some(".codex/agents/tester.toml")
        );
        assert_eq!(agent_path(Runtime::Pi, "tester"), None);
    }
}
