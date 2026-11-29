// The JS scrubber against the shared key-shapes fixture. `mask.js` records what it does
// today, so a pattern change shows up as a fixture diff; the Python scrubber reads the same
// fixture in `.claude/skills/web-to-markdown/tests/test_key_shapes_coverage.py`.
//
// Run with: node --test .claude/hooks/__tests__/

const { test } = require('node:test');
const assert = require('node:assert/strict');
const { scrubSecrets } = require('../lib/secret-scrub.cjs');
const { shapes } = require('./fixtures/key-shapes.json');

const sample = (parts) => parts.map((p) => (typeof p === 'string' ? p : p.r.repeat(p.n))).join('');
/** The secret part: the first repeated run, or the whole sample when it has none. */
const secret = (parts) => {
  const run = parts.find((p) => typeof p !== 'string');
  return run ? run.r.repeat(run.n) : sample(parts);
};

for (const shape of shapes) {
  test(`js scrubber ${shape.mask.js ? 'masks' : 'leaves'} ${shape.id}`, () => {
    const out = scrubSecrets(`before ${sample(shape.parts)} after`);
    assert.equal(!out.includes(secret(shape.parts)), shape.mask.js);
  });
}
