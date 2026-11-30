'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const script = path.resolve(__dirname, '../.claude/skills/stitch/scripts/stitch-quota.ts');
test('quota rejects invalid limits and state without overwriting it', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stitch-quota-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const run = (limit) => spawnSync(process.execPath, [script, 'check'], {
    encoding: 'utf8', env: { ...process.env, CLAUDE_PLUGIN_DATA: dir, STITCH_QUOTA_LIMIT: limit },
  });
  for (const limit of ['NaN', '-1', '0', '5credits', '1.5']) assert.notEqual(run(limit).status, 0, limit);
  assert.equal(run('10').status, 0);
  const file = path.join(dir, 'stitch/.stitch-quota.json');
  const invalid = JSON.stringify({ date: new Date().toISOString().slice(0, 10), count: -2, limit: 10 });
  fs.writeFileSync(file, invalid);
  assert.notEqual(run('10').status, 0);
  assert.equal(fs.readFileSync(file, 'utf8'), invalid);
  fs.writeFileSync(file, '{bad json');
  assert.notEqual(run('10').status, 0);
  assert.equal(fs.readFileSync(file, 'utf8'), '{bad json');
});
