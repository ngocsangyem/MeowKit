'use strict';
// plan-state-sync.cjs — bring changed plans' derived state up to date with their checkboxes,
// right after a tool call that edited a plan file, and again at stop.
//
// At stop alone the state lagged a whole turn: a run that finishes several phases in one turn
// left plan.md and the phase statuses at `pending` until the turn ended or someone ran
// `mewkit plan sync`. So it also runs after Edit/Write of a plan file and after a Bash command
// that names one (plan files are often edited with a script); any other tool call costs a
// string test. Stop stays as the net for an edit those triggers miss.
//
// Always on (not tied to the opt-in completion check): the state it writes is derived, so
// writing it never needs a decision. It never blocks and never asks for another turn. It
// prints one line, shown to the user, only when it changed something or (at stop) a plan is
// complete and waiting to be archived. Rule and limits: lib/core/plan-state-sync.cjs.

const path = require('node:path');
const { syncPlan, syncChangedPlans, summaryLine } = require('../lib/core/plan-state-sync.cjs');

const PLAN_FILE = /^(?:plan|phase-.*)\.md$/;
const SKIPPED_DIRS = new Set(['archive', 'ceo-plans']);
const NAMES_A_PLAN = /tasks\/plans|\bphase-[\w.-]*\.md\b|\bplan\.md\b/;

/** What a PostToolUse call touched: a plan dir, 'scan' (let git status tell), or null. */
function touched(ctx) {
  const input = ctx.tool_input || {};
  if (ctx.tool_name === 'Bash') {
    const cwd = String(ctx.cwd || '').split(path.sep).join('/');
    return NAMES_A_PLAN.test(String(input.command || '')) || cwd.includes('/tasks/plans/') ? 'scan' : null;
  }
  if (!input.file_path) return null;
  const abs = path.resolve(ctx.cwd || ctx.root, String(input.file_path));
  const rel = path.relative(ctx.root, abs).split(path.sep).join('/');
  const m = rel.match(/^tasks\/plans\/([^/]+)\/([^/]+)$/);
  return m && PLAN_FILE.test(m[2]) && !SKIPPED_DIRS.has(m[1]) ? path.join(ctx.root, 'tasks/plans', m[1]) : null;
}

module.exports = function planStateSync(ctx) {
  let results;
  if (ctx.event === 'PostToolUse') {
    const what = touched(ctx);
    if (!what) return null;
    try {
      results = what === 'scan' ? syncChangedPlans(ctx.root, { write: true }) : [syncPlan(what, { write: true })];
    } catch {
      return null;
    }
    // Mid-turn, speak only about a change; the archive hint waits for stop.
    results = results.filter((r) => r.changes.length).map((r) => ({ ...r, complete: false }));
  } else {
    results = syncChangedPlans(ctx.root, { write: true });
  }
  const line = summaryLine(results);
  if (!line) return null;
  return { stdout: `${JSON.stringify({ systemMessage: line })}\n`, feedback: true };
};

module.exports.touched = touched;
