use super::*;
use crate::config::parse_config_subset;

const STUB: &str =
    "# header\ntdd: false\n\n# models\n#codexModels:\n#  haiku: x\nhooks:\n  post-write: true\n";

fn get(text: &str, key: &str) -> Option<String> {
    parse_config_subset(text)
        .unwrap()
        .get(key)
        .and_then(|v| v.as_str().map(str::to_owned))
}

#[test]
fn a_new_section_is_appended_and_comments_stay() {
    let out = set_leaf(STUB, "codexModels", "tester", Some("gpt-7"));
    assert_eq!(out, format!("{STUB}codexModels:\n  tester: gpt-7\n"));
    assert_eq!(get(&out, "codexModels.tester").as_deref(), Some("gpt-7"));
}

#[test]
fn a_key_is_inserted_after_the_last_child_and_replaced_in_place() {
    let text = "codexModels:\n  # mine\n  haiku: a # keep\n\ntdd: true\n";
    let out = set_leaf(text, "codexModels", "tester", Some("b"));
    assert_eq!(
        out,
        "codexModels:\n  # mine\n  haiku: a # keep\n  tester: b\n\ntdd: true\n"
    );
    let out = set_leaf(&out, "codexModels", "haiku", Some("c"));
    assert_eq!(
        out,
        "codexModels:\n  # mine\n  haiku: c\n  tester: b\n\ntdd: true\n"
    );
}

#[test]
fn removing_the_last_key_removes_the_section_line() {
    let text = "tdd: true\ncodexModels:\n  tester: b\nhooks:\n  post-write: true\n";
    let out = set_leaf(text, "codexModels", "tester", None);
    assert_eq!(out, "tdd: true\nhooks:\n  post-write: true\n");
    assert_eq!(set_leaf(&out, "codexModels", "tester", None), out);
}

#[test]
fn set_then_reset_returns_the_original_bytes() {
    for text in [
        STUB,
        "",
        "tdd: true",
        "a: 1\r\nb: 2\r\n",
        "codexModels:\n  haiku: x\n",
    ] {
        let set = set_leaf(text, "codexModels", "fresh", Some("@smol"));
        assert!(parse_config_subset(&set).is_ok(), "{set:?}");
        let back = set_leaf(&set, "codexModels", "fresh", None);
        // A file with no final newline gains one when a section is appended.
        let want = if text.is_empty() || text.ends_with('\n') {
            text.to_owned()
        } else {
            format!("{text}\n")
        };
        assert_eq!(back, want, "{text:?}");
    }
}

#[test]
fn crlf_files_stay_crlf_and_values_that_need_it_are_quoted() {
    let out = set_leaf("a: 1\r\n", "ompModels", "tester", Some("@smol"));
    assert_eq!(out, "a: 1\r\nompModels:\r\n  tester: \"@smol\"\r\n");
    assert_eq!(
        leaf_scalar("claude-opus-5[effort=high]"),
        "\"claude-opus-5[effort=high]\""
    );
    assert_eq!(leaf_scalar("true"), "\"true\"");
    assert_eq!(
        leaf_scalar("anthropic/claude-sonnet-5"),
        "anthropic/claude-sonnet-5"
    );
}

#[test]
fn ten_sets_keep_every_comment() {
    let mut text = STUB.to_owned();
    for i in 0..10 {
        text = set_leaf(&text, "cursorModels", &format!("agent{i}"), Some("m"));
    }
    for comment in ["# header", "# models", "#codexModels:", "#  haiku: x"] {
        assert!(text.contains(comment), "{comment}");
    }
    assert_eq!(parse_config_subset(&text).unwrap().sorted_keys().len(), 12);
}

#[test]
fn set_then_reset_round_trips_every_parsing_fixture() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/config/fixtures");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if parse_config_subset(&text).is_err() {
            continue;
        }
        let set = set_leaf(&text, "codexModels", "zz-fresh", Some("gpt-x"));
        assert_eq!(
            get(&set, "codexModels.zz-fresh").as_deref(),
            Some("gpt-x"),
            "{path:?}"
        );
        let back = set_leaf(&set, "codexModels", "zz-fresh", None);
        let want = if text.is_empty() || text.ends_with('\n') {
            text.clone()
        } else {
            format!("{text}\n")
        };
        assert_eq!(back, want, "{path:?}");
        checked += 1;
    }
    assert!(checked > 10, "only {checked} fixtures parsed");
}
