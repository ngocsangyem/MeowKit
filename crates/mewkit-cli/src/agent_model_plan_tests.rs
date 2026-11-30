use super::*;
use mewkit_adapters::agent_models::AgentModel;

fn agent(name: &str, tier: &str) -> KitAgent {
    KitAgent {
        name: name.into(),
        tier: tier.into(),
    }
}

fn configs(project: &[(&str, &str)], user: &[(&str, &str)]) -> Configs {
    Configs {
        project: project.iter().map(|(k, v)| (*k, *v)).collect(),
        user: user.iter().map(|(k, v)| (*k, *v)).collect(),
        failures: vec![],
    }
}

fn kit() -> Vec<KitAgent> {
    vec![
        agent("tester", "haiku"),
        agent("shipper", "haiku"),
        agent("reviewer", "opus"),
    ]
}

#[test]
fn a_tier_key_reaches_every_agent_of_the_tier_and_an_agent_key_one() {
    let c = configs(
        &[
            ("codexModels.haiku", "gpt-6-luna"),
            ("codexModels.reviewer", "gpt-x"),
        ],
        &[],
    );
    let plan = plan_for(Runtime::Codex, &kit(), &c);
    let pin = |s: &str| AgentModel::Pin(s.into());
    assert_eq!(plan.models.get("tester"), Some(&pin("gpt-6-luna")));
    assert_eq!(plan.models.get("shipper"), Some(&pin("gpt-6-luna")));
    assert_eq!(plan.models.get("reviewer"), Some(&pin("gpt-x")));
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    assert!(plan_for(Runtime::Cursor, &kit(), &c).models.is_empty());
}

#[test]
fn a_typo_unusable_value_and_grok_key_each_warn_once_and_change_nothing() {
    let c = configs(
        &[
            ("codexModels.testr", "gpt-x"),
            ("codexModels.haiku", "opus"),
        ],
        &[("grokModels.haiku", "grok-5")],
    );
    let codex = plan_for(Runtime::Codex, &kit(), &c);
    assert!(codex.models.is_empty());
    assert_eq!(codex.warnings.len(), 2, "{:?}", codex.warnings);
    assert!(codex.warnings[0].contains("codexModels.testr in the project config names neither"));
    assert!(codex.warnings[1].contains("a tier, not a model id"));
    let grok = plan_for(Runtime::Grok, &kit(), &c);
    assert!(grok.models.is_empty());
    assert_eq!(grok.warnings.len(), 1);
    assert!(grok.warnings[0].contains("grokModels.haiku in the user config changes nothing"));
}
