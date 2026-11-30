//! `mewkit agents model set|reset`: change one key of a runtime's model
//! section in the project or user config, then `apply` for the agents it
//! concerns.
//!
//! The config is edited line by line (comments kept), the result is loaded
//! with the same rules as the real file before it replaces it, and the old
//! file is backed up under the scope lock first.
use std::path::PathBuf;

use mewkit_adapters::ScopeKind;
use mewkit_adapters::contract::Runtime;
use mewkit_core::agent_model_resolution::value_check;
use mewkit_core::backup;
use mewkit_core::config::agent_model_sections::{TIERS, model_section_key, section_for};
use mewkit_core::config::section_leaf_writer::set_leaf;
use mewkit_core::config::{
    ConfigScope, home_dir, load_config_source, observer_names, project_config_path,
    user_config_path,
};
use mewkit_core::fsx::RelPath;
use mewkit_core::layout::Layout;

use super::super::emitter_for;
use super::config_file_write::{take_locks, write_config};
use super::model_apply::{ApplyRun, apply};
use super::model_rows::{installed_targets, survey};
use super::{ConfigLevel, Scope};
use crate::failure::{Failure, OK};
use crate::place::Place;

/// What to do to the key: set it to a value, or remove it.
pub enum Change<'a> {
    Set(&'a str),
    Reset,
}

/// One `set` or `reset` call.
pub struct Edit<'a> {
    pub name: &'a str,
    pub change: Change<'a>,
    pub level: Option<ConfigLevel>,
    pub dry_run: bool,
    pub yes: bool,
    pub scope: &'a Scope,
}

fn config_file(place: &Place, level: ConfigLevel) -> Result<(PathBuf, ConfigScope), Failure> {
    Ok(match level {
        ConfigLevel::Project => (
            project_config_path(&place.scope.root),
            ConfigScope::ProjectConfig,
        ),
        ConfigLevel::User => {
            let home = home_dir().ok_or_else(|| {
                Failure::failed("cannot find your home directory: HOME is not set")
            })?;
            (user_config_path(&home), ConfigScope::UserConfig)
        }
    })
}

fn one_runtime(place: &Place, scope: &Scope) -> Result<Runtime, Failure> {
    match installed_targets(place, &scope.target)?.as_slice() {
        [runtime] => Ok(*runtime),
        _ => Err(Failure::usage(
            "this verb needs exactly one runtime: pass --target <runtime>",
        )),
    }
}

pub fn run(edit: &Edit) -> Result<u8, Failure> {
    let place = Place::new(edit.scope.global)?;
    let project_place = place.scope.kind == ScopeKind::Project;
    let level = edit.level.unwrap_or(if project_place {
        ConfigLevel::Project
    } else {
        ConfigLevel::User
    });
    if level == ConfigLevel::Project && !project_place {
        return Err(Failure::usage(
            "--global reads only the user config: drop --scope project, or run in the project",
        ));
    }
    let runtime = one_runtime(&place, edit.scope)?;
    let name = edit.name;
    let section = section_for(runtime.name())
        .ok_or_else(|| Failure::usage(format!("{} has no model section", runtime.name())))?;
    let key = format!("{section}.{name}");
    if model_section_key(&key).is_none() {
        return Err(Failure::usage(format!(
            "{name} is not a valid key under {section}"
        )));
    }
    if let Change::Set(value) = edit.change {
        value_check(runtime.name(), value).map_err(|why| {
            Failure::usage(format!(
                "{value} cannot be used on {}: {why}; nothing written",
                runtime.name()
            ))
        })?;
    }

    let surveys = survey(&place, &[runtime], &edit.scope.kit)?;
    let is_tier = TIERS.contains(&name);
    if !is_tier && !surveys[0].kit_agents.iter().any(|a| a.name == name) {
        return Err(Failure::usage(format!(
            "{name} is neither a tier ({}) nor an agent the kit ships",
            TIERS.join(", ")
        )));
    }
    if !is_tier && !surveys[0].rows.iter().any(|r| r.agent == name) {
        eprintln!(
            "warning: {name} is not installed for {}; the key takes effect when it is",
            runtime.name()
        );
    }

    let (file, config_scope) = config_file(&place, level)?;
    let exec = place.exec_scope(emitter_for(runtime)?);
    // Read, edit and write under the locks, so a concurrent write in between
    // is never lost. A dry run writes nothing and takes none.
    let locks = if edit.dry_run {
        Vec::new()
    } else {
        take_locks(&exec.lock_file.under(&exec.root), level, &file)?
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            return Err(Failure::failed(format!(
                "cannot read {}: {e}",
                file.display()
            )));
        }
    };
    let value = match edit.change {
        Change::Set(v) => Some(v),
        Change::Reset => None,
    };
    let new = set_leaf(&text, section, name, value);
    if new == text {
        // Still apply: a run whose apply stopped (an edited-model file without
        // --yes) wrote the config, and its re-run must reach the agent files.
        match value {
            Some(v) => eprintln!("{key} is already {v} in {}", file.display()),
            None => eprintln!(
                "nothing to reset in {}: {key} is not set there",
                file.display()
            ),
        }
        if edit.dry_run {
            return Ok(OK);
        }
    } else {
        load_config_source(
            &new,
            &file,
            &observer_names(&place.scope.root),
            config_scope,
        )
        .map_err(|f| {
            Failure::failed(format!(
                "the edited config would not load, so nothing was written: {}",
                f.message
            ))
        })?;
        let what = match value {
            Some(v) => format!("{key}: {v}"),
            None => format!("remove {key}"),
        };
        let committed = if level == ConfigLevel::Project {
            " (a committed file: teammates get it)"
        } else {
            ""
        };
        if edit.dry_run {
            eprintln!(
                "would write {what} to {}{committed}; nothing written",
                file.display()
            );
            return Ok(OK);
        }

        let dir = file
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let rel = RelPath::new("config.yaml")?;
        let saved = backup::take(
            &Layout::at(&dir),
            &[&rel],
            &exec.backups_dir.under(&exec.root),
        )
        .map_err(|e| Failure::failed(format!("cannot back up {}: {e}", file.display())))?;
        write_config(&file, level, &new)?;
        let backup_note = saved
            .map(|d| format!("; backup in {}", d.display()))
            .unwrap_or_default();
        eprintln!("wrote {what} to {}{committed}{backup_note}", file.display());
    }
    // `apply` takes the scope lock itself.
    drop(locks);

    // Re-read with the new config: which agents it concerns, and who decides them.
    let surveys = survey(&place, &[runtime], &edit.scope.kit)?;
    let agents: Vec<String> = surveys[0]
        .rows
        .iter()
        .filter(|r| {
            if is_tier {
                r.tier == name
            } else {
                r.agent == name
            }
        })
        .map(|r| r.agent.clone())
        .collect();
    for row in surveys[0].rows.iter().filter(|r| agents.contains(&r.agent)) {
        let decided_by_project = row.resolution.level.as_str().starts_with("project");
        if level == ConfigLevel::User && decided_by_project {
            eprintln!(
                "note: the project config still decides {} ({}); a user key does not outrank it",
                row.agent,
                row.resolution.level.as_str()
            );
        }
    }
    let how = ApplyRun {
        yes: edit.yes,
        dry_run: false,
        json: edit.scope.json,
    };
    apply(&place, surveys, Some(&agents), &how)
}
