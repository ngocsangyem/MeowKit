//! The identifier rule (what an agent needs to act stays where it is) and the
//! name rule (the product name appears only inside such an identifier or with
//! a recorded reason).
use std::collections::BTreeSet;

use super::keys::{glob, norm};
use super::parse::{NameReason, Protected};
use crate::loaded_surfaces::collect::Passage;

/// The product name as it is spelled anywhere, matched ignoring case.
const NAME_SPELLINGS: &[&str] = &["meowkit", "meow kit", "meow-kit", "meow_kit", "mewkit"];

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
