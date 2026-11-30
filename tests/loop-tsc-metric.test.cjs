'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

test('type-error metric distinguishes missing or failed compiler from zero errors', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'loop-tsc-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const doc = fs.readFileSync(path.join(__dirname, '../.claude/skills/loop/references/config-and-metrics.md'), 'utf8');
  const match = doc.match(/# tsc type errors[^\n]*\n([\s\S]*?)```/);
  assert.ok(match);
  const run = () => spawnSync('bash', ['-c', match[1]], { cwd: dir, encoding: 'utf8' });
  assert.notEqual(run().status, 0);
  const bin = path.join(dir, 'node_modules/.bin/tsc');
  fs.mkdirSync(path.dirname(bin), { recursive: true });
  const compiler = (script) => fs.writeFileSync(bin, `#!/bin/sh\n${script}\n`, { mode: 0o755 });
  compiler('exit 0');
  assert.equal(run().stdout.trim(), '0');
  compiler('echo "file.ts: error TS1234"; echo "file.ts: error TS2345"; exit 2');
  assert.equal(run().stdout.trim(), '2');
  compiler('echo "compiler crashed" >&2; exit 1');
  assert.notEqual(run().status, 0);
});
