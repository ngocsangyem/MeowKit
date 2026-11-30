//! The emitter contract: emitters compute, the core executes.
//!
//! An emitter turns a kit into a [`Plan`] of owned data and never touches
//! disk; `mewkit_core::exec::execute` is the only thing that applies a plan.
use std::path::PathBuf;

pub use mewkit_core::fsx::RelPath;
pub use mewkit_core::kit::Kit;
pub use mewkit_core::layout::Mount;
pub use mewkit_core::ownership::OwnershipIndex;
pub use mewkit_core::plan::{Format, Op, Plan};

/// A runtime the kit installs into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Runtime {
    ClaudeCode,
    Codex,
    Cursor,
    Grok,
    Pi,
    Omp,
    Antigravity,
}

impl Runtime {
    pub const ALL: [Runtime; 7] = [
        Runtime::ClaudeCode,
        Runtime::Codex,
        Runtime::Cursor,
        Runtime::Grok,
        Runtime::Pi,
        Runtime::Omp,
        Runtime::Antigravity,
    ];

    /// The `--target` name.
    pub fn name(self) -> &'static str {
        match self {
            Runtime::ClaudeCode => "claude-code",
            Runtime::Codex => "codex",
            Runtime::Cursor => "cursor",
            Runtime::Grok => "grok",
            Runtime::Pi => "pi",
            Runtime::Omp => "omp",
            Runtime::Antigravity => "antigravity",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    /// Installed into one project.
    Project,
    /// Installed into the user's home directory.
    Global,
}

/// Where an install goes: a project root or the home directory. Build one
/// with [`Scope::project`] or [`Scope::global`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub kind: ScopeKind,
    pub root: PathBuf,
    /// Runtime directories resolved outside `root` (global scope only).
    pub mounts: Vec<Mount>,
}

/// Everything `prepare` reads. The borrows end when `prepare` returns.
pub struct EmitRequest<'a> {
    pub kit: &'a Kit,
    pub scope: &'a Scope,
    /// Optional packs selected on top of the core kit.
    pub packs: &'a [String],
    /// Kit items the user turned off, by key.
    pub disabled: &'a [String],
    /// Ignore what is installed and plan a full reinstall.
    pub fresh: bool,
    /// This runtime's ownership index at the other scope, if it has one.
    pub other_scope: Option<&'a OwnershipIndex>,
    /// Where each kind of content goes for the runtimes sharing this project,
    /// or `None` at global scope, which the surface table does not cover.
    pub placement: Option<&'a crate::placement_resolver::Placement>,
    /// This runtime's configured agent models, resolved by the caller from
    /// the user's config. Empty: the kit's own pins.
    pub agent_models: &'a crate::agent_models::AgentModels,
}

#[derive(Debug, thiserror::Error)]
pub enum EmitError {
    /// The kit is missing or malformed where this emitter needs it.
    #[error("kit: {0}")]
    Kit(String),
    /// This runtime cannot install at this scope.
    #[error("{runtime} does not support {what}")]
    Unsupported { runtime: &'static str, what: String },
}

/// The SHA-256 of every file `plan` writes, by path: the `kit_hash` the
/// executor needs to corroborate a removal. It is the hash of the bytes the
/// emitter installs (after any rewrite such as Codex's root-anchored script
/// commands), never of the raw kit file, so compute it from a fresh `prepare`.
pub fn written_hashes(plan: &Plan) -> std::collections::BTreeMap<String, String> {
    plan.ops
        .iter()
        .filter_map(|op| match op {
            Op::WriteFile { path, bytes, .. } => {
                Some((path.to_string(), mewkit_core::fsx::sha256_hex(bytes)))
            }
            _ => None,
        })
        .collect()
}

pub trait Emitter: Sync {
    fn target(&self) -> Runtime;
    /// Whether this runtime can be installed at `scope`. Most install into a
    /// project and into the home directory.
    fn supports(&self, _scope: ScopeKind) -> bool {
        true
    }
    /// The only paths this emitter's plans may touch, relative to the scope root.
    /// On the emitter, not the plan, so uninstall and doctor can ask too.
    fn roots(&self, scope: &Scope) -> Vec<RelPath>;
    fn prepare(&self, req: &EmitRequest<'_>) -> Result<Plan, EmitError>;
    /// Removal is planned on the same contract as installation.
    fn plan_strip(&self, scope: &Scope, owned: &OwnershipIndex) -> Result<Plan, EmitError>;
}
