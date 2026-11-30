'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const repo = path.resolve(__dirname, '..');
const skillScript = (skill, name) => path.join(repo, '.claude/skills', skill, 'scripts', name);
const run = (exe, args, input) => spawnSync(exe, args, { cwd: repo, input, encoding: 'utf8' });
const jsonScript = (skill, name, input) => {
  const result = run('python3', [skillScript(skill, name)], JSON.stringify(input));
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout);
};

test('dependency graph reconciles links declared at either end', () => {
  let graph = jsonScript('planning-engine', 'dep-graph.py', [
    { key: 'A', blocked_by: ['B'] }, { key: 'B' }, { key: 'C' },
  ]);
  assert.deepEqual(graph.adjacency.B.blocks, ['A']);
  assert.deepEqual(graph.orphans, ['C']);
  graph = jsonScript('planning-engine', 'dep-graph.py', [
    { key: 'A', blocked_by: ['B'] }, { key: 'B', blocked_by: ['A'] },
  ]);
  assert.ok(graph.cycles.length > 0);
  assert.deepEqual(graph.critical_path, []);
});

test('story gate states which delegated checks were not supplied', () => {
  const input = { project: 'ABC', records: [{ id: 'S1', title: 'Story', description: 'Details' }] };
  let result = jsonScript('story-sizer', 'check-auto-create-gating.py', input);
  assert.equal(result.status, 'ok');
  assert.match(result.message, /Not checked: duplicate search, source hash/);
  const crypto = require('node:crypto');
  input.duplicate_hits = [];
  input.paste_body = 'story';
  input.report_source_hash = crypto.createHash('sha256').update('story').digest('hex');
  result = jsonScript('story-sizer', 'check-auto-create-gating.py', input);
  assert.equal(result.status, 'ok');
  assert.doesNotMatch(result.message, /Not checked/);
});

test('verdict validation accepts FAIL without evidence but rejects PASS and WARN', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'eval-verdict-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const preset = fs.readFileSync(path.join(repo, '.claude/skills/rubric/rubrics/composition-presets/cli-tool.md'), 'utf8');
  const names = [...preset.matchAll(/^\s*- name:\s*(\S+)/gm)].map((m) => m[1]);
  assert.ok(names.length > 0);
  const file = path.join(dir, 'verdict.md');
  const verdict = (overall, score, hardFail, rubric) => `---\ntask: test\nevaluator_run: test\nrubric_preset: cli-tool\noverall: ${overall}\nweighted_score: ${score}\nhard_fail_triggered: ${hardFail}\nevaluator: test\n---\n${names.map((name) => `### ${name} — ${rubric}\n`).join('')}`;
  fs.writeFileSync(file, verdict('FAIL', 0, true, 'FAIL'));
  let result = run('bash', [skillScript('evaluate', 'validate-verdict.sh'), file]);
  assert.equal(result.status, 0, result.stderr);
  fs.writeFileSync(file, verdict('PASS', 1, false, 'PASS'));
  result = run('bash', [skillScript('evaluate', 'validate-verdict.sh'), file]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /evidence directory does not exist/);
  fs.mkdirSync(path.join(dir, 'verdict-evidence'));
  fs.writeFileSync(file, verdict('WARN', 0.5, false, 'WARN'));
  result = run('bash', [skillScript('evaluate', 'validate-verdict.sh'), file]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /evidence directory is empty/);
  fs.writeFileSync(file, verdict('FAIL', 0, true, 'FAIL'));
  result = run('bash', [skillScript('evaluate', 'validate-verdict.sh'), file]);
  assert.equal(result.status, 0, result.stderr);
});

test('capacity bin validates inputs and preserves valid packing', () => {
  const file = skillScript('planning-engine', 'capacity-bin.py');
  const invalid = [
    [{ tickets: [{ key: 'A', points: '5' }], capacity: 10 }, /tickets\[0\]\.points/],
    [{ tickets: [{ points: 5 }], capacity: 10 }, /tickets\[0\]\.key/],
    [{ tickets: [{ key: 'A', points: -1 }], capacity: 10 }, /points/],
    [{ tickets: [{ key: 'A', points: true }], capacity: 10 }, /points/],
    [{ tickets: {}, capacity: 10 }, /tickets/],
    [{ tickets: [], capacity: '10' }, /capacity/],
  ];
  for (const [input, message] of invalid) {
    const result = run('python3', [file], JSON.stringify(input));
    assert.equal(result.status, 1);
    assert.match(JSON.parse(result.stdout).error, message);
    assert.doesNotMatch(result.stderr, /Traceback/);
  }
  const result = jsonScript('planning-engine', 'capacity-bin.py', {
    capacity: 5, tickets: [{ key: 'A', points: 5 }, { key: 'B', points: null }],
  });
  assert.equal(result.fits[0].key, 'A');
  assert.equal(result.unestimated[0].key, 'B');
  assert.equal(result.remaining_capacity, 0);
});
