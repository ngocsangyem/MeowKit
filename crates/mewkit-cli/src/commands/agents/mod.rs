//! `mewkit agents model list|explain|apply`: which model each installed agent
//! runs on, which config level decided it, and writing a changed choice.
//!
//! The long help of each verb is the reference an agent reads (it generates
//! `.claude/skills/help/references/cli.md`), so it carries the judgement: when
//! `apply` replaces a file, what `edited` means, which config wins.
mod config_file_write;
mod model_adopt;
mod model_apply;
mod model_explain;
mod model_list;
pub mod model_rows;
mod model_set;

use clap::{Args, Subcommand, ValueEnum};

use crate::failure::Failure;
use crate::kit_args::KitArgs;

#[derive(Args, Debug)]
pub struct AgentsArgs {
    #[command(subcommand)]
    pub command: AgentsCommand,
}

#[derive(Subcommand, Debug)]
pub enum AgentsCommand {
    /// The model each installed agent runs on, per runtime: list, explain, apply, set, reset, adopt.
    #[command(subcommand)]
    Model(ModelCommand),
}

const KEYS: &str = "Model keys live in .meowkit/config.yaml (project, committed) and \
~/.meowkit/config.yaml (user), one section per runtime: claudeCodeModels, codexModels, \
cursorModels, ompModels, antigravityModels. A child key is a tier (haiku, sonnet, opus, fable) \
or an agent name; the value `inherit` writes no pin, so the session's model applies. Order, \
first usable value wins: project agent key, user agent key, project tier key, user tier key, \
then the kit's pin. A project key outranks a user key: to run an agent on another model than a \
committed project key names, change the project config, not your own. Grok and Pi have no \
per-agent model field, so a key for them changes nothing.";

#[derive(Subcommand, Debug)]
pub enum ModelCommand {
    /// One row per installed agent: model in the file, resolved model, deciding level, status.
    #[command(long_about = format!(
        "One row per installed agent per runtime: the model in the file, the model the config \
         resolves, the level that decided it (project-agent, user-agent, project-tier, user-tier, \
         kit) and its status.\n\nStatuses: in-sync (the file has the resolved model); pending (the \
         file is as last written but the config now names another model: `apply` or the next \
         `upgrade` writes it); edited-model (someone changed the model line by hand: `apply --yes` \
         replaces it, after a backup copy); edited (the file was changed beyond the model line: it is \
         the user's and is never written); absent (the kit installs it, the file is gone); \
         no-field (the runtime has no per-agent model field).\n\n{KEYS}\n\nReads only: takes no \
         lock and writes nothing. Exit 1 when the installed kit is not in the cache."
    ))]
    List(ListArgs),
    /// Every config level for one agent, the deciding one marked, and what to run next.
    #[command(
        long_about = "Every config level for one agent on one runtime: the key it reads, its value or `not \
         set`, why a value cannot be used there (a usable value further down then answers), the \
         deciding level, the status, and the next command when the status is not in-sync. Which key wins: \
         `mewkit agents model list --help`.\n\n\
         Exit 2 for an agent the kit does not ship or a runtime that is not a runtime."
    )]
    Explain(ExplainArgs),
    /// Write the configured model into the agent files whose status is pending.
    #[command(
        long_about = "Write the configured model into installed agent files, from the installed kit in the \
         cache (no download, no other file touched).\n\nA pending file is written. An \
         edited-model file (model line changed by hand) is replaced only with --yes, or after one \
         question for the whole list in a terminal; each replaced file is copied first under \
         .meowkit/backups/ (listed by `mewkit backups`; copy a file back by hand to undo). An edited file (changed beyond its model line) is never \
         written; it is named with the reason. Without --yes and without a terminal, when an \
         edited-model file would be replaced, nothing is written and the exit code is 1 (JSON: \
         `need_confirmation`).\n\nClaude Code reads an edited `.claude/agents/` file on its next \
         delegation, with no restart. Which key wins: `mewkit agents model list --help`."
    )]
    Apply(ApplyArgs),
    /// Set one tier's or agent's model in the config, then write the agent files it concerns.
    #[command(
        long_about = "Set one key of a runtime's model section in the config, then write the \
         agent files it concerns (the same rules as `apply`). NAME is a tier (haiku, sonnet, opus, \
         fable) or an agent the kit ships; an agent the kit ships but this install lacks gets the \
         key, with a warning.\n\nThe value is checked for the runtime first; a value it cannot use \
         (and any value for Grok or Pi, which have no per-agent model field) writes nothing and \
         exits 2. `--model inherit` writes no pin, so the session's model applies.\n\n--scope \
         project (the default in a project) edits .meowkit/config.yaml, a committed file: \
         teammates get the change. --scope user (the default with --global) edits \
         ~/.meowkit/config.yaml; a project key for the same agent or tier still decides, and the \
         output says so.\n\nThe config is edited line by line (comments and order kept), loaded \
         with the real file's rules before it replaces it, and backed up first under \
         .meowkit/backups/; a line about the config change goes to stderr, the `apply` result to \
         stdout. Which key wins: `mewkit agents model list --help`."
    )]
    Set(SetArgs),
    /// Remove one tier's or agent's model key from the config, then rewrite the files it concerns.
    #[command(
        long_about = "Remove one key of a runtime's model section (and the section line, when \
         it was the last key), then write the agent files it concerns, so they return to the next \
         level's model. A key that is not there: exit 0, `nothing to reset`.\n\n--scope and the \
         edit, check and backup rules are those of `set`. Which key wins: `mewkit agents model \
         list --help`."
    )]
    Reset(ResetArgs),
    /// Record a hand-edited model line as the agent's config key.
    #[command(
        long_about = "Record the model line someone changed by hand in an installed agent file \
         (status edited-model) as that agent's key in the config, so the file reads in-sync and \
         later upgrades treat the model as configured. Any other status exits 2 with what to do. \
         The value must be usable on the runtime (exit 2 otherwise).\n\nWithout adopt, `upgrade` \
         still delivers the new kit's prompt to an edited-model file and carries the hand model \
         over, as long as the previous kit is in the cache; a file changed beyond its model line \
         is kept whole.\n\n--scope as for `set`. With --scope user, when the project config \
         already has a key for the agent, a user key would change nothing: adopt says so and \
         writes nothing."
    )]
    Adopt(AdoptArgs),
}

