'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');

const script = path.resolve(__dirname, '../.claude/skills/lint-and-validate/scripts/security-scan.py');
const scan = (directory) => spawnSync('python3', [script, directory], { encoding: 'utf8' });

test('security scanner respects subdirectory scope and scans changed and untracked files', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'security-scan-'));
  try {
    execFileSync('git', ['init', '-q', root]);
    execFileSync('git', ['-C', root, 'config', 'user.email', 'test@example.com']);
    execFileSync('git', ['-C', root, 'config', 'user.name', 'test']);
    fs.mkdirSync(path.join(root, 'app', 'src'), { recursive: true });
    fs.writeFileSync(path.join(root, 'app', 'src', 'base.ts'), 'const x: string = "ok";\n');
    execFileSync('git', ['-C', root, 'add', '.']);
    execFileSync('git', ['-C', root, 'commit', '-qm', 'base']);
    fs.writeFileSync(path.join(root, 'app', 'src', 'base.ts'), 'const x: any = 1;\n');
    fs.writeFileSync(path.join(root, 'app', 'src', 'new file.ts'), 'const y: any = 1;\n');
    const result = scan(path.join(root, 'app'));
    assert.equal(result.status, 1, result.stderr + result.stdout);
    assert.match(result.stdout, /2 files scanned/);
    assert.match(result.stdout, /base\.ts/);
    assert.match(result.stdout, /new file\.ts/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('security scanner falls back outside Git and does not call an empty scan a pass', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'security-scan-'));
  try {
    fs.writeFileSync(path.join(root, 'bad.ts'), 'const x: any = 1;\n');
    const result = scan(root);
    assert.equal(result.status, 1, result.stderr + result.stdout);
    assert.match(result.stdout, /falling back to full scan/);
    assert.match(result.stdout, /bad\.ts/);
    fs.unlinkSync(path.join(root, 'bad.ts'));
    const empty = scan(root);
    assert.equal(empty.status, 0, empty.stderr + empty.stdout);
    assert.match(empty.stdout, /NOT CHECKED/);
    assert.doesNotMatch(empty.stdout, /PASS/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('deleted source files do not count as scanned or produce a pass', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'security-scan-'));
  try {
    execFileSync('git', ['init', '-q', root]);
    execFileSync('git', ['-C', root, 'config', 'user.email', 'test@example.com']);
    execFileSync('git', ['-C', root, 'config', 'user.name', 'test']);
    fs.writeFileSync(path.join(root, 'removed.ts'), 'const x = 1;\n');
    execFileSync('git', ['-C', root, 'add', '.']);
    execFileSync('git', ['-C', root, 'commit', '-qm', 'base']);
    fs.unlinkSync(path.join(root, 'removed.ts'));
    const result = scan(root);
    assert.equal(result.status, 0, result.stderr + result.stdout);
    assert.match(result.stdout, /NOT CHECKED/);
    assert.match(result.stdout, /0 files scanned/);
    assert.doesNotMatch(result.stdout, /PASS/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('security scanner reports a directory traversal error instead of a pass', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'security-scan-'));
  try {
    const code = `import importlib.util, sys\nspec = importlib.util.spec_from_file_location('scanner', sys.argv[1])\nmodule = importlib.util.module_from_spec(spec)\nspec.loader.exec_module(module)\ndef denied(path, onerror):\n    onerror(PermissionError('fixture directory unreadable'))\n    yield path, [], []\nmodule.os.walk = denied\nsys.argv = [sys.argv[1], sys.argv[2]]\nsys.exit(module.main())`;
    const result = spawnSync('python3', ['-c', code, script, root], { encoding: 'utf8' });
    assert.equal(result.status, 1, result.stderr + result.stdout);
    assert.match(result.stderr, /scan incomplete.*fixture directory unreadable/);
    assert.doesNotMatch(result.stdout, /PASS/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('security scanner checks TSX in a project without Git', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'security-scan-'));
  try {
    fs.writeFileSync(path.join(root, 'view.tsx'), 'const value: any = 1;\n');
    const result = scan(root);
    assert.equal(result.status, 1, result.stderr + result.stdout);
    assert.match(result.stdout, /view\.tsx/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
