'use strict';
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { classify, isDisposableCleanup } = require('../references/destructive-command-patterns.cjs');

for (const command of ['rm -rf / && rm -rf node_modules', 'rm -rf ~ ; rm -rf dist', 'rm -rf /home/u/build', 'rm -rf $HOME/.cache']) {
  assert.equal(isDisposableCleanup(command), false, command);
  assert.equal(classify(command).id, 'rm_recursive', command);
}
for (const command of ['rm -rf node_modules', 'rm -R ./dist']) assert.equal(isDisposableCleanup(command), true, command);
for (const command of ['rm -R /x', 'rm -Rf /x', 'rm -fR /x']) assert.equal(classify(command).id, 'rm_recursive', command);
for (const command of ['git push origin +main', 'git checkout -- .', 'git branch -D old', 'git push --delete origin old', 'docker volume rm data']) assert.ok(classify(command), command);
for (const command of ['git commit -m "fix truncate bug"', 'truncate -s 0 app.log', 'grep -rn "drop table" docs/', 'git push --force-with-lease origin feat']) assert.equal(classify(command), null, command);
for (const command of ['psql -c "DROP TABLE users"', 'psql -c "TRUNCATE orders"', 'git push --force origin main']) assert.equal(classify(command).severity, 'CRITICAL', command);
for (const command of ['git push --force; echo done', 'git push -f; echo done']) assert.equal(classify(command).id, 'git_force_push', command);
assert.equal(classify('(git push --force)').id, 'git_force_push');
for (const command of ['git push "--force" origin main', "git push '--force' origin main"]) assert.equal(classify(command).id, 'git_force_push');
assert.equal(classify('git push origin old -d; echo done').id, 'git_push_delete');
assert.equal(classify('git branch old -D; echo done').id, 'git_branch_delete');
assert.equal(classify('find . -delete; terraform destroy').severity, 'CRITICAL');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'careful-test-'));
try {
  const run = (environment, command = 'rm -rf /data') => {
    const result = spawnSync(process.execPath, [path.join(__dirname, 'check-careful.cjs')], {
      input: JSON.stringify({ tool_input: { command } }), encoding: 'utf8',
      env: { ...process.env, CLAUDE_PLUGIN_DATA: dir, NODE_ENV: '', APP_ENV: '', ENVIRONMENT: environment },
    });
    assert.equal(result.status, 0, result.stderr);
    return JSON.parse(result.stdout).hookSpecificOutput.permissionDecision;
  };
  assert.equal(run('nonprod'), 'ask');
  assert.equal(run('production'), 'deny');
  assert.equal(run('prod-us'), 'deny');
  assert.equal(run('production', 'find . -delete; terraform destroy'), 'deny');
  assert.equal(run('production', 'git push --force; echo done'), 'deny');
} finally { fs.rmSync(dir, { recursive: true, force: true }); }
