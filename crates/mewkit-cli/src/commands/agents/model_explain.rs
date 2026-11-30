//! `mewkit agents model explain <agent> --target <runtime>`: every config
//! level for one agent, the deciding one marked.
use mewkit_core::agent_model_resolution::Level;
use mewkit_core::agent_model_status::Status;
use serde_json::json;

use super::ExplainArgs;
use super::model_rows::{Row, installed_targets, survey};
use crate::failure::{Failure, OK};
use crate::place::Place;

/// The command that moves `row` toward in-sync, when one does.
fn next_step(row: &Row) -> Option<String> {
    let target = row.runtime.name();
    let agent = &row.agent;
    match row.status {
        Status::Pending => Some(format!(
            "mewkit agents model apply {agent} --target {target}"
        )),
        Status::EditedModel => Some(format!(
            "mewkit agents model adopt {agent} --target {target} (keeps the hand-edited model, in the config), or apply {agent} --target {target} --yes (replaces it, after a backup)"
        )),
        Status::Edited => Some(format!(
            "the file was changed beyond its model line, so nothing writes it; edit its model line yourself, or `mewkit upgrade --target {target} --force` to take the kit's file"
        )),
        Status::Absent => Some(format!("mewkit upgrade --target {target}")),
        Status::InSync | Status::NoField => None,
    }
}

pub fn run(args: &ExplainArgs) -> Result<u8, Failure> {
    let place = Place::new(args.scope.global)?;
    let targets = installed_targets(&place, &args.scope.target)?;
    let [runtime] = targets.as_slice() else {
        return Err(Failure::usage(
            "explain needs exactly one runtime: pass --target <runtime>",
        ));
    };
    let surveys = survey(&place, &[*runtime], &args.scope.kit)?;
    let row = surveys
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.agent == args.agent)
        .ok_or_else(|| {
            Failure::usage(format!(
                "{} is not an agent installed for {}; `mewkit agents model list --target {}` lists them",
                args.agent,
                runtime.name(),
                runtime.name()
            ))
        })?;
    let next = next_step(row);
    if args.scope.json {
        let levels: Vec<_> = row
            .resolution
            .considered
            .iter()
            .map(|c| {
                json!({
                    "level": c.level.as_str(),
                    "key": c.key,
                    "value": c.value,
                    "unusable": c.unusable,
                    "decided": c.level == row.resolution.level,
                })
            })
            .collect();
        let mut doc = row.to_json();
        doc["levels"] = json!(levels);
        doc["next"] = json!(next);
        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
        return Ok(OK);
    }
    println!("{} on {} ({} tier):", row.agent, runtime.name(), row.tier);
    for c in &row.resolution.considered {
        let mark = if c.level == row.resolution.level {
            "→"
        } else {
            " "
        };
        let value = match (&c.value, &c.unusable) {
            (None, _) => "not set".to_string(),
            (Some(v), None) => v.clone(),
            (Some(v), Some(why)) => format!("{v} (not used: {why})"),
        };
        println!("  {mark} {:13} {:32} {value}", c.level.as_str(), c.key);
    }
    let kit_mark = if row.resolution.level == Level::Kit {
        "→"
    } else {
        " "
    };
    println!(
        "  {kit_mark} {:13} {:32} {}",
        "kit",
        "(the kit's pin)",
        row.expected_model
            .as_deref()
            .filter(|_| kit_mark == "→")
            .unwrap_or("-")
    );
    println!(
        "  model in file: {}",
        row.in_file.as_deref().unwrap_or("(none)")
    );
    println!("  status: {}", row.status.as_str());
    if let Some(next) = next {
        println!("  next: {next}");
    }
    if matches!(
        row.resolution.level,
        Level::ProjectAgent | Level::ProjectTier
    ) {
        println!("  decided by the project config: a user key does not outrank it");
    }
    Ok(OK)
}
