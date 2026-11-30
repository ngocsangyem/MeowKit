//! At `upgrade`, an agent file whose model line was edited by hand still gets
//! the new kit's prompt, with the user's model carried over.
//!
//! Proof, per agent file: the file on disk equals what the PREVIOUS kit wrote
//! there in every byte but the model field. The previous kit's bytes come from
//! its plan (the kit from the cache), never from the index alone; without that
//! kit there is no proof and the file is kept whole, as before. The result
//! goes through the executor's merge path: it replaces the file only if the
//! bytes on disk are still the ones checked here, and the index keeps the
//! kit's bytes, so the file still reads `edited-model` and `adopt` can record
//! the choice. Nothing here removes a file.
use mewkit_adapters::agent_models::KitAgent;
use mewkit_adapters::contract::{Op, OwnershipIndex, Plan, RelPath, Runtime};
use mewkit_adapters::projection::agent_model_field::{agent_path, carry_model, masked, read_model};
use mewkit_core::exec::{MergedFile, Merges};
use mewkit_core::fsx::sha256_hex;

use crate::place::Place;

fn written<'a>(plan: &'a Plan, path: &str) -> Option<&'a [u8]> {
    plan.ops.iter().find_map(|op| match op {
        Op::WriteFile { path: p, bytes, .. } if p.as_str() == path => Some(bytes.as_slice()),
        _ => None,
    })
}

/// The merges that carry each hand-edited model into the new kit's file, and
/// one notice per file.
pub fn merges(
    place: &Place,
    runtime: Runtime,
    agents: &[KitAgent],
    old: Option<&Plan>,
    new: &Plan,
    index: &OwnershipIndex,
) -> (Merges, Vec<String>) {
    let mut merges = Merges::new();
    let mut notices = Vec::new();
    let Some(old) = old else {
        return (merges, notices);
    };
    for agent in agents {
        let Some(path) = agent_path(runtime, &agent.name) else {
            continue;
        };
        let (Some(old_bytes), Some(new_bytes), Ok(rel)) = (
            written(old, &path),
            written(new, &path),
            RelPath::new(&path),
        ) else {
            continue;
        };
        let Ok(disk) = std::fs::read(place.scope.resolve(&rel)) else {
            continue;
        };
        let digest = sha256_hex(&disk);
        // A clean file is refreshed as usual; one already equal to the new kit needs nothing.
        if index.paths.get(&path) == Some(&digest) || disk == new_bytes {
            continue;
        }
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let (disk_text, old_text, new_text) = (text(&disk), text(old_bytes), text(new_bytes));
        if masked(runtime, &disk_text) != masked(runtime, &old_text) {
            continue; // edited beyond the model field: kept whole
        }
        let Some(model) = read_model(runtime, &disk_text) else {
            continue;
        };
        let Some(carried) = carry_model(runtime, &disk_text, &new_text) else {
            continue;
        };
        // Only the model field may differ from the new kit's file.
        if masked(runtime, &carried) != masked(runtime, &new_text)
            || read_model(runtime, &carried).as_deref() != Some(model.as_str())
        {
            continue;
        }
        notices.push(format!(
            "{path}: takes the new kit's file with your model `{model}` kept; \
             `mewkit agents model adopt {} --target {}` records it in the config",
            agent.name,
            runtime.name()
        ));
        merges.insert(
            rel,
            MergedFile {
                bytes: carried.into_bytes(),
                against: digest,
            },
        );
    }
    (merges, notices)
}
