# Worktree Command Reference

Option tables, JSON field docs and usage for the script verbs: `create`, `remove`, `list`, `status`, `prune`, `info`, `review-pr` and `review-pr-cleanup`. There is no `merge` verb: SKILL.md's merge action is plain `git merge --no-ff`.

## Table of Contents

- [info](#info)
- [list](#list)
- [status](#status)
- [create](#create)
- [remove](#remove)
- [prune](#prune)
- [review-pr](#review-pr)
- [review-pr-cleanup](#review-pr-cleanup)
- [Global Options](#global-options)
- [Error Codes](#error-codes)

---

## info

Returns repo metadata used as a pre-flight check before creating worktrees.

```bash
node scripts/worktree.cjs info --json
```

### JSON Output Fields

| Field | Type | Description |
|-------|------|-------------|
| `info` | `true` | Marker indicating info response |
| `repoType` | `"standalone" \| "monorepo"` | Detected via `.gitmodules` |
| `gitRoot` | `string` | Absolute path to git root |
| `baseBranch` | `string` | Feature mode: auto-detected `dev → develop → main → master`. `--orchestrated`: the current branch (detached HEAD → `DETACHED_HEAD`). `--base` overrides both |
| `worktreeRoot` | `string` | Where worktrees will be created: `<main checkout>/.worktrees` unless `WORKTREE_ROOT` is set |
| `worktreeRootSource` | `string` | `default (.worktrees/)` or `WORKTREE_ROOT env` |
| `projects` | `array` | Monorepo submodule list (empty for standalone) |
| `envFiles` | `string[]` | `.env*` files found at repo root |
| `projectEnvFiles` | `object` | Per-project env files (monorepo only) |
| `dirtyState` | `boolean` | Whether working tree has uncommitted changes |
| `dirtyDetails` | `object \| null` | `{modified, staged, untracked, total}` |

---

## list

Lists all registered worktrees.

```bash
node scripts/worktree.cjs list --json
```

### JSON Output Fields

| Field | Type | Description |
|-------|------|-------------|
| `success` | `true` | |
| `worktrees` | `Worktree[]` | Array of worktree records |

**Worktree record:**

| Field | Type | Description |
|-------|------|-------------|
| `path` | `string` | Absolute filesystem path |
| `branch` | `string` | Checked-out branch name or `"detached"` / `"bare"` |
| `commit` | `string \| null` | HEAD commit SHA |
| `isMainWorktree` | `boolean` | Whether this is the primary worktree |
| `owner` | `string` | `main`; `kit` (ownership marker); `review` (review-pr worktree); `legacy` (unmarked, directly under `<main>/.worktrees/`); `foreign` (anything else) |
| `locked` | `boolean` | Whether worktree is locked |
| `prunable` | `boolean` | Whether git considers it stale |

---

## status

Health audit of all worktrees including divergence from base branch.

```bash
node scripts/worktree.cjs status --json
```

### JSON Output Fields

| Field | Type | Description |
|-------|------|-------------|
| `success` | `true` | |
| `currentWorktree` | `StatusWorktree \| null` | Worktree of current directory |
| `worktrees` | `StatusWorktree[]` | All worktrees with health data |

**StatusWorktree** (extends list record):

| Field | Type | Description |
|-------|------|-------------|
| `isCurrentWorktree` | `boolean` | Current CWD is inside this worktree |
| `branchExists` | `boolean` | Branch exists locally |
| `baseBranch` | `string \| null` | Detected base branch for this worktree |
| `dirtyState` | `boolean` | Has uncommitted changes |
| `dirtyDetails` | `object \| null` | `{modified, staged, untracked, total}` |
| `ahead` | `number` | Commits ahead of base branch |
| `behind` | `number` | Commits behind base branch |

---

## create

Creates a worktree. Two modes:

### Orchestrated mode (parallel agents)

```bash
node scripts/worktree.cjs create "{agent-name}" --orchestrated [--dry-run] --json
```

Places worktree at `<root>/{agent-name}` (default `<main>/.worktrees/{agent-name}`) on branch `parallel/{agent-name}-{timestamp}`.
Matches `.claude/skills/cook/references/parallel-execution-rules.md` Rule 3 exactly.

### Root and ownership (both modes)

The root is `<main checkout>/.worktrees/`, found from the common git dir, so a create run
inside a linked worktree lands in the same place. `--worktree-root`, then `WORKTREE_ROOT`,
override it and add a warning. On a real create in the default root the script writes
`.worktrees/.gitignore` holding `*` (never overwriting one), and after `git worktree add`
it writes `meowkit-owner.json` into the new worktree's private git dir. `remove` trusts that
marker. Dry-run writes nothing.

### Feature mode (standard)

```bash
node scripts/worktree.cjs create "{feature}" --prefix feat [--dry-run] --json
# Monorepo:
node scripts/worktree.cjs create "{project}" "{feature}" --prefix feat --json
```

### Options

| Option | Default | Description |
|--------|---------|-------------|
| `--orchestrated` | off | Parallel agent mode; `arg1` is agent name |
| `--prefix <type>` | `feat` | Branch prefix: `feat\|fix\|refactor\|docs\|test\|chore\|perf` |
| `--base <branch>` | auto | Override the base: feature mode detects it, `--orchestrated` uses the current branch |
| `--no-prefix` | off | Use feature name as-is (no prefix, preserves case/slashes) |
| `--worktree-root <path>` | `<main>/.worktrees` | Explicit directory for worktrees (warns) |
| `--checkout-submodules` | off | Run `git submodule update --init` after create |
| `--env <files>` | none | Comma-separated `.env` files to copy (legacy) |
| `--dry-run` | off | Show what would happen without executing |

### JSON Output Fields (success)

| Field | Type | Description |
|-------|------|-------------|
| `success` | `true` | |
| `dryRun` | `boolean` | Present and `true` when `--dry-run` |
| `worktreePath` | `string` | Absolute path of new worktree; give it to the agent as its working directory |
| `worktreeRootSource` | `string` | `default (.worktrees/)`, `--worktree-root flag` or `WORKTREE_ROOT env` |
| `branch` | `string` | Created/checked-out branch name |
| `baseBranch` | `string` | Branch worktree was created from |
| `agentName` | `string` | Agent name (orchestrated mode only) |
| `orchestrated` | `true` | Present in orchestrated mode |
| `envTemplatesCopied` | `array` | `[{from, to}]` — `.env*.example` → `.env*` |
| `envFilesCopied` | `string[]` | Legacy `--env` files copied |
| `warnings` | `string[]` | Non-fatal issues (sanitization, dirty state) |

---

## remove

Removes a worktree this script created and deletes its branch. Supports fuzzy matching by name, path, or branch.

```bash
node scripts/worktree.cjs remove "{agent-name}" [--discard-changes] [--dry-run] --json
```

**Candidates:** only worktrees whose `owner` is `kit` or `legacy` (`legacy` removal adds a warning).
**Match priority:** exact → prefix → contains (≥4 chars) over the candidates. Errors on 0 or >1 matches.
A term that matches only other worktrees fails with `FOREIGN_WORKTREE`; for a review worktree
the suggestion names `review-pr-cleanup --manifest`.

**Dirty guard:** `git status --porcelain` in the target must be empty (untracked files count),
or the command fails with `WORKTREE_DIRTY` and lists up to 10 paths. `--discard-changes` skips the
guard and passes `--force` to git. Ignored files are not checked and are deleted with the worktree.

### JSON Output Fields (success)

| Field | Type | Description |
|-------|------|-------------|
| `success` | `true` | |
| `dryRun` | `boolean` | Present when `--dry-run` |
| `removedPath` | `string` | Path of removed worktree |
| `owner` | `string` | `kit` or `legacy` |
| `branchDeleted` | `string \| null` | Branch name if deleted |
| `branchKept` | `string \| null` | Branch name if kept (not fully merged) |
| `warnings` | `string[]` | Non-fatal issues |

---

## prune

Removes stale worktree metadata from `.git/worktrees/`. Always dry-run first.

```bash
node scripts/worktree.cjs prune --dry-run --json
node scripts/worktree.cjs prune --json
```

### JSON Output Fields

| Field | Type | Description |
|-------|------|-------------|
| `success` | `true` | |
| `dryRun` | `boolean` | Whether this was a dry run |
| `message` | `string` | Human-readable summary |
| `entries` | `string[]` | Git's prune output lines |

---

## review-pr

Creates a detached, SHA-bound worktree at `.worktrees/review-pr-*` from a PR head, for review. Fetches `pull/N/head` from the PR's base remote and writes a manifest to `tasks/reviews/<session>/manifest.json`.

```bash
node scripts/worktree.cjs review-pr --pr <n> --remote <base-remote> --session <id> [--base <branch>] [--dry-run] --json
```

Required: `--pr` (positive integer), `--remote` (must be the base repo, not a fork), `--session` (letters, digits, `. _ -`). `--dry-run` validates and prints the manifest without fetching or creating anything. The output carries the manifest fields, including `worktreePath`, `ref` and the head SHA.

---

## review-pr-cleanup

Removes a review worktree. Accepts only a manifest path, or a sweep of stale sessions.

```bash
node scripts/worktree.cjs review-pr-cleanup --manifest tasks/reviews/<id>/manifest.json --json
node scripts/worktree.cjs review-pr-cleanup --sweep --dry-run --json   # --apply to execute
```

Removal proceeds only when the manifest nonce matches the in-worktree `.mewkit-review.json` and the target is a detached `.worktrees/review-pr-*` worktree; otherwise `CLEANUP_REFUSED`.

---

## Global Options

| Option | Description |
|--------|-------------|
| `--json` | Emit JSON on stdout (all commands). Required for LLM consumption. |
| `--dry-run` | Show what would happen without modifying git state. |
| `--discard-changes` | `remove` only: delete a worktree that holds uncommitted work. |
| `--help`, `-h` | Show help text. |

---

## Error Codes

All errors emit `{ success: false, error: { code, message, ...details } }` and exit 1.

| Code | Command | Cause |
|------|---------|-------|
| `NOT_GIT_REPO` | all | CWD is not inside a git repository |
| `GIT_VERSION_ERROR` | all | Git < 2.5 (no worktree support) |
| `NODE_VERSION_ERROR` | startup | Node.js < 18 |
| `MISSING_FEATURE` | create | No feature name provided |
| `MISSING_AGENT_NAME` | create --orchestrated | No agent name provided |
| `MISSING_ARGS` | create (monorepo) | Missing project or feature argument |
| `INVALID_FEATURE_NAME` | create | Name collapsed to empty after sanitization |
| `INVALID_AGENT_NAME` | create --orchestrated | Agent name collapsed to empty |
| `INVALID_BASE_BRANCH` | create | `--base` value contains shell metacharacters |
| `BASE_BRANCH_NOT_FOUND` | create | Explicit `--base` branch does not exist |
| `DETACHED_HEAD` | create --orchestrated | No current branch and no `--base` |
| `BRANCH_CHECKED_OUT` | create | Branch already checked out in another worktree |
| `WORKTREE_EXISTS` | create | Target directory already exists |
| `PROJECT_NOT_FOUND` | create (monorepo) | Project name not in `.gitmodules` |
| `MULTIPLE_PROJECTS_MATCH` | create (monorepo) | Ambiguous project name |
| `PROJECT_DIR_NOT_FOUND` | create (monorepo) | Submodule directory missing |
| `FETCH_FAILED` | create | Could not fetch remote branch |
| `WORKTREE_CREATE_FAILED` | create | `git worktree add` failed |
| `MKDIR_FAILED` | create | Cannot create worktrees directory |
| `SUBMODULE_CHECKOUT_FAILED` | create | Worktree created but submodule init failed |
| `INVALID_WORKTREE_ROOT` | create | `--worktree-root` or `WORKTREE_ROOT` path invalid |
| `MISSING_WORKTREE` | remove | No name/path argument provided |
| `WORKTREE_NOT_FOUND` | remove | No worktree matches search term |
| `MULTIPLE_WORKTREES_MATCH` | remove | Search term matches >1 worktree |
| `FOREIGN_WORKTREE` | remove | Term matches only worktrees this script did not create (`review`, `foreign`) |
| `WORKTREE_DIRTY` | remove | Target has uncommitted or untracked work and `--discard-changes` was not given |
| `WORKTREE_REMOVE_FAILED` | remove | `git worktree remove` failed |
| `WORKTREE_LIST_ERROR` | list/status/remove | `git worktree list` failed |
| `WORKTREE_PRUNE_FAILED` | prune | `git worktree prune` failed |
| `MISSING_SESSION` / `INVALID_SESSION` | review-pr | `--session` absent or not path-safe |
| `MISSING_PR` / `INVALID_PR` | review-pr | `--pr` absent or not a positive integer |
| `MISSING_REMOTE` / `INVALID_REMOTE` | review-pr | `--remote` absent or not a valid remote name |
| `REMOTE_NOT_FOUND` / `REMOTE_NOT_GITHUB` | review-pr | Remote missing or not a GitHub remote |
| `PR_FETCH_FAILED` | review-pr | Could not fetch `pull/N/head` |
| `WORKTREE_ADD_FAILED` | review-pr | `git worktree add` failed |
| `MISSING_MANIFEST` / `MANIFEST_NOT_FOUND` | review-pr-cleanup | No manifest path given, or none at that path |
| `INVALID_MANIFEST` | review-pr-cleanup | Manifest fails validation |
| `CLEANUP_REFUSED` | review-pr-cleanup | Ownership nonce or target check failed |
| `UNKNOWN_COMMAND` | main | Unrecognized command name |
