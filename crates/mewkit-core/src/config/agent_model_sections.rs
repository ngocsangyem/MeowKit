//! The per-runtime model sections: `codexModels:`, `cursorModels:` and the
//! rest, each a section whose child keys are a tier name or an agent name.
//!
//! They are the second dynamic key family beside the observer toggles. The
//! child keys cannot be a fixed list: an agent name is any key-shaped word,
//! and a config must not be refused because it names an agent a profile left
//! uninstalled — a refused config blocks every hook. So the loaders admit any
//! key-shaped child holding a string, and what a value means is decided later,
//! per runtime, by `crate::agent_model_resolution`.
//!
//! `codexEfforts` and `ompEfforts` are reserved for a later reasoning-effort
//! family with the same child-key rule; they are not legal keys yet.

use super::key_surface::{KeySpec, ValueKind};

/// Section name -> the `--target` name of the runtime it configures. Grok and
/// Pi have no per-agent model field; their sections are recognised so a key in
/// them is reported with that reason instead of refused as an unknown key.
pub const MODEL_SECTIONS: &[(&str, &str)] = &[
    ("claudeCodeModels", "claude-code"),
    ("codexModels", "codex"),
    ("cursorModels", "cursor"),
    ("ompModels", "omp"),
    ("antigravityModels", "antigravity"),
    ("grokModels", "grok"),
    ("piModels", "pi"),
];

/// The authored model tiers. A child key with one of these names configures
/// every agent of that tier, so no agent may be named like one.
pub const TIERS: &[&str] = &["haiku", "sonnet", "opus", "fable"];

/// The value meaning "write no pin; the session's model applies". Reserved as
/// an agent name for the same reason as the tiers.
pub const INHERIT: &str = "inherit";

/// One commented example per section for the config stub.
pub const SECTION_EXAMPLES: &[(&str, &str, &str)] = &[
    ("claudeCodeModels", "haiku", "sonnet"),
    ("codexModels", "haiku", "gpt-6-luna"),
    ("cursorModels", "opus", "claude-opus-5[effort=high]"),
    ("ompModels", "sonnet", "anthropic/claude-sonnet-5"),
    ("antigravityModels", "opus", "pro"),
];

/// The runtime a section configures.
pub fn section_runtime(section: &str) -> Option<&'static str> {
    MODEL_SECTIONS
        .iter()
        .find(|(name, _)| *name == section)
        .map(|(_, runtime)| *runtime)
}

/// The section that configures `runtime`.
pub fn section_for(runtime: &str) -> Option<&'static str> {
    MODEL_SECTIONS
        .iter()
        .find(|(_, r)| *r == runtime)
        .map(|(name, _)| *name)
}

/// `^[A-Za-z][A-Za-z0-9_-]*$`: a child key, which is one level deep so it
/// holds no dot.
fn is_child_shaped(child: &str) -> bool {
    let mut chars = child.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The spec of `key` when it is `<model section>.<child>`: always a string.
pub fn model_section_key(key: &str) -> Option<KeySpec> {
    let (section, child) = key.split_once('.')?;
    (section_runtime(section).is_some() && is_child_shaped(child)).then_some(KeySpec {
        kind: ValueKind::String,
        allowed: None,
    })
}

/// True for a name an agent may not have, because a child key with it would
/// be ambiguous.
pub fn is_reserved_agent_name(name: &str) -> bool {
    TIERS.contains(&name) || name == INHERIT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_section_child_is_a_string_key() {
        for key in [
            "codexModels.haiku",
            "cursorModels.code-reviewer",
            "piModels.x_1",
        ] {
            assert_eq!(
                model_section_key(key).map(|s| s.kind),
                Some(ValueKind::String),
                "{key}"
            );
        }
        for key in [
            "codexModels",
            "codexEfforts.haiku",
            "codexModels.1x",
            "budget.cap",
        ] {
            assert!(model_section_key(key).is_none(), "{key}");
        }
    }

    #[test]
    fn every_section_names_a_distinct_runtime() {
        let mut runtimes: Vec<_> = MODEL_SECTIONS.iter().map(|(_, r)| *r).collect();
        runtimes.dedup();
        assert_eq!(runtimes.len(), 7);
        assert_eq!(section_for("codex"), Some("codexModels"));
    }
}
