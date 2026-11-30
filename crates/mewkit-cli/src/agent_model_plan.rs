//! The configured agent models one runtime gets here: both configs loaded,
//! each kit agent resolved, and a warning for every key that changes nothing.
//!
//! The emitters receive only the resolved `agent -> model` map; the config is
//! read here, so the adapters crate stays pure.
use std::collections::BTreeSet;

use mewkit_adapters::ScopeKind;
use mewkit_adapters::agent_models::{AgentModels, KitAgent};
use mewkit_adapters::contract::Runtime;
use mewkit_core::agent_model_resolution::{Resolution, resolve_agent_model};
use mewkit_core::config::agent_model_sections::{TIERS, section_for};
use mewkit_core::config::{
    ConfigScope, ConfigValues, home_dir, load_config_file, observer_names, project_config_path,
    user_config_path,
};

use crate::place::Place;

/// The two config levels as the resolution reads them.
#[derive(Default)]
pub struct Configs {
    pub project: ConfigValues,
    pub user: ConfigValues,
    /// A config that could not be loaded, by message: its model keys are not
    /// applied, and the run says so.
    pub failures: Vec<String>,
}

/// Both configs for `place`. A global install reads the user config only: a
/// project file must not steer an install in the home directory.
pub fn load_configs(place: &Place) -> Configs {
    let names = observer_names(&place.scope.root);
    let mut out = Configs::default();
    let project = (place.scope.kind == ScopeKind::Project).then(|| {
        (
            project_config_path(&place.scope.root),
            ConfigScope::ProjectConfig,
        )
    });
    let user = home_dir().map(|h| (user_config_path(&h), ConfigScope::UserConfig));
    for (file, scope) in [project, user].into_iter().flatten() {
        match load_config_file(&file, &names, scope) {
            Ok(loaded) => match scope {
                ConfigScope::ProjectConfig => out.project = loaded.values,
                ConfigScope::UserConfig => out.user = loaded.values,
            },
            Err(failure) => out.failures.push(format!(
                "agent models from {} not applied: {}",
                file.display(),
                failure.message
            )),
        }
    }
    out
}

/// What one runtime gets: the map for its emitter and the warnings to print.
#[derive(Default)]
pub struct RuntimePlan {
    pub models: AgentModels,
    pub warnings: Vec<String>,
}

/// One agent's resolution on `runtime`.
pub fn resolve(runtime: Runtime, agent: &KitAgent, configs: &Configs) -> Resolution {
    resolve_agent_model(
        runtime.name(),
        &agent.name,
        &agent.tier,
        &configs.project,
        &configs.user,
    )
}

/// The section keys set in either config for `runtime`, with the file each
/// came from.
fn section_keys<'a>(section: &str, configs: &'a Configs) -> Vec<(&'a str, &'static str)> {
    let prefix = format!("{section}.");
    let in_file = |values: &'a ConfigValues, scope: ConfigScope| {
        values
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(move |(k, _)| (k, scope.as_str()))
            .collect::<Vec<_>>()
    };
    let mut keys = in_file(&configs.project, ConfigScope::ProjectConfig);
    keys.extend(in_file(&configs.user, ConfigScope::UserConfig));
    keys
}

/// The resolved map and warnings for `runtime` over the kit's `agents`.
pub fn plan_for(runtime: Runtime, agents: &[KitAgent], configs: &Configs) -> RuntimePlan {
    let mut out = RuntimePlan {
        warnings: configs.failures.clone(),
        ..RuntimePlan::default()
    };
    let Some(section) = section_for(runtime.name()) else {
        return out;
    };
    let keys = section_keys(section, configs);
    if matches!(runtime, Runtime::Grok | Runtime::Pi) {
        for (key, file) in keys {
            out.warnings.push(format!(
                "{key} in the {file} changes nothing: this runtime has no per-agent model field; remove it"
            ));
        }
        return out;
    }
    let names: BTreeSet<&str> = agents.iter().map(|a| a.name.as_str()).collect();
    for (key, file) in &keys {
        let child = &key[section.len() + 1..];
        if !TIERS.contains(&child) && !names.contains(child) {
            out.warnings.push(format!(
                "{key} in the {file} names neither a tier nor an agent the kit ships for {}; check the spelling",
                runtime.name()
            ));
        }
    }
    let mut reported = BTreeSet::new();
    for agent in agents {
        let resolution = resolve(runtime, agent, configs);
        for c in &resolution.considered {
            let (Some(value), Some(why)) = (&c.value, &c.unusable) else {
                continue;
            };
            let file = match c.level.as_str() {
                l if l.starts_with("project") => "project config",
                _ => "user config",
            };
            if reported.insert((c.key.clone(), file)) {
                out.warnings.push(format!(
                    "{} = {value} in the {file} is not used: {why}",
                    c.key
                ));
            }
        }
        if let Some(model) = resolution.model {
            out.models.insert(agent.name.clone(), model);
        }
    }
    out
}

#[cfg(test)]
#[path = "agent_model_plan_tests.rs"]
mod tests;
