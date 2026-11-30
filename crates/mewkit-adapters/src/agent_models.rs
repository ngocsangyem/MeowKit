//! Configured agent models as an emitter receives them: one runtime's
//! `agent -> model` map, already resolved by the CLI from the user's config.
//!
//! Emitters stay pure: they never read a config. An empty map is the kit's own
//! pins, byte for byte.
use std::collections::BTreeMap;
use std::path::Path;

pub use mewkit_core::agent_model_resolution::AgentModel;

use crate::contract::EmitError;
use crate::cursor::frontmatter::fields;
use crate::kit_files;
use crate::projection::frontmatter::quoted;

/// Kit agent name -> its configured model, for one runtime.
pub type AgentModels = BTreeMap<String, AgentModel>;

/// No configured model: every agent keeps the kit's pin.
pub static NO_AGENT_MODELS: AgentModels = BTreeMap::new();

/// One agent the kit ships, with the tier it is authored at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitAgent {
    pub name: String,
    pub tier: String,
}

/// The agents in `<kit>/.claude/agents/`, by name. Files without frontmatter
/// (an index beside the agents) are not agents.
pub fn kit_agents(kit_dir: &Path) -> Result<Vec<KitAgent>, EmitError> {
    let dir = kit_dir.join(".claude").join("agents");
    let mut out = Vec::new();
    // A kit with no agents has nothing to configure; an emitter that needs
    // the folder reports its absence itself.
    if !dir.is_dir() {
        return Ok(out);
    }
    for file in kit_files::walk(&dir)? {
        let Some(name) = file.rel.strip_suffix(".md").filter(|n| !n.contains('/')) else {
            continue;
        };
        let Some((pairs, _)) = fields(&kit_files::read_text(&file.abs)?) else {
            continue;
        };
        let tier = pairs
            .into_iter()
            .find(|(k, _)| k == "model")
            .map(|(_, v)| v)
            .unwrap_or_default();
        out.push(KitAgent {
            name: name.to_owned(),
            tier,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// `value` as a YAML frontmatter scalar: bare, unless YAML would read it as
/// something else. A leading indicator (`@role`, `*`), a trailing `:` (a key
/// with no value, which breaks the whole frontmatter) and a word YAML reads as
/// null, a boolean or a number are quoted. `value_check` has already refused
/// whitespace, quotes and backslashes, so the quoted form needs no escaping.
pub fn frontmatter_scalar(value: &str) -> String {
    let indicator = value.starts_with([
        '@', '`', '*', '&', '!', '|', '>', '%', '[', '{', '#', ',', '?', ':', '-',
    ]);
    let not_a_string = matches!(
        value.to_ascii_lowercase().as_str(),
        "~" | "null" | "true" | "false" | "yes" | "no" | "on" | "off" | "y" | "n"
    ) || value.parse::<f64>().is_ok()
        || value.starts_with("0x")
        || value.starts_with("0o")
        || value.starts_with('.');
    if indicator || not_a_string || value.ends_with(':') {
        quoted(value)
    } else {
        value.to_owned()
    }
}

/// `text` with its frontmatter `model:` line set to `value`, or removed when
/// `value` is `None`; a file with no such line gets one before the closing
/// fence. Every other byte is kept.
pub fn with_frontmatter_model(text: &str, value: Option<&str>) -> String {
    // A Windows checkout gives the kit's files CRLF endings; keep whichever the file has.
    let eol = if text.starts_with("---\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let Some(rest) = text.strip_prefix(&format!("---{eol}")) else {
        return text.to_owned();
    };
    let Some(end) = rest.find(&format!("\n---{eol}")).map(|i| i + 1) else {
        return text.to_owned();
    };
    let (front, after) = rest.split_at(end);
    let line = value.map(|v| format!("model: {}{eol}", frontmatter_scalar(v)));
    let mut out = format!("---{eol}");
    let mut replaced = false;
    for l in front.split_inclusive('\n') {
        if !replaced && l.starts_with("model:") {
            replaced = true;
            if let Some(line) = &line {
                out.push_str(line);
            }
        } else {
            out.push_str(l);
        }
    }
    if !replaced && let Some(line) = &line {
        out.push_str(line);
    }
    out.push_str(after);
    out
}

/// The value of `text`'s frontmatter `model:` line, unquoted.
pub fn frontmatter_model(text: &str) -> Option<String> {
    fields(text)?
        .0
        .into_iter()
        .find(|(k, _)| k == "model")
        .map(|(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str = "---\nname: tester\nmodel: sonnet\ntools: Read\n---\n\nBody\n---\n";

    #[test]
    fn the_model_line_is_replaced_in_place_and_nothing_else_moves() {
        assert_eq!(
            with_frontmatter_model(AGENT, Some("claude-opus-5-5")),
            AGENT.replace("model: sonnet", "model: claude-opus-5-5")
        );
        assert_eq!(
            with_frontmatter_model(AGENT, None),
            AGENT.replace("model: sonnet\n", "")
        );
    }

    #[test]
    fn a_file_without_a_model_line_gets_one_at_the_end_of_its_frontmatter() {
        let bare = "---\nname: a\n---\n\nBody\n";
        let written = with_frontmatter_model(bare, Some("@smol"));
        assert_eq!(written, "---\nname: a\nmodel: \"@smol\"\n---\n\nBody\n");
        assert_eq!(frontmatter_model(&written).as_deref(), Some("@smol"));
        assert_eq!(with_frontmatter_model(bare, None), bare);
    }

    #[test]
    fn crlf_endings_are_kept() {
        let text = "---\r\nname: a\r\nmodel: sonnet\r\n---\r\n\r\nBody\r\n";
        assert_eq!(
            with_frontmatter_model(text, Some("opus")),
            "---\r\nname: a\r\nmodel: opus\r\n---\r\n\r\nBody\r\n"
        );
        let bare = "---\r\nname: a\r\n---\r\nBody\r\n";
        assert_eq!(
            with_frontmatter_model(bare, Some("opus")),
            "---\r\nname: a\r\nmodel: opus\r\n---\r\nBody\r\n"
        );
        assert_eq!(frontmatter_model(text).as_deref(), Some("sonnet"));
    }

    #[test]
    fn a_bracketed_id_stays_bare() {
        assert_eq!(
            frontmatter_scalar("claude-opus-5[effort=high]"),
            "claude-opus-5[effort=high]"
        );
        assert_eq!(frontmatter_scalar("*"), "\"*\"");
    }

    #[test]
    fn a_value_yaml_would_misread_is_quoted() {
        for v in ["opus:", "null", "True", "1.5", "42", "0x1f", ".inf", "~"] {
            assert_eq!(frontmatter_scalar(v), format!("\"{v}\""), "{v}");
            let written = with_frontmatter_model(AGENT, Some(v));
            assert_eq!(frontmatter_model(&written).as_deref(), Some(v), "{v}");
        }
        assert_eq!(
            frontmatter_scalar("provider/model:tag"),
            "provider/model:tag"
        );
    }
}
