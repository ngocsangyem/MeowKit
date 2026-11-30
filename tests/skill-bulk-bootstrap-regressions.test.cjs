'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const root = path.resolve(__dirname, '..');
const bootstrap = path.join(root, '.claude/skills/bootstrap/scripts');
const run = (name, dir) => spawnSync('sh', [path.join(bootstrap, name), dir], { encoding: 'utf8' });
const write = (file, value) => { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, value); };

test('bootstrap recognizes Go and Rust source layouts without separate test directories', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'bootstrap-layout-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const go = path.join(dir, 'go');
  write(path.join(go, 'go.mod'), 'module example.test/project\n');
  write(path.join(go, 'main.go'), 'package main\nfunc main() {}\n');
  assert.equal(run('detect-stack.sh', go).stdout.trim(), 'go');
  assert.match(run('validate-bootstrap.sh', go).stdout, /MISSING: no Go test files/);
  write(path.join(go, 'main_test.go'), 'package main\nfunc TestMain(t *testing.T) {}\n');
  assert.equal(run('validate-bootstrap.sh', go).status, 0);
  write(path.join(go, 'main.go'), 'package main\n// [TODO]\n');
  assert.match(run('validate-bootstrap.sh', go).stdout, /PLACEHOLDER_LEAK/);
  fs.rmSync(path.join(go, 'main.go'));
  assert.equal(run('validate-bootstrap.sh', go).status, 1);
  const rust = path.join(dir, 'rust');
  write(path.join(rust, 'Cargo.toml'), '[package]\nname="test"\n');
  write(path.join(rust, 'src/main.rs'), 'fn main() {}\n');
  assert.equal(run('detect-stack.sh', rust).stdout.trim(), 'rust');
  assert.match(run('validate-bootstrap.sh', rust).stdout, /MISSING: no Rust integration or inline tests/);
  write(path.join(rust, 'src/main.rs'), 'fn main() {}\n#[test]\nfn smoke() {}\n');
  assert.equal(run('validate-bootstrap.sh', rust).status, 0);
  write(path.join(rust, 'src/main.rs'), '// [PROJECT_NAME]\n');
  assert.match(run('validate-bootstrap.sh', rust).stdout, /PLACEHOLDER_LEAK/);
  fs.rmSync(path.join(rust, 'src/main.rs'));
  assert.equal(run('validate-bootstrap.sh', rust).status, 1);
});

test('stack detection distinguishes a new workspace from unknown project files', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'bootstrap-empty-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, '.git'));
  fs.mkdirSync(path.join(dir, '.meowkit'));
  for (const host of ['.claude', '.agents', '.codex', '.cursor', '.grok', '.pi', '.omp', '.agent']) {
    fs.mkdirSync(path.join(dir, host));
    assert.equal(run('detect-stack.sh', dir).stdout.trim(), 'new-project', host);
  }
  assert.equal(run('detect-stack.sh', dir).stdout.trim(), 'new-project');
  write(path.join(dir, 'project.custom'), 'unknown');
  assert.equal(run('detect-stack.sh', dir).stdout.trim(), 'unknown');
});

test('bulk safety checklist previews every example and scopes rollback to recorded keys', () => {
  const doc = fs.readFileSync(path.join(root, '.claude/skills/jira-bulk/references/safety-checklist.md'), 'utf8');
  const commands = doc.split('\n').filter((line) => line.includes('jira-as.sh bulk transition'));
  assert.ok(commands.length >= 3);
  for (const command of commands) assert.match(command, /--dry-run/);
  assert.match(doc, /key in \(KEY-1, KEY-2\)/);
  assert.doesNotMatch(doc, /updated >= -1h/);
  assert.match(doc, /original status/i);
});
