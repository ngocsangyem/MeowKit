//! The three rules a loaded passage is held to, over test data kept beside
//! this module:
//!
//! - `purpose-manifest.tsv`: every always-loaded section and listing line has
//!   a reviewed purpose, keyed by its content hash, so a new or edited passage
//!   fails until someone tags it; loaded-on-use files are tagged by path.
//! - `protected-identifiers.tsv`: what an agent needs to act (paths, commands,
//!   variables, the block marker, the skill namespace) stays where it is.
//! - `name-reasons.tsv`: the product name, in any spelling or case, appears on
//!   a loaded surface only inside a protected identifier or with a reason.
use std::collections::BTreeSet;

use mewkit_core::fsx::sha256_hex;

use super::collect::{Load, Passage};

pub const TAGS: &[&str] = &[
    "task",
    "safety",
    "evidence",
    "diagnostic",
    "mechanics",
    "self-description",
    "promotion",
];

/// The product name as it is spelled anywhere, matched ignoring case.
const NAME_SPELLINGS: &[&str] = &["meowkit", "meow kit", "meow-kit", "meow_kit", "mewkit"];

pub struct Row {
    pub kind: String,
    pub key: String,
    pub tag: String,
    pub hashes: Vec<String>,
    pub reason: String,
}

pub struct Protected {
    pub identifier: String,
    /// `surface` or `surface@runtime,runtime`; empty when the identifier only
    /// covers name occurrences and has no fixed home.
    pub homes: Vec<String>,
}

pub struct NameReason {
    pub surface: String,
    pub snippet: String,
    pub reason: String,
}

fn data_lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
}

pub fn parse_manifest(text: &str) -> Vec<Row> {
    data_lines(text)
        .map(|f| Row {
            kind: f[0].to_owned(),
            key: f[1].to_owned(),
            tag: f[2].to_owned(),
            hashes: f
                .get(3)
                .filter(|h| **h != "-")
                .map(|h| h.split(',').map(str::to_owned).collect())
                .unwrap_or_default(),
            reason: f.get(4).map_or("", |r| r.trim()).to_owned(),
        })
        .collect()
}

pub fn parse_protected(text: &str) -> Vec<Protected> {
    data_lines(text)
        .map(|f| Protected {
            identifier: f[0].to_owned(),
            homes: f
                .get(1)
                .filter(|h| **h != "-")
                .map(|h| h.split(' ').map(str::to_owned).collect())
                .unwrap_or_default(),
        })
        .collect()
}

pub fn parse_reasons(text: &str) -> Vec<NameReason> {
    data_lines(text)
        .map(|f| NameReason {
            surface: f[0].to_owned(),
            snippet: f[1].to_owned(),
            reason: f.get(2).map_or("", |r| r.trim()).to_owned(),
        })
        .collect()
}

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

/// Failures of the purpose rule for `passages`; `seen` collects the
/// `kind key hash` triples matched, for the stale-entry check.
pub fn check_purposes(
    passages: &[Passage],
    rows: &[Row],
    seen: &mut BTreeSet<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for p in passages {
        let (kind, key) = manifest_key(p);
        if p.load == Load::OnUse {
            match rows.iter().find(|r| r.kind == "file" && glob(&r.key, &key)) {
                Some(r) => {
                    seen.insert(format!("file\t{}", r.key));
                }
                None => out.push(format!("loaded-on-use file has no purpose tag: {key}")),
            }
            continue;
        }
        let h = hash(&p.text);
        let Some(row) = rows.iter().find(|r| r.kind == kind && r.key == key) else {
            out.push(format!("untagged {kind}: {key}\t(hash {h})"));
            continue;
        };
        if !row.hashes.contains(&h) {
            out.push(format!(
                "{kind} {key} changed since its tag was reviewed: add hash {h} after re-reading it"
            ));
            continue;
        }
        seen.insert(format!("{kind}\t{key}\t{h}"));
        if !TAGS.contains(&row.tag.as_str()) {
            out.push(format!("{kind} {key}: unknown tag {}", row.tag));
        } else if row.tag == "promotion" {
            out.push(format!(
                "{kind} {key} is tagged promotion: remove the passage"
            ));
        } else if row.tag == "self-description" && row.reason.is_empty() {
            out.push(format!(
                "{kind} {key} is self-description with no recorded reason"
            ));
        }
    }
    out
}

