//! `mewkit agents model apply`: the agent slice of an install at the
//! installed kit version. Pending files are written; hand-edited model lines
//! only after confirmation; files edited beyond the model line never.
//!
//! The write goes through the same executor as `init` and `upgrade`, so it
//! takes the scope lock, backs up every file it replaces and updates the
//! ownership index; a plan with only these writes removes nothing.
use mewkit_adapters::contract::{Op, written_hashes};
use mewkit_core::agent_model_status::Status;
use mewkit_core::exec::ExecOptions;
use mewkit_core::fsx::{RelPath, sha256_hex};
use serde_json::json;

use super::super::{Job, emitter_for, run_jobs};
use super::ApplyArgs;
use super::model_rows::{RuntimeSurvey, installed_targets, survey};
use crate::failure::{FAILED, Failure, OK};
use crate::place::Place;
use crate::prompt::{Ask, Flag, default_prompt, is_interactive};

/// The agent paths of `surveys` with `status`, for the agents asked about
/// (every agent when `agents` is `None`).
fn paths(surveys: &[RuntimeSurvey], status: Status, agents: Option<&[String]>) -> Vec<String> {
    surveys
        .iter()
        .flat_map(|s| &s.rows)
        .filter(|r| r.status == status && agents.is_none_or(|a| a.contains(&r.agent)))
        .filter_map(|r| r.path.clone())
        .collect()
}

/// How `apply` runs: shared by `apply` itself and by `set` and `reset`.
pub struct ApplyRun {
    pub yes: bool,
    pub dry_run: bool,
    pub json: bool,
}

pub fn run(args: &ApplyArgs) -> Result<u8, Failure> {
    let place = Place::new(args.scope.global)?;
    let targets = installed_targets(&place, &args.scope.target)?;
    let surveys = survey(&place, &targets, &args.scope.kit)?;
    let agents = args.agent.clone().map(|a| vec![a]);
    if let Some(a) = &args.agent
        && !surveys.iter().flat_map(|s| &s.rows).any(|r| &r.agent == a)
    {
        return Err(Failure::usage(format!(
            "{a} is not an installed agent; `mewkit agents model list` lists them"
        )));
    }
    let how = ApplyRun {
        yes: args.yes,
        dry_run: args.dry_run,
        json: args.scope.json,
    };
    apply(&place, surveys, agents.as_deref(), &how)
}

/// Write the pending files (and, when confirmed, the edited-model files) of
/// `agents` among `surveys`.
pub fn apply(
    place: &Place,
    surveys: Vec<RuntimeSurvey>,
    agents: Option<&[String]>,
    args: &ApplyRun,
) -> Result<u8, Failure> {
    let pending = paths(&surveys, Status::Pending, agents);
    let edited_model = paths(&surveys, Status::EditedModel, agents);
    let edited = paths(&surveys, Status::Edited, agents);

    let mut replace = args.yes;
    if !edited_model.is_empty() && !replace && !args.dry_run {
        if !is_interactive() {
            report_unconfirmed(args.json, &edited_model, &edited);
            return Ok(FAILED);
        }
        let message = format!(
            "Replace the hand-edited model line in {} file(s) ({})? Each is backed up first.",
            edited_model.len(),
            edited_model.join(", ")
        );
        replace = default_prompt().confirm(&Ask::new(&message, Flag::new("--yes")), false)?;
    }
    // In sync on disk but recorded with other bytes (after `adopt`, or a hand
    // edit that now matches the config): the executor re-records them unchanged,
    // so the next upgrade sees a clean file.
    let restamp: Vec<String> = surveys
        .iter()
        .flat_map(|s| s.rows.iter().map(move |r| (s, r)))
        .filter(|(_, r)| r.status == Status::InSync && agents.is_none_or(|a| a.contains(&r.agent)))
        .filter_map(|(s, r)| {
            let path = r.path.clone()?;
            let disk = std::fs::read(place.scope.resolve(&RelPath::new(&path).ok()?)).ok()?;
            (s.index.paths.get(&path) != Some(&sha256_hex(&disk))).then_some(path)
        })
        .collect();
    let mut chosen = pending.clone();
    chosen.extend(restamp);
    if replace || args.dry_run {
        chosen.extend(edited_model.iter().cloned());
    }
    for path in &edited {
        eprintln!("note: {path} was changed beyond its model line, so it is left as it is");
    }
    if !replace && !args.dry_run {
        for path in &edited_model {
            eprintln!("note: {path} has a hand-edited model line; kept (pass --yes to replace it)");
        }
    }
    if chosen.is_empty() {
        if args.json {
            println!("{}", json!({ "written": [], "edited": edited }));
        } else {
            println!("nothing written: no agent file is pending");
        }
        return Ok(OK);
    }

    let mut jobs = Vec::new();
    for s in surveys {
        let mut plan = s.plan;
        plan.ops.retain(
            |op| matches!(op, Op::WriteFile { path, .. } if chosen.contains(&path.to_string())),
        );
        plan.notices.clear();
        if plan.ops.is_empty() {
            continue;
        }
        let hashes = written_hashes(&plan);
        jobs.push(Job {
            e: emitter_for(s.runtime)?,
            plan,
            index: s.index,
            hashes,
            merge_base: None,
            agent_merges: Default::default(),
        });
    }
    let opts = ExecOptions {
        dry_run: args.dry_run,
        // Only pending files and the confirmed edited-model files are in the plan.
        force: replace,
    };
    run_jobs(place, jobs, opts, args.json)?;
    Ok(OK)
}

fn report_unconfirmed(json: bool, need: &[String], edited: &[String]) {
    if json {
        println!(
            "{}",
            json!({ "written": [], "need_confirmation": need, "edited": edited })
        );
    } else {
        eprintln!(
            "these agent files have a hand-edited model line and this session has no terminal to \
             confirm in, so nothing was written: {}. Re-run with --yes to replace them (each is \
             backed up first), or --dry-run to see the plan.",
            need.join(", ")
        );
    }
}
