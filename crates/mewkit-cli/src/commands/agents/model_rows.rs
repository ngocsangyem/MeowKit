//! The status of every installed agent file against its configured model,
//! computed fresh: the kit at the installed version (from the cache), both
//! configs, the bytes on disk and the ownership index's record.
use mewkit_adapters::agent_models::{AgentModel, KitAgent, kit_agents};
use mewkit_adapters::contract::{Kit, Op, OwnershipIndex, Plan, RelPath, Runtime};
use mewkit_adapters::projection::agent_model_field::{agent_path, masked, read_model};
use mewkit_core::agent_model_resolution::Resolution;
use mewkit_core::agent_model_status::{Status, classify};
use serde_json::{Value, json};

use super::super::{emitter_for, parse_targets_at, prepare};
use crate::agent_model_plan::{Configs, load_configs, plan_for, resolve};
use crate::failure::Failure;
use crate::kit_args::{KitArgs, installed_kit_or_fetch};
use crate::place::Place;

/// One installed agent on one runtime.
pub struct Row {
    pub runtime: Runtime,
    pub agent: String,
    pub tier: String,
    pub path: Option<String>,
    /// The model the file on disk names.
    pub in_file: Option<String>,
    /// The model the kit writes there with the current config.
    pub expected_model: Option<String>,
    pub resolution: Resolution,
    pub status: Status,
}

impl Row {
    /// The model this agent should run on, as `list` shows it.
    pub fn resolved(&self) -> String {
        match &self.resolution.model {
            Some(AgentModel::Pin(id)) => id.clone(),
            Some(AgentModel::Inherit) => "inherit".into(),
            None => self.expected_model.clone().unwrap_or_else(|| "-".into()),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "target": self.runtime.name(),
            "agent": self.agent,
            "tier": self.tier,
            "path": self.path,
            "model_in_file": self.in_file,
            "resolved_model": self.resolved(),
            "level": self.resolution.level.as_str(),
            "status": self.status.as_str(),
        })
    }
}

/// One runtime's survey: its rows, and what `apply` needs to write them.
pub struct RuntimeSurvey {
    pub runtime: Runtime,
    pub rows: Vec<Row>,
    pub plan: Plan,
    pub index: OwnershipIndex,
    /// Every agent the kit ships, installed here or not.
    pub kit_agents: Vec<KitAgent>,
    /// Keys in the config that change nothing, with why.
    pub warnings: Vec<String>,
}

/// The installed runtimes `targets` names (all installed ones when empty).
pub fn installed_targets(place: &Place, targets: &[String]) -> Result<Vec<Runtime>, Failure> {
    let installed = place.installed()?;
    if targets.is_empty() {
        return Ok(installed);
    }
    let wanted = parse_targets_at(targets, Some(place.scope.kind))?;
    if let Some(r) = wanted.iter().find(|r| !installed.contains(r)) {
        return Err(Failure::failed(format!(
            "{} is not installed {}; run `mewkit init --target {}` first",
            r.name(),
            place.label(),
            r.name()
        )));
    }
    Ok(wanted)
}

/// The kit `index` was installed from, from the cache; a named kit when the
/// flags give one (a `--kit-dir` install is never cached).
fn installed_kit(place: &Place, index: &OwnershipIndex, flags: &KitArgs) -> Result<Kit, Failure> {
    if flags.kit_dir.is_some() || flags.kit_archive.is_some() || flags.kit_version.is_some() {
        return flags.resolve(place, false);
    }
    installed_kit_or_fetch(place, index, false).ok_or_else(|| {
        Failure::failed(format!(
            "kit {} is not in the cache, so the expected agent files cannot be computed; \
             run `mewkit upgrade --check` to fetch it (a --kit-dir install: pass the same --kit-dir)",
            index.kit_version
        ))
    })
}

fn row(
    place: &Place,
    runtime: Runtime,
    agent: &KitAgent,
    configs: &Configs,
    plan: &Plan,
    index: &OwnershipIndex,
) -> Option<Row> {
    let resolution = resolve(runtime, agent, configs);
    let path = agent_path(runtime, &agent.name);
    let no_field = matches!(runtime, Runtime::Grok | Runtime::Pi);
    let expected = path.as_deref().and_then(|p| {
        plan.ops.iter().find_map(|op| match op {
            Op::WriteFile { path, bytes, .. } if path.as_str() == p => Some(bytes.clone()),
            _ => None,
        })
    });
    let disk = path
        .as_deref()
        .and_then(|p| RelPath::new(p).ok())
        .and_then(|p| std::fs::read(place.scope.resolve(&p)).ok());
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mask = |b: &[u8]| masked(runtime, &text(b));
    let status = match &expected {
        Some(expected) => classify(
            no_field,
            disk.as_deref(),
            expected,
            path.as_deref()
                .and_then(|p| index.paths.get(p))
                .map(String::as_str),
            mask,
        ),
        None if no_field => Status::NoField,
        // Left out by the install's pack selection: not this runtime's agent.
        None => return None,
    };
    Some(Row {
        runtime,
        agent: agent.name.clone(),
        tier: agent.tier.clone(),
        in_file: disk.as_deref().and_then(|b| read_model(runtime, &text(b))),
        expected_model: expected
            .as_deref()
            .and_then(|b| read_model(runtime, &text(b))),
        path,
        resolution,
        status,
    })
}

/// Survey every runtime in `runtimes`.
pub fn survey(
    place: &Place,
    runtimes: &[Runtime],
    flags: &KitArgs,
) -> Result<Vec<RuntimeSurvey>, Failure> {
    let configs = load_configs(place);
    let mut out = Vec::new();
    for &runtime in runtimes {
        let index = place
            .index(runtime)?
            .ok_or_else(|| Failure::failed(format!("{} is not installed here", runtime.name())))?;
        let kit = installed_kit(place, &index, flags)?;
        let agents = kit_agents(&kit.dir)?;
        let plan = prepare(place, emitter_for(runtime)?, &kit, &index.packs)?;
        let rows = agents
            .iter()
            .filter_map(|a| row(place, runtime, a, &configs, &plan, &index))
            .collect();
        out.push(RuntimeSurvey {
            runtime,
            rows,
            warnings: plan_for(runtime, &agents, &configs).warnings,
            plan,
            index,
            kit_agents: agents,
        });
    }
    Ok(out)
}
