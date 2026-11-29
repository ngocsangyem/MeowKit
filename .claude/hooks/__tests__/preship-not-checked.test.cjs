// The ship check when no check reaches a verdict: a Rust, Go, Ruby or docs-only project (no
// marker the check knows), a Node project with no lint or test script and no tsconfig, a Python
// project with neither ruff nor flake8, or no changed files. Each is `not_checked`: exit 0 so the
// command still goes through, the reason named, and no PASS line or `passed` record anywhere.
// A check that runs still decides: a clean run is `passed`, a failing one blocks.
//
// Run with: node --test .claude/hooks/__tests__/

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');

const { runPreShipChecks, NO_PROJECT_MARKER } = require('../lib/preship-checks.cjs');
const { decidePreShip } = require('../lib/core/pre-ship.cjs');

const REPO = path.resolve(__dirname, '../../..');
const CC_SHELL = path.join(REPO, '.claude/hooks/pre-ship.cjs');
const CODEX_SHELL = path.join(REPO, 'kit/overlays/codex/files/.codex/hooks/pre-ship.cjs');

const tempDir = (prefix) => fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
const git = (cwd, ...args) => execFileSync('git', args, { cwd, stdio: 'pipe' }).toString().trim();

function project(files) {
  const dir = tempDir('preship-nc-');
  for (const [rel, body] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, rel)), { recursive: true });
    fs.writeFileSync(path.join(dir, rel), body);
  }
  return dir;
}

/** Run the checks with PATH set to `pathValue` (the checks spawn with the process environment). */
function checks(dir, files, pathValue = process.env.PATH) {
  const saved = process.env.PATH;
  process.env.PATH = pathValue;
  try {
    return runPreShipChecks(dir, { files, rangeKnown: true }, { deadlineMs: 20000 });
  } finally {
    process.env.PATH = saved;
  }
}

/** Nothing in the result may read as a verified ship. */
function assertNotChecked(r, cause) {
  const all = [...r.stdout, ...r.stderr].join('\n');
  assert.equal(r.outcome, 'not_checked', all);
  assert.equal(r.cause, cause);
  assert.equal(r.exit, 0, 'not checked never blocks');
  assert.match(r.stderr[0], /^PRE-SHIP NOT CHECKED: no check reached a verdict/);
  assert.doesNotMatch(all, /PASS|passed/i, all);
}

const NO_MARKER = {
  rust: { 'Cargo.toml': '[package]\nname = "x"\n', 'src/main.rs': 'fn main() { let x: i32 = "s"; }\n' },
  go: { 'go.mod': 'module x\n', 'main.go': 'package main\nfunc main() { var x int = "s" }\n' },
  ruby: { Gemfile: "source 'https://rubygems.org'\n", 'app.rb': 'def x(\n' },
  'docs-only': { 'README.md': '# x\n' },
};

for (const [kind, files] of Object.entries(NO_MARKER)) {
  test(`${kind}: no project marker is not_checked and names what was looked for`, () => {
    const dir = project(files);
    const r = checks(dir, Object.keys(files));
    assertNotChecked(r, 'no_project_marker');
    assert.ok(r.stderr.includes(`  ${NO_PROJECT_MARKER}`), r.stderr.join('\n'));
    assert.match(r.stderr.join('\n'), /package\.json.*Package\.swift.*pyproject\.toml/);
  });
}

test('node: no lint or test script and no tsconfig is not_checked, with each SKIP as a reason', () => {
  const dir = project({ 'package.json': '{"name":"x"}\n', 'src/a.ts': 'const x: number = "s";\n' });
  const r = checks(dir, ['src/a.ts']);
  assertNotChecked(r, 'no_applicable_check');
  const reasons = r.stderr.join('\n');
  assert.match(reasons, /SKIP: No lint script in package\.json/);
  assert.match(reasons, /SKIP: No test script in package\.json/);
  assert.match(reasons, /SKIP: No tsconfig\.json found/);
});

test('python: neither ruff nor flake8 on PATH is not_checked, naming both', () => {
  const dir = project({ 'pyproject.toml': '[project]\nname = "x"\n', 'a.py': 'def x(:\n' });
  const r = checks(dir, ['a.py'], tempDir('preship-nc-empty-path-'));
  assertNotChecked(r, 'no_applicable_check');
  assert.match(r.stderr.join('\n'), /SKIP: No Python linter found \(ruff or flake8\)/);
});

