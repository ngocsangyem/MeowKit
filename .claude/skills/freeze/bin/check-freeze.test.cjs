'use strict';
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'freeze-test-'));
try {
  const boundary = path.join(dir, 'my dir');
  fs.mkdirSync(boundary);
  fs.writeFileSync(path.join(dir, 'freeze-dir.txt'), `${boundary}/\n`);
  const run = (tool, toolInput) => {
    const result = spawnSync(process.execPath, [path.join(__dirname, 'check-freeze.cjs')], {
      input: JSON.stringify({ tool_name: tool, tool_input: toolInput, cwd: dir }), encoding: 'utf8',
      env: { ...process.env, CLAUDE_PLUGIN_DATA: dir },
    });
    assert.equal(result.status, 0, result.stderr);
    return JSON.parse(result.stdout).hookSpecificOutput?.permissionDecision || 'allow';
  };
  for (const tool of ['Edit', 'Write', 'MultiEdit']) {
    assert.equal(run(tool, { file_path: path.join(boundary, 'inside') }), 'allow');
    assert.equal(run(tool, { file_path: `${boundary}/../outside` }), 'deny');
  }
  assert.equal(run('NotebookEdit', { notebook_path: 'my dir/inside.ipynb' }), 'allow');
  assert.equal(run('NotebookEdit', { notebook_path: '../outside.ipynb' }), 'deny');
  const skill = fs.readFileSync(path.join(__dirname, '../SKILL.md'), 'utf8');
  assert.match(skill, /matcher: Edit\|MultiEdit\|NotebookEdit/);
  assert.match(skill, /matcher: Write/);
} finally { fs.rmSync(dir, { recursive: true, force: true }); }
