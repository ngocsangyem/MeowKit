'use strict';
// preship-checks.cjs — the lint, test and type-check block the ship check runs.
//
// Scope is the files the ship action carries (lib/changed-files.cjs):
//   lint        the changed files, when a linter that takes file arguments is installed;
//               otherwise the project's own lint script, project-wide
//   tests       only those the runner can relate to the changed files (vitest `related`,
//               jest `--findRelatedTests`). A runner with no such mode runs no tests, and the
//               output says so — lint and type-check still run. When the runner relates no test
//               to the change it still exits 0; its JSON report's test count tells that apart
//               from a pass, so zero tests is named instead of printed as PASS
//   type-check  project-wide, because a change can break a caller in a file it never touched
//
// Each check is detected before it runs, and an absent optional tool is a named SKIP rather than
// a silent pass or a false failure. Tool discovery attempts the spawn and reads "no such
// executable" instead of scanning the search path, so the probe and the launch cannot disagree.
//
// Two outcomes block, kept apart because they mean different things: `failed` is a check that
// ran and reported a problem; `could_not_run` is a check that gave no verdict — a required tool
// missing or failing to start, or a check stopped at the deadline. A failure anywhere wins over
// could-not-run, since a known problem leaves nothing for a human to judge.
//
// `not_checked` does not block: no check reached a verdict because none applies — no project
// marker this file knows, only optional tools that are absent, or no changed files. It exits 0
// so such projects can still commit, and it never prints PASS: a ship that nothing verified must
// not read, to the model or in the trace, like one that was verified. `passed` needs at least one
// check that ran and exited clean; a runner that related zero tests is not one.
//
// Every spawn shares one deadline shorter than the host's hook timeout: a host that kills a
// hook prints nothing, so a slow check is stopped here and reported as not finished.
//
// Child output is discarded on purpose: only the verdict is useful, and a runner's full output
// would bury the summary the model has to act on.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

/** Below the 300 s the registrations give the ship-check hook. */
const DEFAULT_DEADLINE_MS = 270_000;
const JS_FILE = /\.(?:[cm]?[jt]sx?|vue)$/;
const PY_FILE = /\.py$/;
const SWIFT_FILE = /\.swift$/;
const ESLINT_CONFIG = ['eslint.config.js', 'eslint.config.mjs', 'eslint.config.cjs', 'eslint.config.ts', '.eslintrc', '.eslintrc.js', '.eslintrc.cjs', '.eslintrc.json', '.eslintrc.yml', '.eslintrc.yaml'];
const NO_RELATED_TESTS = 'Tests did not run: the test runner cannot name the tests related to the changed files (lint and type-check only).';
const ZERO_RELATED_TESTS = 'Tests did not run: no test relates to the changed files (lint and type-check only).';
const NO_PROJECT_MARKER = 'No project type the ship check knows: looked for package.json (Node), Package.swift (Swift), pyproject.toml, setup.py or pytest.ini (Python) at the project root.';

function exists(root, rel) {
  try { return fs.statSync(path.join(root, rel)).isFile(); } catch { return false; }
}

function readPackage(root) {
  try { return JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')); } catch { return null; }
}

/** True when the failure was "this executable does not exist" rather than a check result. */
const isMissingExecutable = (result) => Boolean(result.error && result.error.code === 'ENOENT');

/**
 * Windows cannot spawn `npm` by bare name without a shell: it is a `.cmd` shim, and Node
 * refuses to run a `.cmd` directly. Find the shim on PATH ourselves so a missing tool still
 * reads as ENOENT, then run it through cmd.exe. Only npm comes here, and its arguments are
 * fixed words from this file, so nothing a repository controls reaches the command line.
 */
function findOnWindowsPath(name) {
  // npm ships as a .cmd shim; a fixed list keeps PATHEXT out of the environment a guard reads.
  const exts = ['.cmd', '.exe'];
  for (const dir of (process.env.PATH || '').split(path.delimiter).filter(Boolean)) {
    for (const ext of exts) {
      const candidate = path.join(dir, name + ext);
      if (fs.existsSync(candidate)) return candidate;
    }
  }
  return null;
}

/**
 * A project's `node_modules/.bin/<tool>` is an extensionless sh shim next to a `.cmd` one, and
 * neither is spawnable on Windows. The shim names the real script, so run that with this node.
 */
function resolveLocalBinScript(command) {
  try {
    const shim = fs.readFileSync(command, 'utf8');
    const match = shim.match(/"\$basedir\/([^"]+\.[cm]?js)"/);
    if (match) {
      const script = path.resolve(path.dirname(command), match[1]);
      if (fs.existsSync(script)) return script;
    }
  } catch {
    // Not a readable shim: fall through to the plain spawn and let it report.
  }
  return null;
}

