// A `git add` chained before the commit in one command line (`git add x && git commit -m y`).
// The host runs the ship hook before the whole line, so the index does not hold those files yet;
// the check must still see them. Each add form is resolved the way git would stage it, and a
// form whose result cannot be known before it runs (dry run, interactive, patch) adds nothing
// beyond what is already staged.
//
// Run with: node --test .claude/hooks/__tests__/

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const { parseShipCommand } = require('../lib/ship-command.cjs');
const { changedFiles } = require('../lib/changed-files.cjs');
const { decidePreShip } = require('../lib/core/pre-ship.cjs');

/** A repository with `tracked.js` and `dir/old.js` committed, then edited, and `new.js` untracked. */
function repo(extra = {}) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'preship-add-')));
  const git = (...args) => execFileSync('git', args, { cwd: dir, encoding: 'utf8', stdio: 'pipe' });
  const write = (rel, body) => {
    fs.mkdirSync(path.dirname(path.join(dir, rel)), { recursive: true });
    fs.writeFileSync(path.join(dir, rel), body);
  };
  git('init', '-q');
  git('config', 'user.email', 't@example.com');
  git('config', 'user.name', 't');
  write('.gitignore', '.meowkit/\nignored.js\n');
  write('tracked.js', '1;\n');
  write('dir/old.js', '1;\n');
  for (const [rel, body] of Object.entries(extra)) write(rel, body);
  git('add', '-A');
  git('commit', '-qm', 'base');
  write('tracked.js', '2;\n');
  write('dir/old.js', '2;\n');
  write('new.js', '3;\n');
  write('ignored.js', '4;\n');
  return { dir, git, write };
}

const files = (dir, command) => {
  const ship = parseShipCommand(command, { root: dir });
  return changedFiles(dir, ship).files.sort();
};

test('the parser keeps each git add that runs before the commit', () => {
  const ship = parseShipCommand('git add a.js && git -C . add -A; git commit -m x && git add late.js');
  assert.equal(ship.kind, 'commit');
  assert.deepEqual(ship.adds, [['a.js'], ['-A']], 'an add after the commit is not part of it');
  assert.deepEqual(parseShipCommand('git commit -m x').adds, []);
  assert.deepEqual(parseShipCommand('git stage b.js && git commit').adds, [['b.js']]);
});

test('a chained add of named files ships those files', () => {
  const { dir } = repo();
  assert.deepEqual(files(dir, 'git commit -m x'), [], 'nothing staged yet');
  assert.deepEqual(files(dir, 'git add tracked.js new.js && git commit -m x'), ['new.js', 'tracked.js']);
  assert.deepEqual(files(dir, 'git add -- dir && git commit -m x'), ['dir/old.js']);
});

test('git add -A and git add . cover the whole tree; ignored files stay out', () => {
  const { dir } = repo();
  const all = ['dir/old.js', 'new.js', 'tracked.js'];
  assert.deepEqual(files(dir, 'git add -A && git commit -m x'), all);
  assert.deepEqual(files(dir, 'git add . && git commit -m x'), all);
  assert.deepEqual(files(dir, 'git add --all && git commit -m x'), all);
});

test('git add -u takes tracked changes only', () => {
  const { dir } = repo();
  assert.deepEqual(files(dir, 'git add -u && git commit -m x'), ['dir/old.js', 'tracked.js']);
  assert.deepEqual(files(dir, 'git add --update dir && git commit -m x'), ['dir/old.js']);
});

test('an add whose result is unknown before it runs adds nothing beyond the staged set', () => {
  const { dir, git } = repo();
  git('add', 'tracked.js');
  for (const add of ['git add -p', 'git add --patch new.js', 'git add -n .', 'git add --dry-run -A', 'git add -i', 'git add']) {
    assert.deepEqual(files(dir, `${add} && git commit -m x`), ['tracked.js'], add);
  }
});

test('a deleted file is not shipped for checking', () => {
  const { dir } = repo();
  fs.rmSync(path.join(dir, 'dir/old.js'));
  assert.deepEqual(files(dir, 'git add -A && git commit -m x'), ['new.js', 'tracked.js']);
});

test('a chained add of a file that fails lint blocks the commit', () => {
  // With no per-file linter the check runs the project's lint script, which here fails on bad.js.
  const lint = { 'package.json': JSON.stringify({ scripts: { lint: 'node -e "process.exit(require(\'fs\').existsSync(\'bad.js\') ? 1 : 0)"' } }) };
  const { dir, write } = repo(lint);
  write('bad.js', 'bad;\n');
  const env = { HOME: dir, PATH: process.env.PATH, CLAUDE_PROJECT_DIR: dir, ...(process.platform === 'win32' ? { SystemRoot: process.env.SystemRoot } : {}) };
  const r = decidePreShip({ root: dir, command: 'git add bad.js && git commit -m x', env, deadlineMs: 20000 });
  assert.equal(r.outcome, 'failed', [...r.stdout, ...r.stderr].join('\n'));
  assert.equal(r.exit, 2);
  const nothing = decidePreShip({ root: dir, command: 'git commit -m y', env, deadlineMs: 20000 });
  assert.equal(nothing.cause, 'no_changed_files', 'without the add nothing is staged');
});
