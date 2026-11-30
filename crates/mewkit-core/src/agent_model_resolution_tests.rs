use super::*;

fn values(pairs: &[(&str, &str)]) -> ConfigValues {
    pairs.iter().map(|(k, v)| (*k, *v)).collect()
}

fn level(project: &[(&str, &str)], user: &[(&str, &str)]) -> Level {
    resolve_agent_model("codex", "tester", "haiku", &values(project), &values(user)).level
}

const AGENT: &str = "codexModels.tester";
const TIER: &str = "codexModels.haiku";
const UNUSABLE: &str = "sonnet"; // a tier name is not a Codex model id

#[test]
fn the_precedence_table() {
    assert_eq!(
        level(&[(AGENT, "a"), (TIER, "c")], &[(AGENT, "b"), (TIER, "d")]),
        Level::ProjectAgent
    );
    assert_eq!(
        level(&[(AGENT, UNUSABLE), (TIER, "c")], &[(AGENT, "b")]),
        Level::UserAgent
    );
    assert_eq!(level(&[(TIER, "c")], &[(TIER, "d")]), Level::ProjectTier);
    assert_eq!(level(&[], &[(TIER, "d")]), Level::UserTier);
    assert_eq!(level(&[], &[]), Level::Kit);
    assert_eq!(level(&[(TIER, UNUSABLE)], &[]), Level::Kit);
}

#[test]
fn the_kit_level_leaves_the_projection_alone_and_reports_every_level() {
    let r = resolve_agent_model(
        "codex",
        "tester",
        "haiku",
        &values(&[(TIER, UNUSABLE)]),
        &values(&[]),
    );
    assert_eq!(r.model, None);
    assert_eq!(r.considered.len(), 4);
    let tier = &r.considered[2];
    assert_eq!(tier.level, Level::ProjectTier);
    assert_eq!(tier.key, TIER);
    assert!(
        tier.unusable
            .as_deref()
            .unwrap()
            .contains("a tier, not a model id")
    );
    assert!(r.considered[0].value.is_none());
}

#[test]
fn inherit_is_its_own_answer() {
    let r = resolve_agent_model(
        "cursor",
        "tester",
        "haiku",
        &values(&[("cursorModels.tester", "inherit")]),
        &values(&[]),
    );
    assert_eq!(r.model, Some(AgentModel::Inherit));
    assert_eq!(r.level, Level::ProjectAgent);
}

#[test]
fn another_runtimes_section_does_not_apply() {
    let r = resolve_agent_model(
        "cursor",
        "tester",
        "haiku",
        &values(&[(TIER, "gpt-6-luna")]),
        &values(&[]),
    );
    assert_eq!(r.level, Level::Kit);
}

#[test]
fn values_each_runtime_takes_and_refuses() {
    let ok = [
        ("claude-code", "haiku"),
        ("claude-code", "inherit"),
        ("claude-code", "claude-opus-5-5"),
        ("codex", "gpt-6-luna"),
        ("cursor", "claude-opus-5[effort=high]"),
        ("omp", "anthropic/claude-sonnet-5"),
        ("omp", "@smol"),
        ("omp", "inherit"),
        ("antigravity", "pro"),
        ("antigravity", "inherit"),
    ];
    for (runtime, value) in ok {
        assert_eq!(value_check(runtime, value), Ok(()), "{runtime} {value}");
    }
    let refused = [
        ("codex", "haiku", "a tier"),
        ("cursor", "opus", "a tier"),
        ("omp", "claude-sonnet-5", "provider/model"),
        ("omp", "a/b,c/d", "comma"),
        ("antigravity", "gemini-3", "flash"),
        ("grok", "grok-5", "no per-agent model field"),
        ("pi", "inherit", "no per-agent model field"),
        ("codex", "", "empty"),
        ("codex", "gpt 6", "' '"),
        ("cursor", "a\"b", "'\"'"),
        ("claude-code", "x\nmodel: y", "'\\n'"),
    ];
    for (runtime, value, why) in refused {
        let err = value_check(runtime, value).unwrap_err();
        assert!(err.contains(why), "{runtime} {value:?}: {err}");
    }
}
