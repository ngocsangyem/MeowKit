//! Installs and test data for the loaded-surface artifact check.
pub mod check;
pub mod collect;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use mewkit_adapters::antigravity::Antigravity;
use mewkit_adapters::claude_code::ClaudeCode;
use mewkit_adapters::codex::Codex;
use mewkit_adapters::contract::{Kit, Runtime};
use mewkit_adapters::cursor::Cursor;
use mewkit_adapters::grok::Grok;
use mewkit_adapters::omp::Omp;
use mewkit_adapters::pi::Pi;
use mewkit_adapters::placement_resolver::{Placement, resolve};
use mewkit_adapters::retired_eval_pack::WithRetiredEvalPack as W;
use mewkit_adapters::surface_table::{Kind, table};
use mewkit_adapters::{EmitRequest, Emitter};

use crate::support::{Project, request};

/// Every failure message starts with this, so no reader takes a static
/// read of installed files for what a host put in context.
pub const LABEL: &str =
    "artifact check (files an install writes; not a capture of what a host loaded)";

pub const MANIFEST: &str = include_str!("purpose-manifest.tsv");
pub const PROTECTED: &str = include_str!("protected-identifiers.tsv");
pub const REASONS: &str = include_str!("name-reasons.tsv");

/// One runtime's part of an install, read back from disk after the install
/// ran: the loaded files its plan wrote, and those another runtime's plan
/// wrote into a root this runtime reads.
pub struct Installed {
    pub runtime: Runtime,
    pub texts: BTreeMap<String, String>,
}

/// Prepare and run one runtime's plan for `placement`, as `mewkit init`
/// does in a project; returns the paths it wrote.
fn run<E: Emitter>(p: &Project<E>, kit: &Kit, placement: &Placement) -> Vec<String> {
    let req = EmitRequest {
        placement: Some(placement),
        agent_models: &mewkit_adapters::agent_models::NO_AGENT_MODELS,
        ..request(kit, &p.scope, &[], &[])
    };
    let plan = p.emitter().prepare(&req).unwrap();
    p.execute_as_planned(&plan);
    collect::written_paths(&plan)
}

/// Install `set`, in order, into one fresh project directory. One runtime is
/// a single install; all seven are the combined install, placed as one set
/// so a shared root is written once in wording every reader follows.
pub fn install(kit: &Kit, set: &[Runtime]) -> Vec<Installed> {
    let placement = resolve(table(), set);
    // The directory owner installs nothing itself; each runtime gets its own
    // ownership index, as `mewkit init` gives it.
    let base = Project::new(W(ClaudeCode));
    let mut written: Vec<(Runtime, Vec<String>)> = Vec::new();
    for &runtime in set {
        let paths = match runtime {
            Runtime::ClaudeCode => run(&base.alongside(W(ClaudeCode)), kit, &placement),
            Runtime::Codex => run(&base.alongside(W(Codex)), kit, &placement),
            Runtime::Cursor => run(&base.alongside(W(Cursor)), kit, &placement),
            Runtime::Grok => run(&base.alongside(W(Grok)), kit, &placement),
            Runtime::Pi => run(&base.alongside(W(Pi)), kit, &placement),
            Runtime::Omp => run(&base.alongside(W(Omp)), kit, &placement),
            Runtime::Antigravity => run(&base.alongside(W(Antigravity)), kit, &placement),
        };
        written.push((runtime, paths));
    }
    let every: BTreeSet<&String> = written.iter().flat_map(|(_, p)| p).collect();
    written
        .iter()
        .map(|(runtime, own)| {
            let roots = read_roots(&placement, *runtime);
            let mut paths: BTreeSet<&String> = own.iter().collect();
            paths.extend(
                every
                    .iter()
                    .filter(|p| roots.iter().any(|r| p.starts_with(r))),
            );
            Installed {
                runtime: *runtime,
                texts: read_back(base.root(), paths),
            }
        })
        .collect()
}

/// The skill and agent roots `runtime` loads in `placement`: its source and
/// every root it certainly reads as well.
fn read_roots(placement: &Placement, runtime: Runtime) -> Vec<String> {
    let mut roots = Vec::new();
    for kind in [Kind::Skills, Kind::Agents] {
        if let Some(view) = placement.view(runtime, kind) {
            roots.push(format!("{}/", view.source));
            roots.extend(view.duplicates().map(|e| format!("{}/", e.root)));
        }
    }
    roots
}

fn read_back<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for path in paths {
        if let Ok(text) = std::fs::read_to_string(root.join(path)) {
            let text = text.replace("\r\n", "\n");
            if collect::load_of(path, &text).is_some() {
                out.insert(path.clone(), text);
            }
        }
    }
    out
}