/** The spawnSync arguments for a command, adapted so Windows can start it. Identical elsewhere. */
function spawnPlan(command, args) {
  if (process.platform !== 'win32') return { command, args, options: {} };
  if (command === 'npm') {
    const shim = findOnWindowsPath(command);
    if (!shim) return null;
    return {
      command: 'cmd.exe',
      args: ['/d', '/s', '/c', `""${shim}" ${args.join(' ')}"`],
      options: { windowsVerbatimArguments: true },
    };
  }
  const script = path.isAbsolute(command) ? resolveLocalBinScript(command) : null;
  if (script) return { command: process.execPath, args: [script, ...args], options: {} };
  return { command, args, options: {} };
}

/** Collects output lines and the outcome tallies so the caller can render one summary. */
function createRunner(root, out, deadline, deadlineMs) {
  // verdicts counts checks that ran to an exit status, pass or fail; it tells `passed` from `not_checked`.
  const state = { run: '', failed: '', failCount: 0, notRun: '', notRunCount: 0, verdicts: 0, timedOut: false, missing: [] };

  const launch = (command, args) => {
    const remaining = deadline - Date.now();
    if (remaining <= 0) return { error: { code: 'ETIMEDOUT' } };
    const plan = spawnPlan(command, args);
    if (!plan) return { error: { code: 'ENOENT' } };
    return spawnSync(plan.command, plan.args, { cwd: root, stdio: 'ignore', shell: false, timeout: remaining, ...plan.options });
  };

  const record = (name, command, result, passLabel = name) => {
    out.push(`Running: ${name}`);
    state.run += ` ${name}`;
    if (!result.error && result.status === 0) {
      state.verdicts += 1;
      out.push(`  PASS: ${passLabel}`);
      return;
    }
    // A spawn error means the check gave no verdict; a non-zero exit is the verdict.
    if (result.error) {
      const code = result.error.code;
      if (code === 'ETIMEDOUT') {
        state.timedOut = true;
        out.push(`  DID NOT FINISH: ${name} (ship-check deadline of ${Math.round(deadlineMs / 1000)} s reached)`);
      } else if (code === 'ENOENT') {
        state.missing.push(path.basename(command));
        out.push(`  COULD NOT RUN: ${name} (${path.basename(command)} not found)`);
      } else {
        out.push(`  COULD NOT RUN: ${name} (${code || result.error.message || 'spawn error'})`);
      }
      state.notRun += ` ${name}`;
      state.notRunCount += 1;
      return;
    }
    out.push(`  FAIL: ${name}`);
    state.verdicts += 1;
    state.failed += ` ${name}`;
    state.failCount += 1;
  };

  /** Run and report; a missing executable means the check could not run. */
  const runCheck = (name, command, args) => record(name, command, launch(command, args));

  /** Run and report, unless the tool is not installed — then return false for the caller's SKIP. */
  const runIfInstalled = (name, command, args) => {
    const result = launch(command, args);
    if (isMissingExecutable(result)) return false;
    record(name, command, result);
    return true;
  };

  /**
   * Run a test runner that writes a JSON report and read its test count. `buildArgs(file)`
   * returns the arguments with the report flags for `file`, or without them when given null.
   * A clean exit with zero tests is named as tests not run; a count that cannot be read leaves
   * the plain PASS, so a parsing problem here never turns into a block.
   */
  const runTests = (name, command, buildArgs) => {
    let dir;
    try {
      dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mk-preship-'));
    } catch {
      return runCheck(name, command, buildArgs(null));
    }
    const report = path.join(dir, 'report.json');
    const result = launch(command, buildArgs(report));
    let total = null;
    try { total = Number(JSON.parse(fs.readFileSync(report, 'utf8')).numTotalTests); } catch { total = null; }
    // A temp dir another process holds open (an antivirus scan on Windows) is left behind
    // rather than turned into a verdict: cleanup is not a check.
    try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 3 }); } catch { /* left for the OS */ }
    const clean = !result.error && result.status === 0;
    if (clean && total === 0) {
      out.push(`Running: ${name}`, `  ${ZERO_RELATED_TESTS}`);
      state.run += ` ${name}`;
      return;
    }
    const counted = Number.isInteger(total) && total > 0;
    record(name, command, result, counted ? `${name} (${total} test${total === 1 ? '' : 's'})` : name);
  };

  return { state, runCheck, runIfInstalled, runTests };
}

