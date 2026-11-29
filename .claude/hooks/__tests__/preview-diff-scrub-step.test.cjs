// The preview skill's "scrub the PR diff" step, run exactly as its reference writes it,
// with `gh pr diff` swapped for a fixture. The step once piped into a module that reads no
// stdin, so the patch it wrote was empty and the page rendered nothing; it must now write
// the diff with key shapes masked, and say stop when the patch is empty.
//
// Run with: node --test .claude/hooks/__tests__/

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REPO = path.resolve(__dirname, '..', '..', '..');
const REFERENCE = path.join(REPO, '.claude/skills/preview/references/analytical-modes.md');
const SH_ONLY = process.platform === 'win32' ? 'the documented step is a POSIX shell block' : false;

/** The bash block under the scrub heading, with the network call replaced by `cat <fixture>`. */
function step(fixture) {
  const text = fs.readFileSync(REFERENCE, 'utf8');
  const section = text.slice(text.indexOf('## Security: secret scrub'));
  const block = section.match(/```bash\n([\s\S]*?)```/)[1];
  assert.match(block, /gh pr diff "\$PR_NUMBER" \|/, 'the step still starts from gh pr diff');
  return block.replace('gh pr diff "$PR_NUMBER"', `cat ${JSON.stringify(fixture)}`);
}

function project() {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'preview-scrub-')));
  fs.mkdirSync(path.join(dir, '.claude/hooks'), { recursive: true });
  fs.symlinkSync(path.join(REPO, '.claude/hooks/lib'), path.join(dir, '.claude/hooks/lib'), 'dir');
  return dir;
}

function run(dir, fixtureText) {
  const fixture = path.join(dir, 'pr.diff');
  fs.writeFileSync(fixture, fixtureText);
  const out = execFileSync('bash', ['-c', step(fixture)], { cwd: dir, encoding: 'utf8' });
  const patch = path.join(dir, '.meowkit/tmp/diff-scrubbed.patch');
  return { out, patch: fs.existsSync(patch) ? fs.readFileSync(patch, 'utf8') : null };
}

test('the documented step writes the diff with key shapes masked', { skip: SH_ONLY }, () => {
  const dir = project();
  const key = 'AKIA' + 'IOSFODNN7EXAMPLE';
  const anthropic = 'sk-ant-' + 'api03-' + 'x'.repeat(30);
  const diff = `diff --git a/app.env b/app.env\n+++ b/app.env\n+AWS_ACCESS_KEY_ID=${key}\n+ANTHROPIC_API_KEY=${anthropic}\n+PORT=3000\n`;
  const { out, patch } = run(dir, diff);
  assert.ok(patch && patch.length > 0, 'the patch is not empty');
  assert.ok(patch.includes('diff --git a/app.env b/app.env') && patch.includes('+PORT=3000'), 'ordinary diff lines are kept');
  assert.ok(!patch.includes(key) && !patch.includes(anthropic), 'no key reaches the patch');
  assert.ok(patch.includes('[REDACTED-AWS-KEY]') && patch.includes('[REDACTED-ANTHROPIC-KEY]'));
  assert.doesNotMatch(out, /stop/, 'a filled patch does not trigger the stop line');
});

test('an empty diff leaves an empty patch and the step says stop', { skip: SH_ONLY }, () => {
  const { out, patch } = run(project(), '');
  assert.equal(patch, '');
  assert.match(out, /empty scrubbed diff: stop/);
});
