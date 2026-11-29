'use strict';
// changed-files.cjs — the files a ship action carries.
//
// A commit ships the staged set; `commit -a` / `--all` / `-am` also ships modified tracked files,
// and a `git add` chained before the commit in the same command line (`git add x && git commit`)
// ships what it will stage: the hook reads the index before that `git add` runs.
// A push, merge or pull request ships the commits not yet on the upstream; when no upstream is
// configured, the commits not on origin/HEAD. When neither resolves, the range is unknown and the
// caller decides what to run (`rangeKnown: false`).
//
// The repository is the hook input's `cwd`, not the project variable: after a session enters a
// worktree the project variable still names the starting checkout, while `cwd` follows the
// worktree.

const { spawnSync } = require('node:child_process');

function git(root, args) {
  const r = spawnSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], maxBuffer: 16 * 1024 * 1024 });
  return r.status === 0 ? r.stdout : null;
}

const lines = (out) => (out || '').split('\n').map((s) => s.trim()).filter(Boolean);

/** True when commit arguments ask git to stage modified tracked files itself. */
function commitsAll(args) {
  return args.some((a) => a === '--all' || /^-[a-zA-Z]*a[a-zA-Z]*$/.test(a));
}

/**
 * The files one `git add <args>` will stage, read before it runs. `-A`/`--all` and `-u`/`--update`
 * without a pathspec cover the whole tree, as in git 2.x; `-u` leaves untracked files out. A dry
 * run, an interactive or patch add, or a pathspec read from a file stages what cannot be known
 * here, so it adds nothing beyond what is already staged.
 */
function filesAddWillStage(root, args) {
  let all = false;
  let update = false;
  let unknown = false;
  let pathspecs = false;
  const paths = [];
  for (const a of args) {
    if (pathspecs || a === '-' || !a.startsWith('-')) paths.push(a);
    else if (a === '--') pathspecs = true;
    else if (a === '--all' || a === '--no-ignore-removal') all = true;
    else if (a === '--update') update = true;
    else if (/^--(dry-run|patch|interactive|edit|pathspec-from-file)/.test(a)) unknown = true;
    else if (/^-[a-zA-Z]+$/.test(a)) {
      if (a.includes('A')) all = true;
      if (a.includes('u')) update = true;
      if (/[npie]/.test(a)) unknown = true;
    }
  }
  if (unknown || (!paths.length && !all && !update)) return [];
  const spec = paths.length ? ['--', ...paths] : [];
  const tracked = lines(git(root, ['diff', '--name-only', '--diff-filter=ACMR', ...spec]));
  const untracked = update && !all ? [] : lines(git(root, ['ls-files', '--others', '--exclude-standard', '--full-name', ...spec]));
  return [...tracked, ...untracked];
}

function pushBase(root) {
  for (const ref of ['@{upstream}', 'origin/HEAD']) {
    if (git(root, ['rev-parse', '--verify', '--quiet', ref]) !== null) return ref;
  }
  return null;
}

/**
 * `{ files, rangeKnown }` for a parsed ship action. Deleted files are left out: there is
 * nothing on disk to lint or test.
 * @param {string} root
 * @param {{ kind: string, args: string[] }} ship
 */
function changedFiles(root, ship) {
  if (ship.kind === 'commit') {
    const staged = lines(git(root, ['diff', '--cached', '--name-only', '--diff-filter=ACMR']));
    const tracked = commitsAll(ship.args) ? lines(git(root, ['diff', '--name-only', '--diff-filter=ACMR'])) : [];
    const added = (ship.adds || []).flatMap((args) => filesAddWillStage(root, args));
    return { files: [...new Set([...staged, ...tracked, ...added])], rangeKnown: true };
  }
  const base = pushBase(root);
  if (!base) return { files: [], rangeKnown: false };
  return { files: lines(git(root, ['diff', '--name-only', '--diff-filter=ACMR', `${base}...HEAD`])), rangeKnown: true };
}

module.exports = { changedFiles, commitsAll, filesAddWillStage };
