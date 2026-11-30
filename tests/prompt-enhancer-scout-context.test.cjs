'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');

const script = path.resolve(__dirname, '../.claude/skills/prompt-enhancer/scripts/scout-context.py');

test('deep scout skips forbidden paths regardless of case without hiding normal sources', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'scout-context-'));
  try {
    execFileSync('git', ['init', '-q', root]);
    fs.mkdirSync(path.join(root, 'src'));
    fs.writeFileSync(path.join(root, 'src', 'Credentials.ts'), 'export const credentialSentinel = 1;\n');
    fs.writeFileSync(path.join(root, 'src', 'SECRET-config.ts'), 'export const secretSentinel = 1;\n');
    fs.writeFileSync(path.join(root, 'src', 'login.ts'), '// Secret handling for login\nexport function login() {}\n');
    const result = spawnSync('python3', [script], {
      cwd: root,
      input: JSON.stringify({ git_root: root, keywords: ['login', 'credentials', 'secret'] }),
      encoding: 'utf8',
      env: { ...process.env, MEOWKIT_AUTOBUILD_MODE: '' },
    });
    assert.equal(result.status, 0, result.stderr);
    const output = JSON.parse(result.stdout);
    assert.equal(output.abort_reason, null);
    assert.deepEqual(output.hits.map((hit) => hit.path), ['src/login.ts']);
    assert.equal(output.hits[0].summary, undefined);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('repository walk stops when its deadline has expired', () => {
  const code = `import importlib.util, pathlib, sys, time\nspec = importlib.util.spec_from_file_location('scout', sys.argv[1])\nm = importlib.util.module_from_spec(spec)\nspec.loader.exec_module(m)\ntry:\n m._walk_repo(pathlib.Path(sys.argv[2]), time.monotonic() - 1)\nexcept TimeoutError:\n sys.exit(0)\nsys.exit(1)`;
  const result = spawnSync('python3', ['-c', code, script, os.tmpdir()], { encoding: 'utf8' });
  assert.equal(result.status, 0, result.stderr);
});
