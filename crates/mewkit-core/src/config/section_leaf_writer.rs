//! Set or remove one `section.key` line of a config file's text, keeping every
//! other byte: comments, blank lines, key order and line endings.
//!
//! The config is small, line-oriented and commented by hand, so the edit is a
//! line edit, not a parse-and-render: a renderer would drop the comments. The
//! caller re-parses the result before it replaces the file, so a text this
//! writer gets wrong is refused rather than written.
use super::yaml_grammar::strip_comment;

/// `value` as the grammar's scalar: bare when it can only read as a string,
/// double-quoted otherwise. The quoted form takes its inner text as is, and
/// the model value check has already refused quotes and whitespace.
pub fn leaf_scalar(value: &str) -> String {
    let plain = value.starts_with(|c: char| c.is_ascii_alphabetic())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
        && value != "true"
        && value != "false";
    if plain {
        value.to_owned()
    } else {
        format!("\"{value}\"")
    }
}

/// The key a line opens at `indent` spaces, ignoring comments; `None` for a
/// blank, comment-only or differently indented line.
fn key_at(line: &str, indent: usize) -> Option<&str> {
    let body = strip_comment(line.trim_end_matches(['\n', '\r']));
    let lead = body.len() - body.trim_start_matches(' ').len();
    if lead != indent || body.trim().is_empty() {
        return None;
    }
    body.trim().split_once(':').map(|(k, _)| k.trim())
}

/// `text` with `section.key` set to `value`, or removed when `value` is
/// `None` (the section line goes too when no key is left under it). An
/// unchanged result means there was nothing to do.
pub fn set_leaf(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let new_line = value.map(|v| format!("  {key}: {}{eol}", leaf_scalar(v)));

    let Some(start) = lines.iter().position(|l| key_at(l, 0) == Some(section)) else {
        let Some(new_line) = new_line else {
            return text.to_owned();
        };
        let mut out = text.to_owned();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&format!("{section}:{eol}{new_line}"));
        return out;
    };
    // The section runs until the next top-level key.
    let end = lines[start + 1..]
        .iter()
        .position(|l| key_at(l, 0).is_some())
        .map_or(lines.len(), |i| start + 1 + i);
    let children: Vec<usize> = (start + 1..end)
        .filter(|&i| key_at(&lines[i], 2).is_some())
        .collect();
    let found = children
        .iter()
        .copied()
        .find(|&i| key_at(&lines[i], 2) == Some(key));

    match (found, new_line) {
        (Some(i), Some(new_line)) => {
            // The line keeps its own ending; the last line may have none.
            let ending = lines[i][lines[i].trim_end_matches(['\n', '\r']).len()..].to_owned();
            lines[i] = format!("{}{ending}", new_line.trim_end_matches(['\n', '\r']));
        }
        (None, Some(new_line)) => {
            let after = children.last().copied().unwrap_or(start);
            if !lines[after].ends_with('\n') {
                lines[after].push_str(eol);
            }
            lines.insert(after + 1, new_line);
        }
        (Some(i), None) => {
            lines.remove(i);
            if children.len() == 1 {
                lines.remove(start);
            }
        }
        (None, None) => {}
    }
    lines.concat()
}

#[cfg(test)]
#[path = "section_leaf_writer_tests.rs"]
mod section_leaf_writer_tests;
