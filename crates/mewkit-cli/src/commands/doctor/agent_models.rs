//! The `agent models` row: whether every installed agent file has the model
//! the config resolves, and which config keys change nothing.
use mewkit_core::agent_model_status::Status as AgentStatus;

use super::{Check, Status};
use crate::commands::agents::model_rows::survey;
use crate::kit_args::KitArgs;
use crate::place::Place;

const NAME: &str = "agent models";

pub fn check(place: &Place) -> Check {
    let installed = match place.installed() {
        Ok(installed) if !installed.is_empty() => installed,
        _ => return Check::new(NAME, Status::Ok, "no runtime installed here"),
    };
    let surveys = match survey(place, &installed, &KitArgs::default()) {
        Ok(surveys) => surveys,
        Err(failure) => {
            return Check::new(
                NAME,
                Status::Warn,
                format!("not checked: {}", failure.message),
            );
        }
    };
    let count = |status| {
        surveys
            .iter()
            .flat_map(|s| &s.rows)
            .filter(|r| r.status == status)
            .count()
    };
    let pending = count(AgentStatus::Pending);
    let edited_model = count(AgentStatus::EditedModel);
    let warnings: Vec<&String> = surveys.iter().flat_map(|s| &s.warnings).collect();
    if pending == 0 && edited_model == 0 && warnings.is_empty() {
        return Check::new(
            NAME,
            Status::Ok,
            "every agent file has its configured model",
        );
    }
    let mut detail = Vec::new();
    if pending + edited_model > 0 {
        detail.push(format!(
            "{pending} pending, {edited_model} with a hand-edited model; run `mewkit agents model list`, then `apply` (or `adopt` to keep a hand-edited model)"
        ));
    }
    detail.extend(warnings.into_iter().cloned());
    Check::new(NAME, Status::Warn, detail.join("; "))
}