test('no changed files is not_checked, not a pass', () => {
  const r = runPreShipChecks(project({ 'package.json': '{}' }), { files: [], rangeKnown: true });
  assertNotChecked(r, 'no_changed_files');
});

test('a check that runs clean is passed; one that fails still blocks', () => {
  const lint = (code) => ({ 'package.json': JSON.stringify({ scripts: { lint: `node -e "process.exit(${code})"` } }), 'src/a.js': '1;\n' });
  const ok = checks(project(lint(0)), ['src/a.js']);
  assert.equal(ok.outcome, 'passed', ok.stdout.join('\n'));
  assert.equal(ok.exit, 0);
  assert.ok(ok.stdout.includes('PRE-SHIP PASS: All checks passed. Ready to ship.'));
  const bad = checks(project(lint(1)), ['src/a.js']);
  assert.equal(bad.outcome, 'failed');
  assert.equal(bad.exit, 2);
});

/** A git repository holding a Rust project with a staged change. */
function rustRepo() {
  const dir = project({ ...NO_MARKER.rust, '.gitignore': '.meowkit/\n' });
  git(dir, 'init', '-q');
  git(dir, 'config', 'user.email', 'test@example.com');
  git(dir, 'config', 'user.name', 'test');
  git(dir, 'add', '-A');
  git(dir, 'commit', '-qm', 'base');
  fs.appendFileSync(path.join(dir, 'src/main.rs'), '// change\n');
  git(dir, 'add', 'src/main.rs');
  return dir;
}

const env = (dir) => ({ HOME: dir, PATH: process.env.PATH, CLAUDE_PROJECT_DIR: dir, ...(process.platform === 'win32' ? { SystemRoot: process.env.SystemRoot } : {}) });

function shipRecords(dir) {
  const file = path.join(dir, '.meowkit/telemetry/trace-log.jsonl');
  if (!fs.existsSync(file)) return [];
  return fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)).filter((r) => r.event === 'ship_check');
}

const OVERLAYS = path.join(REPO, 'kit/overlays');
const COMMAND = 'git commit -m x';

/**
 * Each runtime's ship-check shell: how to call it, how it says "allow", and the stream its
 * hook output goes to on exit 0. That stream is what the hook writes; whether the host shows
 * it to the model or the user is a live-host question these tests cannot answer.
 */
const SHELLS = {
  'claude-code': {
    file: CC_SHELL,
    stdin: (dir) => ({ session_id: 's', cwd: dir, hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: COMMAND } }),
    // The additionalContext JSON on stdout is the model-facing channel Claude Code documents.
    output: (r) => JSON.parse(r.stdout.trim()).hookSpecificOutput.additionalContext,
    allows: (r) => JSON.parse(r.stdout.trim()).hookSpecificOutput.permissionDecision === undefined,
  },
  codex: {
    file: CODEX_SHELL,
    stdin: (dir) => ({ cwd: dir, hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: COMMAND } }),
    output: (r) => r.stderr,
    allows: (r) => r.stdout === '',
  },
  cursor: {
    file: path.join(OVERLAYS, 'cursor/files/.cursor/hooks/pre-ship.cjs'),
    stdin: (dir) => ({ command: COMMAND, cwd: dir }),
    output: (r) => r.stderr,
    allows: (r) => JSON.parse(r.stdout).permission === 'allow',
  },
  grok: {
    file: path.join(OVERLAYS, 'grok/files/.grok/meowkit/hooks/pre-ship.cjs'),
    stdin: (dir) => ({ hookEventName: 'PreToolUse', toolName: 'run_terminal_cmd', toolInput: { command: COMMAND }, cwd: dir }),
    output: (r) => r.stderr,
    allows: (r) => r.stdout === '',
  },
  antigravity: {
    file: path.join(OVERLAYS, 'antigravity/files/.agents/meowkit-antigravity/hooks/pre-ship.cjs'),
    stdin: (dir) => ({ toolCall: { name: 'run_command', args: { CommandLine: COMMAND, Cwd: dir } }, workspacePaths: [dir] }),
    output: (r) => r.stderr,
    allows: (r) => JSON.parse(r.stdout).decision === 'allow',
  },
  'pi/omp (agents guard)': {
    file: path.join(OVERLAYS, 'agents/files/.agents/meowkit/hooks/guard.cjs'),
    argv: (dir) => [JSON.stringify({ toolName: 'bash', input: { command: COMMAND }, cwd: dir })],
    output: (r) => r.stderr,
    allows: (r) => JSON.parse(r.stdout).block === false,
  },
};

