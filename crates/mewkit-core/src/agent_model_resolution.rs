//! Which model one installed agent runs on for one runtime, and which config
//! level decided it.
//!
//! Pure: the caller loads the configs and passes them in, so projection, the
//! read verbs and the doctor row all answer from the same function. Nothing is
//! stored; the answer is recomputed from kit + config every time.
//!
//! Order, first usable answer wins: project agent key, user agent key, project
//! tier key, user tier key, then the kit's own pin. It is the config module's
//! one project-over-user order. A value the runtime cannot use is skipped with
//! its reason and the next level answers, so one bad value never blocks an
//! install.
use crate::config::ConfigValues;
use crate::config::agent_model_sections::{INHERIT, TIERS, section_for};

/// The level that decided an agent's model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    ProjectAgent,
    UserAgent,
    ProjectTier,
    UserTier,
    Kit,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProjectAgent => "project-agent",
            Self::UserAgent => "user-agent",
            Self::ProjectTier => "project-tier",
            Self::UserTier => "user-tier",
            Self::Kit => "kit",
        }
    }
}

/// A configured model for an agent file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentModel {
    /// Write this id in the agent's model field.
    Pin(String),
    /// Write no pin: the session's model applies.
    Inherit,
}

/// One config level as it was read, for `explain`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Considered {
    pub level: Level,
    /// The dotted config key this level reads, e.g. `codexModels.haiku`.
    pub key: String,
    /// `None`: the key is not set at this level.
    pub value: Option<String>,
    /// Why the value cannot be used here, when it cannot.
    pub unusable: Option<String>,
}

/// The answer for one agent on one runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    /// `None` at level [`Level::Kit`]: leave the projection as the kit writes it.
    pub model: Option<AgentModel>,
    pub level: Level,
    /// The four config levels, in precedence order.
    pub considered: Vec<Considered>,
}

/// Characters that would let a value escape the scalar it is written into:
/// quotes, a backslash, and any whitespace or control character.
fn unsafe_char(value: &str) -> Option<char> {
    value
        .chars()
        .find(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\'))
}

/// `Ok(())` when `runtime` can write `value` in an agent's model field, or the
/// reason it cannot.
pub fn value_check(runtime: &str, value: &str) -> Result<(), String> {
    if matches!(runtime, "grok" | "pi") {
        return Err("this runtime has no per-agent model field".into());
    }
    if value.is_empty() {
        return Err("the value is empty".into());
    }
    if let Some(c) = unsafe_char(value) {
        return Err(format!(
            "the value contains {c:?}, which a model id cannot hold"
        ));
    }
    if value == INHERIT {
        return Ok(());
    }
    match runtime {
        "claude-code" => Ok(()),
        "codex" | "cursor" if TIERS.contains(&value) => Err(format!(
            "`{value}` is a tier, not a model id for this runtime"
        )),
        "codex" | "cursor" => Ok(()),
        "omp" if value.contains(',') => {
            Err("OMP reads a comma as a list of models; give one model".into())
        }
        "omp" if value.starts_with('@') || value.contains('/') => Ok(()),
        "omp" => Err("OMP takes `provider/model` or `@role`".into()),
        "antigravity" if matches!(value, "flash" | "pro") => Ok(()),
        "antigravity" => Err("Antigravity takes `inherit`, `flash` or `pro`".into()),
        _ => Err(format!("`{runtime}` is not a runtime the kit installs")),
    }
}

/// Which model `agent` (authored at `tier`) runs on for `runtime`. Pass an
/// empty `project` for a global install: a project file must not steer an
/// install in the home directory.
pub fn resolve_agent_model(
    runtime: &str,
    agent: &str,
    tier: &str,
    project: &ConfigValues,
    user: &ConfigValues,
) -> Resolution {
    let section = section_for(runtime).unwrap_or("");
    let agent_key = format!("{section}.{agent}");
    let tier_key = format!("{section}.{tier}");
    let levels = [
        (Level::ProjectAgent, project, &agent_key),
        (Level::UserAgent, user, &agent_key),
        (Level::ProjectTier, project, &tier_key),
        (Level::UserTier, user, &tier_key),
    ];
    let mut considered = Vec::with_capacity(levels.len());
    let mut decided: Option<(Level, AgentModel)> = None;
    for (level, values, key) in levels {
        let value = values.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        let unusable = value.as_deref().and_then(|v| value_check(runtime, v).err());
        if decided.is_none()
            && unusable.is_none()
            && let Some(v) = value.as_deref()
        {
            let model = if v == INHERIT {
                AgentModel::Inherit
            } else {
                AgentModel::Pin(v.to_owned())
            };
            decided = Some((level, model));
        }
        considered.push(Considered {
            level,
            key: key.clone(),
            value,
            unusable,
        });
    }
    let (level, model) = match decided {
        Some((level, model)) => (level, Some(model)),
        None => (Level::Kit, None),
    };
    Resolution {
        model,
        level,
        considered,
    }
}

#[cfg(test)]
#[path = "agent_model_resolution_tests.rs"]
mod tests;
