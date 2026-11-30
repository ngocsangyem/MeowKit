'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

test('QA port discovery reports only the first successful browser open', () => {
  const doc = fs.readFileSync(path.join(__dirname, '../.claude/skills/qa/references/modes.md'), 'utf8');
  const block = doc.match(/Detect the running app[\s\S]*?```bash\n([\s\S]*?)```/);
  assert.ok(block, 'port discovery block exists');
  for (const [port, expected] of [['3000', ':3000'], ['4000', ':4000'], ['8080', ':8080'], ['', 'No app found']]) {
    const result = spawnSync('bash', ['-c', 'agent-browser() { [[ "$2" == "http://localhost:$TEST_PORT" ]]; }\n' + block[1]], {
      encoding: 'utf8', env: { ...process.env, TEST_PORT: port },
    });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout.trim().split('\n').length, 1);
    assert.ok(result.stdout.includes(expected), result.stdout);
  }
});