function runShell(shell, dir) {
  const args = shell.argv ? shell.argv(dir) : [];
  const input = shell.stdin ? JSON.stringify(shell.stdin(dir)) : '';
  const r = spawnSync(process.execPath, [shell.file, ...args], { cwd: dir, input, env: env(dir), encoding: 'utf8' });
  return { status: r.status, stdout: r.stdout, stderr: r.stderr };
}

/** One shell answer for a not_checked Rust ship: allowed, warned with the reason, no PASS. */
function assertWarned(name, shell, r, label) {
  assert.equal(r.status, 0, `${name} ${label}: ${r.stderr}`);
  assert.ok(shell.allows(r), `${name} ${label} keeps its non-blocking answer: ${r.stdout}`);
  const out = shell.output(r);
  assert.match(out, /PRE-SHIP NOT CHECKED: no check reached a verdict/, `${name} ${label}: ${out}`);
  assert.match(out, /looked for package\.json/, `${name} ${label} names the reason: ${out}`);
  assert.doesNotMatch(r.stdout + r.stderr, /PASS/, `${name} ${label}`);
}

for (const [name, shell] of Object.entries(SHELLS)) {
  test(`${name} shell: the same ship twice still warns NOT CHECKED with the reason on the replay`, () => {
    const dir = rustRepo();
    const first = runShell(shell, dir);
    assertWarned(name, shell, first, 'first run');
    const second = runShell(shell, dir);
    assertWarned(name, shell, second, 'replay');
    assert.match(second.stdout + second.stderr, /already ran/, `${name}: the second run is the replay`);
    assert.deepEqual(shipRecords(dir).map((x) => x.data.outcome), ['not_checked', 'not_checked']);
  });
}

test('combined install: after Claude Code runs the check, every other runtime\'s shell replays the warning', () => {
  const dir = rustRepo();
  assertWarned('claude-code', SHELLS['claude-code'], runShell(SHELLS['claude-code'], dir), 'first run');
  for (const [name, shell] of Object.entries(SHELLS).filter(([n]) => n !== 'claude-code')) {
    const r = runShell(shell, dir);
    assertWarned(name, shell, r, 'replay of the Claude Code result');
    assert.match(r.stdout + r.stderr, /already ran/, name);
  }
});

test('a failed check still blocks on the replay through the shell', () => {
  const dir = rustRepo();
  fs.writeFileSync(path.join(dir, 'package.json'), JSON.stringify({ scripts: { lint: 'node -e "process.exit(1)"' } }));
  git(dir, 'add', 'package.json');
  for (const label of ['first run', 'replay']) {
    const r = runShell(SHELLS.codex, dir);
    assert.match(r.stdout, /"permissionDecision":"deny"/, `${label}: ${r.stdout}`);
    assert.doesNotMatch(r.stdout + r.stderr, /NOT CHECKED/, label);
  }
});

test('the trace schema docs list every ship_check outcome the code writes', () => {
  const read = (rel) => fs.readFileSync(path.join(REPO, rel), 'utf8');
  const code = read('.claude/hooks/lib/preship-checks.cjs') + read('.claude/hooks/lib/core/pre-ship.cjs');
  const outcomes = [...new Set([...code.matchAll(/outcome: '([a-z_]+)'/g)].map((m) => m[1]))].sort();
  assert.deepEqual(outcomes, ['could_not_run', 'failed', 'not_checked', 'passed']);
  const schemaRow = read('.claude/skills/trace-analyze/references/trace-schema.md').split('\n').find((l) => l.startsWith('| `ship_check` |'));
  const guideRow = read('packages/docs/content/docs/guide/trace-and-benchmark.mdx').split('\n').find((l) => l.startsWith('| `ship_check` |'));
  for (const outcome of outcomes) {
    assert.ok(schemaRow.includes(`"${outcome}"`), `trace-schema.md is missing ${outcome}`);
    assert.ok(guideRow.includes(`\`${outcome}\``), `trace-and-benchmark.mdx is missing ${outcome}`);
  }
  assert.match(schemaRow, /not_checked`: no check reached a verdict[^|]*never evidence of a pass/);
});
