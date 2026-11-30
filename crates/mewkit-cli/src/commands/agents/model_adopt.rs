//! `mewkit agents model adopt`: record a hand-edited model as the agent's
//! config key, so the file reads `in-sync` and later upgrades treat it as the
//! configured model rather than an edit.
use mewkit_adapters::ScopeKind;
use mewkit_core::agent_model_resolution::{Level, value_check};
use mewkit_core::agent_model_status::Status;

use super::model_rows::{installed_targets, survey};
use super::model_set::{Change, Edit, run};
use super::{AdoptArgs, ConfigLevel};
use crate::failure::{Failure, OK};
use crate::place::Place;

pub fn adopt(args: &AdoptArgs) -> Result<u8, Failure> {
    let place = Place::new(args.scope.global)?;
    let [runtime] = installed_targets(&place, &args.scope.target)?[..] else {
        return Err(Failure::usage(
            "adopt needs exactly one runtime: pass --target <runtime>",
        ));
    };
    let surveys = survey(&place, &[runtime], &args.scope.kit)?;
    let row = surveys[0]
        .rows
        .iter()
        .find(|r| r.agent == args.agent)
        .ok_or_else(|| {
            Failure::usage(format!(
                "{} is not an agent installed for {}",
                args.agent,
                runtime.name()
            ))
        })?;
    if row.status != Status::EditedModel {
        return Err(Failure::usage(format!(
            "{} is {}, not edited-model: adopt records a model line changed by hand; \
             `mewkit agents model explain {} --target {}` says what to do",
            args.agent,
            row.status.as_str(),
            args.agent,
            runtime.name()
        )));
    }
    let value = row
        .in_file
        .clone()
        .ok_or_else(|| Failure::usage(format!("{} has no model line to adopt", args.agent)))?;
    value_check(runtime.name(), &value).map_err(|why| {
        Failure::usage(format!(
            "the hand model `{value}` cannot be recorded for {}: {why}",
            runtime.name()
        ))
    })?;
    let project_place = place.scope.kind == ScopeKind::Project;
    let level = args.level.unwrap_or(if project_place {
        ConfigLevel::Project
    } else {
        ConfigLevel::User
    });
    // Only a project agent key outranks the user agent key adopt would write.
    let outranked =
        level == ConfigLevel::User
            && row.resolution.considered.iter().any(|c| {
                c.level == Level::ProjectAgent && c.value.is_some() && c.unusable.is_none()
            });
    if outranked {
        eprintln!(
            "the project config's agent key decides {} on {}, so a user key would change nothing; \
             nothing written. Run adopt with --scope project, or edit the project config",
            args.agent,
            runtime.name()
        );
        return Ok(OK);
    }
    run(&Edit {
        name: &args.agent,
        change: Change::Set(&value),
        level: Some(level),
        dry_run: args.dry_run,
        yes: false,
        scope: &args.scope,
    })
}
