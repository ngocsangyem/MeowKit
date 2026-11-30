'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const script = path.resolve(__dirname, '../.claude/skills/stitch/scripts/stitch-write-output.ts');
test('stitch output chooses a plan rather than archive and validates URLs before creating folders', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stitch-output-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, 'tasks/plans/archive'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'tasks/plans/261129-test'));
  fs.writeFileSync(path.join(dir, 'tasks/plans/261129-test/plan.md'), '# Plan');
  const run = (data) => spawnSync(process.execPath, [script, '--input', JSON.stringify(data)], { cwd: dir, encoding: 'utf8' });
  const rejected = run({ screenId: 'bad', projectId: 'x', imageUrl: 'https://example.invalid/img' });
  assert.notEqual(rejected.status, 0);
  assert.equal(fs.existsSync(path.join(dir, 'tasks/designs')), false);
  const valid = run({ screenId: 'ok', projectId: 'x' });
  assert.equal(valid.status, 1, valid.stderr); // No URL means there is nothing to write.
  assert.match(valid.stderr, /Nothing written/);
  assert.equal(fs.existsSync(path.join(dir, 'tasks/designs/261129-test/ok')), true);
  assert.equal(fs.existsSync(path.join(dir, 'tasks/designs/archive')), false);
});
