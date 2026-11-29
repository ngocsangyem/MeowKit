#!/usr/bin/env node
'use strict';
// config-get.cjs — print one resolved config value, for a caller that is not JS.
//
// The shell scripts under `.claude/skills/` used to take their thresholds from
// the environment. The committed config file is the single source for them now,
// and a POSIX shell cannot parse YAML, so it asks this instead of reading a
// variable that nothing sets any more. One value per call, on stdout, so the
// caller stays a one-line command substitution.
//
//   node .claude/hooks/lib/config-get.cjs <dotted.key> [fallback]
//
// Always exits 0 with exactly one line, except on a missing key argument. An
// absent file, an absent key and an invalid config all print the fallback: the
// callers are cost brakes, and one that failed shut because of a typo in a
// comment would be worse than one that kept its documented default. An invalid
// config is reported by `mewkit doctor`, which is where a human can act on it.
//
//   node .claude/hooks/lib/config-get.cjs --with-source <dotted.key> [fallback]
//
// The same first line, then `level <user|project|flag|env|default>` naming who
// answered, then one `error <file> (<scope>): <message>` line per config file
// that was rejected. A rejected file drops every value in it, so another
// scope's value may answer instead; a cost brake's caller says so rather than
// quietly applying it.

const { resolveConfig } = require('./read-config.cjs');

const args = process.argv.slice(2);
const withSource = args[0] === '--with-source';
const [key, fallback = ''] = withSource ? args.slice(1) : args;
if (key === undefined || key === '') {
  process.stderr.write('usage: config-get.cjs [--with-source] <dotted.key> [fallback]\n');
  process.exit(2);
}

let text = fallback;
let level = 'default';
let errors = [];
try {
  const resolved = resolveConfig();
  errors = resolved.errors;
  if (Object.hasOwn(resolved.values, key)) {
    const value = resolved.values[key];
    level = resolved.levels[key];
    if (value === true) text = 'true';
    else if (value === false) text = 'false';
    else text = String(value);
  }
} catch {
  text = fallback;
  level = 'default';
}
let out = `${text}\n`;
if (withSource) {
  out += `level ${level}\n`;
  for (const e of errors) {
    const message = String(e.message ?? e.code ?? 'invalid').replace(/\s+/g, ' ');
    out += `error ${e.file} (${e.scope}): ${message}\n`;
  }
}
process.stdout.write(out);
