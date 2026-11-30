'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const repo = path.resolve(__dirname, '..');
const script = (name) => path.join(repo, '.claude/skills', name, 'scripts');
const run = (exe, args, options = {}) => spawnSync(exe, args, { encoding: 'utf8', ...options });
const write = (file, contents) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, contents, { mode: 0o755 });
};

test('Jira workflow falls back and propagates failed or empty responses', (t) => {
  if (run('jq', ['--version']).status !== 0) return t.skip('jq is required');
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'jira-workflow-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const wrapper = path.join(root, '.claude/skills/jira/scripts/jira-as.sh');
  const call = () => run('bash', [path.join(script('jira'), 'fetch-workflow.sh'), 'ABC-1'], {
    env: { ...process.env, CLAUDE_PROJECT_DIR: root },
  });
  write(wrapper, `#!/bin/bash
case "$1" in
  admin) exit 3;;
  lifecycle) printf '%s\\n' '[{"name":"Start","to":{"name":"Doing"}}]';;
  issue) printf '%s\\n' '{"fields":{"status":{"name":"Open"},"project":{"key":"ABC"}}}';;
esac
`);
  let result = call();
  assert.equal(result.status, 0, result.stderr);
  assert.match(fs.readFileSync(result.stdout.trim(), 'utf8'), /\| Open \| Doing \| Start \| ABC-1 \|/);
  write(wrapper, '#!/bin/bash\ncase "$1" in admin) exit 3;; lifecycle) exit 4;; esac\n');
  result = call();
  assert.equal(result.status, 4);
  assert.match(result.stderr, /both admin path/);
  write(wrapper, '#!/bin/bash\ncase "$1" in admin) exit 3;; lifecycle) exit 0;; esac\n');
  assert.equal(call().status, 1);
});

test('Confluence trim-tail preserves output and status on failure', (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'confluence-filter-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const binary = path.join(root, '.meowkit/envs/confluence/bin/confluence-as');
  const call = () => run('bash', [path.join(script('confluence'), 'confluence-as.sh'), 'test'], {
    env: { ...process.env, HOME: root, MEOWKIT_PROJECT_DIR: root,
      MEOW_CONFLUENCE_SITE_URL: 'https://test.atlassian.net', MEOW_CONFLUENCE_EMAIL: 'test@example.com',
      MEOW_CONFLUENCE_API_TOKEN: 'test', MEOW_CONFLUENCE_STDOUT_FILTER: 'trim-tail' },
  });
  write(binary, '#!/bin/bash\nprintf \'%s\\n\' \'{"error":"failure"}\'\nexit 4\n');
  let result = call();
  assert.equal(result.status, 4);
  assert.equal(result.stdout, '{"error":"failure"}\n');
  write(binary, '#!/bin/bash\nprintf \'%s\\n\' \'{"ok":true}\' \'Success\'\n');
  result = call();
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, '{"ok":true}\n');
});

test('web-to-markdown CLI starts outside its skill directory', (t) => {
  const localPython = path.join(repo, '.meowkit/envs/web-to-markdown/bin/python3');
  const python = process.env.WEB_TO_MARKDOWN_TEST_PYTHON || (fs.existsSync(localPython) ? localPython : 'python3');
  if (run(python, ['-c', 'import requests, html2text']).status !== 0) {
    return t.skip('web-to-markdown Python dependencies are not installed');
  }
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'web-to-markdown-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const env = { ...process.env };
  delete env.PYTHONPATH;
  const result = run(python, [path.join(script('web-to-markdown'), 'fetch_as_markdown.py'), '--help'], { cwd: root, env });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /usage: fetch_as_markdown\.py/);
});
