// Every Claude Code hook behaviour says what it becomes on each other runtime.
//
// A handler added to handlers.json without a coverage row fails here, so the gap between
// runtimes is written down when it opens rather than discovered later.
//
// Run with: node --test .claude/hooks/__tests__/

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const HOOKS = path.resolve(__dirname, '..');
const ROOT = path.resolve(HOOKS, '../..');
const coverage = JSON.parse(fs.readFileSync(path.join(HOOKS, 'hook-coverage.json'), 'utf8'));
const handlersFile = JSON.parse(fs.readFileSync(path.join(HOOKS, 'handlers.json'), 'utf8'));
const handlers = Array.isArray(handlersFile) ? handlersFile : handlersFile.handlers;
const closure = JSON.parse(fs.readFileSync(path.join(HOOKS, 'core-closure.json'), 'utf8'));

// Every runtime the adapters know that has a hook surface, read from the adapters' own table,
// so a new adapter without a coverage column fails here instead of shipping unrecorded.
const SURFACE = JSON.parse(fs.readFileSync(path.join(ROOT, 'crates/mewkit-adapters/src/surface_table.json'), 'utf8'));
const RUNTIMES = SURFACE.runtimes.filter((r) => r.kinds && r.kinds.hooks && r.name !== 'claude-code').map((r) => r.name);
// Where each runtime's installed files come from. Pi and OMP run the scripts in the tree they
// share with Codex, from a module in their own folder.
const BUNDLE_ROOTS = {
  codex: ['kit/overlays/codex/files'],
  cursor: ['kit/overlays/cursor/files'],
  grok: ['kit/overlays/grok/files'],
  pi: ['kit/overlays/agents/files', 'kit/overlays/pi/files'],
  omp: ['kit/overlays/agents/files', 'kit/overlays/omp/files'],
  antigravity: ['kit/overlays/antigravity/files'],
};
// The hook entry points each bundle ships: scripts a host or a runtime module runs, not libraries.
const ENTRY_DIRS = {
  codex: ['kit/overlays/codex/files/.codex/hooks'],
  cursor: ['kit/overlays/cursor/files/.cursor/hooks'],
  grok: ['kit/overlays/grok/files/.grok/meowkit/hooks'],
  pi: ['kit/overlays/agents/files/.agents/meowkit/hooks', 'kit/overlays/pi/files/.pi/extensions'],
  omp: ['kit/overlays/agents/files/.agents/meowkit/hooks', 'kit/overlays/omp/files/.omp/hooks/pre', 'kit/overlays/omp/files/.omp/hooks/post'],
  antigravity: ['kit/overlays/antigravity/files/.agents/meowkit-antigravity/hooks'],
};

// Files an install writes rather than copies from a bundle, and the kit text each is written
// from: every runtime that reads AGENTS.md gets kit/overlays/shared/AGENTS.md merged unchanged
// as one block (crates/mewkit-adapters/src/agents_block.rs). The file always exists after an
// install, so naming it proves nothing; a cell pointing there must name the text it relies on.
// This test checks that text against the kit source; the adapters crate test
// installed_agents_md_carries_ledger_text installs each runtime and checks the AGENTS.md it wrote.
const INSTALL_WRITTEN = { 'AGENTS.md': 'kit/overlays/shared/AGENTS.md' };

/**
 * Why a cell's `where` does not hold for `runtime`, or null. A shipped script must exist in one
 * of the runtime's bundles; a file the install writes must contain the cell's `carries` text.
 */
function whereProblem(runtime, where, carries) {
  const file = where.split(' ')[0];
  if (Object.hasOwn(INSTALL_WRITTEN, file)) {
    if (typeof carries !== 'string' || !carries.trim()) return `${file} is written by the install: name the text it relies on in carries.${runtime}`;
    const emitted = fs.readFileSync(path.join(ROOT, INSTALL_WRITTEN[file]), 'utf8');
    return emitted.includes(carries) ? null : `${file} as installed does not contain: ${carries}`;
  }
  return BUNDLE_ROOTS[runtime].some((root) => fs.existsSync(path.join(ROOT, root, file))) ? null : `${file} is missing`;
}

/** `behaviour.runtime: problem` for each handler cell other than not-ported whose `where` does not hold. */
function handlerCellProblems(doc) {
  const out = [];
  for (const [name, row] of Object.entries(doc.handlers)) {
    for (const runtime of RUNTIMES) {
      if (row[runtime] === 'not-ported') continue;
      const where = row.where && row.where[runtime];
      if (typeof where !== 'string' || !where.trim()) {
        out.push(`${name}.${runtime}: ${row[runtime]} but names no hook in where.${runtime}`);
        continue;
      }
      const problem = whereProblem(runtime, where, row.carries && row.carries[runtime]);
      if (problem) out.push(`${name}.${runtime}: ${problem}`);
    }
  }
  return out;
}

