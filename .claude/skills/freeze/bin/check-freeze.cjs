#!/usr/bin/env node
'use strict';
// check-freeze.cjs — restrict edits to one directory for the session.
//
// Answers with a permission decision rather than an exit code, because the host
// renders a decision as a prompt the user can act on while an exit code is just
// a failure.//
// The decision is returned inside `hookSpecificOutput`, which is the form this
// event reads. A top-level `permissionDecision` — the shape the shell guard
// printed — is not a recognised field for it, so that output was read as "no
// decision" and the guard enforced nothing even once it was registered.
//
// Allows whenever it cannot tell: no boundary configured, or no file path in the
// payload. This guard exists to stop an accidental edit outside the directory
// someone is working in, not to be a security control, so a parse failure must
// not block legitimate work.

const fs = require('node:fs');
const path = require('node:path');

const allow = () => {
  process.stdout.write('{}\n');
  process.exit(0);
};

const { resolveProjectRoot } = require(path.join(__dirname, '../../../hooks/lib/project-root.cjs'));
const root = resolveProjectRoot();
const stateDir = process.env.CLAUDE_PLUGIN_DATA || path.join(root, '.meowkit/state');
const boundaryFile = path.join(stateDir, 'freeze-dir.txt');

let boundary;
try {
  boundary = fs.readFileSync(boundaryFile, 'utf8').replace(/\r?\n$/, '');
} catch {
  allow();
}
if (!boundary) allow();

const { readHookInput } = require(path.join(root, '.claude/hooks/lib/parse-stdin.cjs'));

readHookInput().then((input) => {
  const filePath = input.filePath || input.data.tool_input?.notebook_path;
  if (typeof filePath !== 'string' || !filePath) allow();

  const absolute = path.resolve(input.cwd || process.cwd(), filePath);
  // Compare in one separator style (path.resolve yields backslashes on
  // Windows), repeated separators collapsed and a trailing one dropped, so the
  // directory node itself compares equal to its own boundary.
  const normal = (p) => p.replace(/[\\/]+/g, '/').replace(/\/$/, '');
  const [inside, edge] = [normal(absolute), normal(boundary)];
  if (inside === edge || inside.startsWith(`${edge}/`)) allow();

  // The message names both paths as given, not in the comparison form.
  const target = (path.isAbsolute(filePath) ? filePath : absolute).replace(/\/+/g, '/').replace(/\/$/, '');
  const limit = boundary.replace(/\/$/, '');

  process.stdout.write(`${JSON.stringify({
    hookSpecificOutput: {
      hookEventName: 'PreToolUse',
      permissionDecision: 'deny',
      permissionDecisionReason: `[freeze] Blocked: ${target} is outside the freeze boundary (${limit}). Only edits within the frozen directory are allowed.`,
    },
  })}\n`);
  process.exit(0);
});
