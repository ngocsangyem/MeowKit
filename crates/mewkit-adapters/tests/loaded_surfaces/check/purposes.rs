//! The purpose rule: every loaded passage has a reviewed tag whose hash
//! matches its current text, and no tag outlives its passage.
use std::collections::BTreeSet;

use super::keys::{glob, hash, manifest_key};
use super::parse::Row;
use crate::loaded_surfaces::collect::{Load, Passage};

pub const TAGS: &[&str] = &[
    "task",
    "safety",
    "evidence",
    "diagnostic",
    "mechanics",
    "self-description",
    "promotion",
];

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
                None => out.push(format!(
                    "loaded-on-use file has no purpose tag: {key}\n    add the row: file\t{key}\t<tag>\t-"
                )),
            }
            continue;
        }
        let h = hash(&p.text);
        let Some(row) = rows.iter().find(|r| r.kind == kind && r.key == key) else {
            out.push(format!(
                "untagged {kind}: {key}\n    add the row: {kind}\t{key}\t<tag>\t{h}"
            ));
            continue;
        };
        if !row.hashes.contains(&h) {
            out.push(format!(
                "{kind} {key} changed since its tag was reviewed: re-read it, then put {h} in place of the old hash in its row\n    the row: {kind}\t{key}\t{}\t{h}",
                row.tag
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