/// Which config file `set` and `reset` edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ConfigLevel {
    /// .meowkit/config.yaml, committed with the project.
    Project,
    /// ~/.meowkit/config.yaml, yours only.
    User,
}

#[derive(Args, Debug)]
pub struct Scope {
    /// Runtimes to cover (comma-separated); default: every installed one.
    #[arg(long, value_name = "TARGETS")]
    pub target: Vec<String>,
    /// The home-directory install instead of this project's (reads only the user config).
    #[arg(long)]
    pub global: bool,
    /// Print one JSON document instead of text.
    #[arg(long)]
    pub json: bool,
    /// The kit to compare against; default: the installed kit, from the cache.
    #[command(flatten)]
    pub kit: KitArgs,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    #[command(flatten)]
    pub scope: Scope,
}

#[derive(Args, Debug)]
pub struct ExplainArgs {
    /// The agent, by name (e.g. tester).
    pub agent: String,
    #[command(flatten)]
    pub scope: Scope,
}

#[derive(Args, Debug)]
pub struct ApplyArgs {
    /// One agent to apply; default: every agent.
    pub agent: Option<String>,
    /// Show what would be written and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Replace edited-model files without asking.
    #[arg(long, short = 'y')]
    pub yes: bool,
    #[command(flatten)]
    pub scope: Scope,
}

#[derive(Args, Debug)]
pub struct SetArgs {
    /// A tier (haiku, sonnet, opus, fable) or an agent name (e.g. tester).
    pub name: String,
    /// The model id for the runtime, or `inherit`.
    #[arg(long)]
    pub model: String,
    /// The config file to edit; default: project in a project, user with --global.
    #[arg(long = "scope", value_enum)]
    pub level: Option<ConfigLevel>,
    /// Show the config change and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Replace edited-model files without asking.
    #[arg(long, short = 'y')]
    pub yes: bool,
    #[command(flatten)]
    pub scope: Scope,
}

#[derive(Args, Debug)]
pub struct ResetArgs {
    /// A tier (haiku, sonnet, opus, fable) or an agent name (e.g. tester).
    pub name: String,
    /// The config file to edit; default: project in a project, user with --global.
    #[arg(long = "scope", value_enum)]
    pub level: Option<ConfigLevel>,
    /// Show the config change and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Replace edited-model files without asking.
    #[arg(long, short = 'y')]
    pub yes: bool,
    #[command(flatten)]
    pub scope: Scope,
}

#[derive(Args, Debug)]
pub struct AdoptArgs {
    /// The agent, by name (e.g. tester).
    pub agent: String,
    /// The config file to write; default: project in a project, user with --global.
    #[arg(long = "scope", value_enum)]
    pub level: Option<ConfigLevel>,
    /// Show the config change and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    #[command(flatten)]
    pub scope: Scope,
}

pub fn run(args: &AgentsArgs) -> Result<u8, Failure> {
    match &args.command {
        AgentsCommand::Model(ModelCommand::List(a)) => model_list::run(a),
        AgentsCommand::Model(ModelCommand::Explain(a)) => model_explain::run(a),
        AgentsCommand::Model(ModelCommand::Apply(a)) => model_apply::run(a),
        AgentsCommand::Model(ModelCommand::Set(a)) => model_set::run(&model_set::Edit {
            name: &a.name,
            change: model_set::Change::Set(&a.model),
            level: a.level,
            dry_run: a.dry_run,
            yes: a.yes,
            scope: &a.scope,
        }),
        AgentsCommand::Model(ModelCommand::Adopt(a)) => model_adopt::adopt(a),
        AgentsCommand::Model(ModelCommand::Reset(a)) => model_set::run(&model_set::Edit {
            name: &a.name,
            change: model_set::Change::Reset,
            level: a.level,
            dry_run: a.dry_run,
            yes: a.yes,
            scope: &a.scope,
        }),
    }
}
