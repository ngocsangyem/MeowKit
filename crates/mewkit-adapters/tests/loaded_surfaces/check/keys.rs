//! How a passage is named and matched: its content hash, its path with the
//! runtime's folders taken out, and the manifest key built from them.
use mewkit_core::fsx::sha256_hex;

use crate::loaded_surfaces::collect::Passage;

pub fn hash(text: &str) -> String {
    sha256_hex(text.as_bytes())[..12].to_owned()
}

/// A path with the runtime's own folder names taken out, so one manifest row
/// covers every runtime: `skills/<name>/…`, `agents/<name>`, `rubrics/…`.
pub fn norm(path: &str) -> String {
    for root in [
        ".claude/skills/",
        ".agents/skills/",
        ".cursor/skills/",
        ".grok/skills/",
    ] {
        if let Some(rest) = path.strip_prefix(root) {
            return format!("skills/{}", rest.strip_prefix("mk-").unwrap_or(rest));
        }
    }
    for root in [
        ".claude/agents/",
        ".cursor/agents/",
        ".codex/agents/",
        ".omp/agents/",
        ".agents/agents/",
        ".agents/meowkit/agents/",
        ".grok/meowkit/agents/",
    ] {
        if let Some(rest) = path.strip_prefix(root) {
            let stem = rest.rsplit_once('.').map_or(rest, |(s, _)| s);
            return format!("agents/{stem}");
        }
    }
    for root in [
        ".codex/rubrics/",
        ".cursor/rubrics/",
        ".grok/meowkit/rubrics/",
        ".agents/meowkit/rubrics/",
    ] {
        if let Some(rest) = path.strip_prefix(root) {
            return format!("rubrics/{rest}");
        }
    }
    path.to_owned()
}

/// A skill or agent name without the namespace a runtime spells it with.
pub fn bare_name(name: &str) -> &str {
    name.strip_prefix("mk:")
        .or_else(|| name.strip_prefix("mk-"))
        .unwrap_or(name)
}

/// `*` matches any run of characters, `/` included.
pub fn glob(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, tail)) => {
            let Some(rest) = text.strip_prefix(head) else {
                return false;
            };
            (0..=rest.len())
                .filter(|i| rest.is_char_boundary(*i))
                .any(|i| glob(tail, &rest[i..]))
        }
    }
}

/// The manifest key a passage is looked up by.
pub fn manifest_key(p: &Passage) -> (&'static str, String) {
    match p.kind {
        "section" => {
            let (path, heading) = p.key.split_once('#').unwrap_or((&p.key, ""));
            ("section", format!("{}#{heading}", norm(path)))
        }
        "skill" | "agent" => (p.kind, bare_name(&p.key).to_owned()),
        _ => ("file", norm(&p.path)),
    }
}