/** `runtime: path` for each hook entry a bundle ships that no coverage row names. */
function unrecordedEntries(doc) {
  const named = [];
  for (const row of Object.values(doc.safety || {})) for (const entry of Object.values(row)) named.push(entry.where || '', entry.note || '');
  for (const row of Object.values(doc.handlers || {})) named.push(...Object.values(row.where || {}));
  const out = [];
  for (const runtime of RUNTIMES) {
    const extra = Object.keys((doc.runtimeOnly || {})[runtime] || {});
    for (const dir of ENTRY_DIRS[runtime] || []) {
      const abs = path.join(ROOT, dir);
      if (!fs.existsSync(abs)) continue;
      for (const name of fs.readdirSync(abs)) {
        if (!/\.(cjs|mjs|js|ts)$/.test(name)) continue;
        const rel = path.relative(BUNDLE_ROOTS[runtime].find((r) => dir.startsWith(r)), path.join(dir, name)).split(path.sep).join('/');
        if (!named.some((text) => text.includes(rel)) && !extra.includes(rel)) out.push(`${runtime}: ${rel}`);
      }
    }
  }
  return out;
}

// Runtimes whose guards were written from documentation. A row there says `ported` only
// with a record of the live run that showed it deny; until then it says `unverified`.
const PROBE_REQUIRED = ['antigravity'];

/** Each `runtime.behaviour` row that claims `ported` without a recorded denial. */
function portedWithoutProbe(doc) {
  const out = [];
  for (const [name, row] of Object.entries(doc.safety || {})) {
    for (const runtime of PROBE_REQUIRED) {
      const entry = row[runtime];
      if (!entry || entry.status !== 'ported') continue;
      const probe = entry.probe;
      const recorded = probe && typeof probe === 'object'
        && probe.observed === 'deny'
        && typeof probe.date === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(probe.date)
        && typeof probe.by === 'string' && probe.by.trim();
      if (!recorded) out.push(`${name}.${runtime}`);
    }
  }
  return out;
}

test('every handler in handlers.json has exactly one coverage row', () => {
  const names = [...new Set(handlers.map((h) => h.toggleKey))].sort();
  assert.deepEqual(Object.keys(coverage.handlers).sort(), names);
});

test('every handler row gives a known status per runtime and a reason', () => {
  for (const [name, row] of Object.entries(coverage.handlers)) {
    for (const runtime of RUNTIMES) assert.ok(coverage.statuses.includes(row[runtime]), `${name}.${runtime}`);
    assert.ok(typeof row.reason === 'string' && row.reason.trim(), `${name} needs a reason`);
  }
});

test('every shared behaviour is classified, and a ported one names a hook that exists', () => {
  const behaviours = [...Object.keys(closure.behaviours), 'session-context'].sort();
  assert.deepEqual(Object.keys(coverage.safety).sort(), behaviours);
  for (const [name, row] of Object.entries(coverage.safety)) {
    for (const runtime of RUNTIMES) {
      const entry = row[runtime];
      assert.ok(coverage.statuses.includes(entry.status), `${name}.${runtime}`);
      if (entry.status === 'not-ported') {
        assert.ok(entry.reason && entry.reason.trim(), `${name}.${runtime} needs a reason`);
        continue;
      }
      const problem = whereProblem(runtime, entry.where, entry.carries);
      assert.equal(problem, null, `${name}.${runtime}: ${problem}`);
    }
  }
});

test('a guard written from documentation is ported only with a recorded denial', () => {
  assert.deepEqual(portedWithoutProbe(coverage), []);
});

test('the probe rule refuses a ported row that has no probe record', () => {
  const doc = structuredClone(coverage);
  doc.safety.privacy.antigravity = { status: 'ported', where: doc.safety.privacy.antigravity.where };
  assert.deepEqual(portedWithoutProbe(doc), ['privacy.antigravity']);
  doc.safety.privacy.antigravity.probe = { date: '2026-11-22', observed: 'allow', by: 'maintainer' };
  assert.deepEqual(portedWithoutProbe(doc), ['privacy.antigravity'], 'a probe that saw no denial is not one');
  doc.safety.privacy.antigravity.probe.observed = 'deny';
  assert.deepEqual(portedWithoutProbe(doc), []);
});

