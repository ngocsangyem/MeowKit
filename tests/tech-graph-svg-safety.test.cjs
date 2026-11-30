'use strict';

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const repo = path.resolve(__dirname, '..');
const base = path.join(repo, '.claude/skills/tech-graph');
const generator = path.join(base, 'scripts/generate-from-template.py');
const invoke = (file, data) => spawnSync('python3', [generator, 'architecture', file, JSON.stringify(data)], { encoding: 'utf8' });

test('SVG generator rejects injected attributes, elements, CSS and external resource URLs', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tech-graph-safe-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const output = path.join(dir, 'result.svg');
  const payload = '#fff" onmouseover="alert(1)';
  const node = { id: 'one', x: 100, y: 100, label: 'node' };
  const cases = [
    ...['fill', 'stroke', 'accent_fill', 'header_fill', 'prompt_fill', 'line_stroke', 'icon_fill', 'icon_stroke', 'body_fill', 'filter'].map((field) => ({ nodes: [{ ...node, kind: 'terminal', [field]: payload }] })),
    ...['fill', 'stroke', 'stroke_dasharray', 'side_label_fill', 'side_label_weight', 'side_label_anchor'].map((field) => ({ containers: [{ x: 1, y: 1, width: 300, height: 200, side_label: 'side', [field]: payload }] })),
    { nodes: [{ ...node, tags: [{ label: 'tag', fill: payload }] }] },
    { arrows: [{ x1: 1, y1: 1, x2: 90, y2: 90, color: payload }] },
    { arrows: [{ x1: 1, y1: 1, x2: 90, y2: 90, marker: payload }] },
    { arrows: [{ x1: 1, y1: 1, x2: 90, y2: 90, opacity: payload }] },
    { legend: [{ label: 'x', color: payload }] },
    { meta_left: 'x', meta_fill: payload },
    { style: 3, blueprint_title_block: { fill: payload } },
    { style_overrides: { title_fill: 'red; } text { fill: url(https://example.com/x)' } },
    { nodes: [{ ...node, fill: 'url(https://example.com/x)' }] },
    { nodes: [{ ...node, fill: 'u\\72l(https://example.com/x)' }] },
    { nodes: [{ ...node, fill: '#fff"/><script>alert(1)</script><rect x="0' }] },
  ];
  for (const data of cases) {
    fs.rmSync(output, { force: true });
    const result = invoke(output, data);
    // A few fields are conditional on node type; test their active rendering separately below.
    if (result.status === 0) {
      assert.doesNotMatch(fs.readFileSync(output, 'utf8'), /onmouseover|<script|https:\/\/example\.com/);
    } else {
      assert.equal(fs.existsSync(output), false, result.stdout);
    }
  }
  for (const data of [
    { nodes: [{ ...node, fill: payload }] },
    { nodes: [{ ...node, stroke: payload }] },
    { nodes: [{ ...node, fill: '#fff" opacity="0' }] },
    { style_overrides: { title_fill: 'red; } text { fill: red' } },
    { nodes: [{ ...node, fill: 'url(https://example.com/x)' }] },
  ]) {
    const result = invoke(output, data);
    assert.notEqual(result.status, 0, JSON.stringify(data));
  }
});

test('existing diagram fixtures render and text labels remain escaped', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tech-graph-fixtures-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const output = path.join(dir, 'result.svg');
  for (const fixture of fs.readdirSync(path.join(base, 'fixtures')).filter((name) => name.endsWith('.json'))) {
    const data = JSON.parse(fs.readFileSync(path.join(base, 'fixtures', fixture), 'utf8'));
    const result = invoke(output, data);
    assert.equal(result.status, 0, `${fixture}: ${result.stdout} ${result.stderr}`);
  }
  const result = invoke(output, { title: 'A & B < C "quoted"', style_overrides: { font_family: '"Inter", sans-serif' }, nodes: [{ x: 50, y: 50, label: 'Node & <safe>' }] });
  assert.equal(result.status, 0, result.stdout);
  const svg = fs.readFileSync(output, 'utf8');
  assert.match(svg, /A &amp; B &lt; C "quoted"/);
  assert.match(svg, /Node &amp; &lt;safe&gt;/);
});
