//! `mewkit agents model list`: one row per installed agent per runtime.
use mewkit_core::agent_model_status::Status;
use serde_json::{Value, json};

use super::ListArgs;
use super::model_rows::{installed_targets, survey};
use crate::failure::{Failure, OK};
use crate::place::Place;

pub fn run(args: &ListArgs) -> Result<u8, Failure> {
    let place = Place::new(args.scope.global)?;
    let targets = installed_targets(&place, &args.scope.target)?;
    let surveys = survey(&place, &targets, &args.scope.kit)?;
    if args.scope.json {
        let doc: Vec<Value> = surveys
            .iter()
            .map(|s| {
                json!({
                    "target": s.runtime.name(),
                    "scope": place.label(),
                    "agents": s.rows.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                    "warnings": s.warnings,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
        return Ok(OK);
    }
    if surveys.is_empty() {
        println!("no runtime is installed {}", place.label());
    }
    for s in &surveys {
        println!("{} ({}):", s.runtime.name(), place.label());
        let width = s.rows.iter().map(|r| r.agent.len()).max().unwrap_or(0);
        for r in &s.rows {
            println!(
                "  {:width$}  {:6}  {:28}  {:13}  {}",
                r.agent,
                r.tier,
                r.resolved(),
                r.resolution.level.as_str(),
                r.status.as_str(),
            );
        }
        for r in s.rows.iter().filter(|r| r.status == Status::EditedModel) {
            println!(
                "  note: {} has a hand-edited model: `mewkit agents model adopt {} --target {}` keeps it, `apply --yes` replaces it",
                r.agent,
                r.agent,
                s.runtime.name()
            );
        }
        for w in &s.warnings {
            println!("  note: {w}");
        }
    }
    Ok(OK)
}