test('an unverified row says where its documentation came from', () => {
  for (const [name, row] of Object.entries(coverage.safety)) {
    for (const runtime of RUNTIMES) {
      const entry = row[runtime];
      if (entry.status !== 'unverified') continue;
      assert.ok(entry.note && /https?:\/\//.test(entry.note), `${name}.${runtime} needs a note citing its source`);
    }
  }
});

test('the node-missing behaviour is recorded for every runtime', () => {
  for (const runtime of ['claude-code', ...RUNTIMES]) assert.ok(coverage.nodeMissing[runtime], runtime);
});

test('every runtime with a hook surface has a bundle and entry list here', () => {
  for (const runtime of RUNTIMES) {
    assert.ok(BUNDLE_ROOTS[runtime] && ENTRY_DIRS[runtime], `${runtime}: add its bundle and hook folders to this test and a column to hook-coverage.json`);
  }
});

test('a handler cell other than not-ported names a hook that exists; an unverified one cites its source', () => {
  assert.deepEqual(handlerCellProblems(coverage), []);
  for (const [name, row] of Object.entries(coverage.handlers)) {
    for (const runtime of RUNTIMES) {
      if (row[runtime] === 'unverified') assert.ok(row.notes && row.notes[runtime] && row.notes[runtime].trim(), `${name}.${runtime} needs notes.${runtime} citing its source`);
    }
    for (const runtime of Object.keys(row.where || {})) {
      assert.notEqual(row[runtime], 'not-ported', `${name}.${runtime} names a hook but says not-ported`);
    }
  }
});

test('every hook a runtime bundle ships is recorded', () => {
  assert.deepEqual(unrecordedEntries(coverage), []);
});

test('the shipped-hook rule catches a hook no row names', () => {
  const doc = structuredClone(coverage);
  delete doc.runtimeOnly.cursor['.cursor/hooks/mcp-gate.cjs'];
  assert.deepEqual(unrecordedEntries(doc), ['cursor: .cursor/hooks/mcp-gate.cjs']);
});

test('a claim at a file the install writes is checked against what the install writes, not its name', () => {
  const doc = structuredClone(coverage);
  const row = doc.handlers['capability-bootstrap'];
  row.codex = 'equivalent';
  row.where = { codex: 'AGENTS.md (capability block written at install, no hook script)' };
  assert.deepEqual(handlerCellProblems(doc), [
    'capability-bootstrap.codex: AGENTS.md is written by the install: name the text it relies on in carries.codex',
  ]);
  row.carries = { codex: 'Resolving a capability' };
  assert.deepEqual(handlerCellProblems(doc), [
    'capability-bootstrap.codex: AGENTS.md as installed does not contain: Resolving a capability',
  ]);
  // The rule is not vacuous: text the installed block does carry satisfies it.
  const carried = fs.readFileSync(path.join(ROOT, INSTALL_WRITTEN['AGENTS.md']), 'utf8').split('\n').find((l) => l.startsWith('## '));
  assert.ok(carried, 'the installed AGENTS.md block has a heading to cite');
  row.carries = { codex: carried };
  assert.deepEqual(handlerCellProblems(doc), []);
});

test('each runtime has a completion-upgrade note that matches its cell and says when it was last checked', () => {
  const hosts = (coverage.completionUpgrade || {}).hosts || {};
  assert.deepEqual(Object.keys(hosts).sort(), [...RUNTIMES].sort());
  for (const runtime of RUNTIMES) {
    const note = hosts[runtime];
    assert.equal(note.cell, coverage.handlers['pre-completion-check'][runtime], `completionUpgrade.hosts.${runtime}.cell`);
    for (const key of ['blocker', 'lastCheck', 'next']) assert.ok(typeof note[key] === 'string' && note[key].trim(), `completionUpgrade.hosts.${runtime}.${key}`);
    assert.match(note.lastCheck, /^(?:Not run: \S|[^:]*\d+\.\d+[^:]*, \d{4}-\d{2}-\d{2}: )/, `${runtime}: lastCheck gives a host version and date, or says it was not run and why`);
  }
});

test('the Codex completion check stays off: no pass can be recorded there, so no cell claims one', () => {
  for (const name of ['pre-completion-check', 'verification-evidence']) {
    assert.equal(coverage.handlers[name].codex, 'not-ported', `${name}.codex`);
    assert.equal((coverage.handlers[name].where || {}).codex, undefined, `${name} names no Codex hook`);
  }
});