/// Manifest rows no install matched: a passage was removed or reworded and
/// its old tag left behind.
pub fn stale_rows(rows: &[Row], seen: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for r in rows {
        if r.kind == "file" {
            if !seen.contains(&format!("file\t{}", r.key)) {
                out.push(format!("stale file row: {}", r.key));
            }
            continue;
        }
        for h in &r.hashes {
            if !seen.contains(&format!("{}\t{}\t{h}", r.kind, r.key)) {
                out.push(format!("stale {} row: {} hash {h}", r.kind, r.key));
            }
        }
    }
    out
}

fn home_applies(home: &str, runtime: &str) -> (String, bool) {
    match home.split_once('@') {
        Some((surface, rts)) => (surface.to_owned(), rts.split(',').any(|r| r == runtime)),
        None => (home.to_owned(), true),
    }
}

/// Protected identifiers missing from a home `runtime` writes. `written`
/// collects the homes found, for the check that each home still exists.
pub fn check_protected(
    runtime: &str,
    passages: &[Passage],
    full_texts: &[(String, String)],
    protected: &[Protected],
    written: &mut BTreeSet<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for p in protected {
        for home in &p.homes {
            let (surface, applies) = home_applies(home, runtime);
            if !applies {
                continue;
            }
            if surface == "skill-names" {
                // Presence here: some listed skill name still starts with it.
                // Each name keeping one of them is checked once, below.
                let names: Vec<&Passage> = passages.iter().filter(|x| x.kind == "skill").collect();
                if names.is_empty() {
                    continue;
                }
                written.insert(home.clone());
                if !names.iter().any(|n| n.key.starts_with(&p.identifier)) {
                    out.push(format!("no listed skill name starts with {}", p.identifier));
                }
                continue;
            }
            for (path, text) in full_texts.iter().filter(|(path, _)| norm(path) == surface) {
                written.insert(home.clone());
                if !text.contains(&p.identifier) {
                    out.push(format!("{path} no longer carries {}", p.identifier));
                }
            }
        }
    }
    // Every listed skill name keeps one of the names or namespaces the kit
    // lists skills under. Any runtime's: in a combined install a runtime can
    // also read another runtime's skill folder.
    let kept: Vec<&str> = protected
        .iter()
        .filter(|p| p.homes.iter().any(|h| h.starts_with("skill-names")))
        .map(|p| p.identifier.as_str())
        .collect();
    for n in passages.iter().filter(|x| x.kind == "skill") {
        if !kept.iter().any(|k| n.key.starts_with(k)) {
            out.push(format!(
                "skill {} lost its namespace ({})",
                n.key,
                kept.join(" or ")
            ));
        }
    }
    out
}

/// Byte offsets of every spelling of the product name in `line`.
pub fn name_hits(line: &str) -> Vec<(usize, usize)> {
    let lower = line.to_ascii_lowercase();
    let mut hits = Vec::new();
    for spelling in NAME_SPELLINGS {
        let mut from = 0;
        while let Some(i) = lower[from..].find(spelling) {
            hits.push((from + i, from + i + spelling.len()));
            from += i + spelling.len();
        }
    }
    hits
}

fn inside_protected(line: &str, (start, end): (usize, usize), protected: &[Protected]) -> bool {
    protected.iter().any(|p| {
        line.match_indices(&p.identifier)
            .any(|(at, id)| at <= start && end <= at + id.len())
    })
}

/// Product-name occurrences on loaded surfaces that are neither inside a
/// protected identifier nor given a reason. `used` collects the reasons hit.
pub fn check_names(
    passages: &[Passage],
    protected: &[Protected],
    reasons: &[NameReason],
    used: &mut BTreeSet<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for p in passages {
        let surface = norm(&p.path);
        for line in p.text.lines() {
            for hit in name_hits(line) {
                if inside_protected(line, hit, protected) {
                    continue;
                }
                let reason = reasons.iter().find(|r| {
                    glob(&r.surface, &surface) && line.contains(&r.snippet) && !r.reason.is_empty()
                });
                match reason {
                    Some(r) => {
                        used.insert(format!("{}\t{}", r.surface, r.snippet));
                    }
                    None => out.push(format!(
                        "{surface}: product name with no protected identifier or reason: {}",
                        line.trim()
                    )),
                }
            }
        }
    }
    out
}