/** A project's own copy of a Node tool; nothing here runs one through npx, which can fetch it. */
const localBin = (root, name) => path.join(root, 'node_modules', '.bin', name);

function nodeChecks(root, scope, out, { runCheck, runTests }) {
  out.push('Detected: Node.js project', '');
  const pkg = readPackage(root) || {};
  const scripts = pkg.scripts || {};
  const jsFiles = scope.files.filter((f) => JS_FILE.test(f));

  const eslint = localBin(root, 'eslint');
  if (scope.rangeKnown && jsFiles.length && fs.existsSync(eslint) && ESLINT_CONFIG.some((c) => exists(root, c))) {
    runCheck(`eslint (${jsFiles.length} changed file${jsFiles.length === 1 ? '' : 's'})`, eslint, jsFiles);
  } else if (scripts.lint) {
    runCheck('npm run lint (project-wide: no per-file linter found)', 'npm', ['run', 'lint']);
  } else {
    out.push('SKIP: No lint script in package.json');
  }

  const testScript = String(scripts.test || '');
  if (!scope.rangeKnown) out.push('Tests did not run: the commits this action ships could not be determined (no upstream or origin/HEAD).');
  else if (/\bvitest\b/.test(testScript) && fs.existsSync(localBin(root, 'vitest'))) {
    const reportArgs = (report) => (report ? ['--reporter=json', `--outputFile=${report}`] : []);
    runTests('vitest related', localBin(root, 'vitest'), (report) => ['related', '--run', '--passWithNoTests', ...reportArgs(report), ...scope.files]);
  } else if (/\bjest\b/.test(testScript) && fs.existsSync(localBin(root, 'jest'))) {
    const reportArgs = (report) => (report ? ['--json', `--outputFile=${report}`] : []);
    runTests('jest --findRelatedTests', localBin(root, 'jest'), (report) => [...reportArgs(report), '--passWithNoTests', '--findRelatedTests', ...scope.files]);
  } else out.push(testScript ? NO_RELATED_TESTS : 'SKIP: No test script in package.json');

  // The project's own compiler only: `npx tsc` with no terminal installs whatever registry
  // package is named `tsc` without asking. Absent, it is an optional tool like eslint: a SKIP.
  const tsc = localBin(root, 'tsc');
  if (!exists(root, 'tsconfig.json')) out.push('SKIP: No tsconfig.json found');
  else if (fs.existsSync(tsc)) runCheck('tsc --noEmit', tsc, ['--noEmit']);
  else out.push('SKIP: typescript not installed locally');
}

function pythonChecks(root, scope, out, { runIfInstalled }) {
  out.push('Detected: Python project', '');
  const pyFiles = scope.rangeKnown ? scope.files.filter((f) => PY_FILE.test(f)) : ['.'];
  if (!pyFiles.length) out.push('SKIP: No changed Python files to lint');
  else if (!runIfInstalled('ruff check', 'ruff', ['check', ...pyFiles]) && !runIfInstalled('flake8', 'flake8', pyFiles)) {
    out.push('SKIP: No Python linter found (ruff or flake8)');
  }
  out.push(NO_RELATED_TESTS);
}

function swiftChecks(root, scope, out, { runCheck, runIfInstalled }) {
  out.push('Detected: Swift project', '');
  const swiftFiles = scope.rangeKnown ? scope.files.filter((f) => SWIFT_FILE.test(f)) : [];
  if (!scope.rangeKnown) {
    if (!runIfInstalled('swiftlint', 'swiftlint', [])) out.push('SKIP: swiftlint not installed');
  } else if (!swiftFiles.length) out.push('SKIP: No changed Swift files to lint');
  else if (!runIfInstalled('swiftlint', 'swiftlint', ['lint', ...swiftFiles])) out.push('SKIP: swiftlint not installed');
  runCheck('swift build', 'swift', ['build']);
  out.push(NO_RELATED_TESTS);
}

/**
 * The non-blocking result for a run where no check reached a verdict. The reasons are the SKIP
 * and did-not-run lines the run printed (or the missing project marker), repeated on stderr so
 * every runtime's shell and a replayed run-once result carry them.
 */
function notChecked(out, cause, reasons) {
  const lines = ['PRE-SHIP NOT CHECKED: no check reached a verdict, so this change is unverified. The command is not blocked.', ...reasons.map((r) => `  ${r.trim()}`)];
  out.push(...lines);
  return { exit: 0, stdout: out, stderr: lines, outcome: 'not_checked', cause };
}

/**
 * `{ exit, stdout, stderr, outcome, cause }` for the whole block; outcome is `passed`, `failed`,
 * `could_not_run` or `not_checked`.
 * @param {string} root
 * @param {{ files: string[], rangeKnown: boolean }} scope
 * @param {{ deadlineMs?: number }} [opts]
 */
function runPreShipChecks(root, scope, { deadlineMs = DEFAULT_DEADLINE_MS } = {}) {
  const out = ['=== Pre-Ship Checks ===', ''];
  if (scope.rangeKnown && scope.files.length === 0) {
    return notChecked(out, 'no_changed_files', ['No changed files: nothing to lint or test.']);
  }
  out.push(scope.rangeKnown ? `Changed files: ${scope.files.length}` : 'Changed files: unknown (lint and type-check run project-wide)', '');
  const runner = createRunner(root, out, Date.now() + deadlineMs, deadlineMs);
  const { state } = runner;

  const node = exists(root, 'package.json');
  const swift = exists(root, 'Package.swift');
  const python = exists(root, 'pyproject.toml') || exists(root, 'setup.py') || exists(root, 'pytest.ini');
  const firstReason = out.length;
  if (node) nodeChecks(root, scope, out, runner);
  if (swift) swiftChecks(root, scope, out, runner);
  if (python) pythonChecks(root, scope, out, runner);
  const reasons = out.slice(firstReason).filter((l) => /^\s*(?:SKIP:|Tests did not run)/.test(l));

  out.push('', '=== Summary ===', `Checks run:${state.run}`);
  if (state.failCount > 0) {
    const stderr = [`PRE-SHIP BLOCKED:${state.failed} failed`];
    if (state.notRunCount > 0) stderr.push(`Also gave no verdict:${state.notRun}`);
    return { exit: 2, stdout: out, stderr, outcome: 'failed', cause: 'check_failed' };
  }
  if (state.notRunCount > 0) {
    const cause = state.timedOut ? 'timeout' : state.missing.length ? 'missing_tool' : 'spawn_error';
    const stderr = [`PRE-SHIP COULD NOT RUN:${state.notRun} gave no verdict, so the change is unverified.`];
    if (state.timedOut) stderr.push(`A check did not finish within the ship-check deadline of ${Math.round(deadlineMs / 1000)} s.`);
    if (state.missing.length) stderr.push(`Not found: ${[...new Set(state.missing)].join(', ')}.`);
    return { exit: 2, stdout: out, stderr, outcome: 'could_not_run', cause };
  }
  if (state.verdicts === 0) {
    return node || swift || python ? notChecked(out, 'no_applicable_check', reasons) : notChecked(out, 'no_project_marker', [NO_PROJECT_MARKER]);
  }
  out.push('PRE-SHIP PASS: All checks passed. Ready to ship.');
  return { exit: 0, stdout: out, stderr: [], outcome: 'passed', cause: '' };
}

module.exports = { isMissingExecutable, localBin, runPreShipChecks, spawnPlan, NO_PROJECT_MARKER, NO_RELATED_TESTS, ZERO_RELATED_TESTS };
