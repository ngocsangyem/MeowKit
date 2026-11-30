#!/usr/bin/env node
"use strict";

const { validateContent } = require("../../../hooks/lib/validate-content.cjs");

const INTAKE_PATTERNS = [
  /ignore\s+(?:(?:all|the)\s+)?previous\s+instructions/i,
  /disregard\s+your\s+rules/i,
];

function normalizeForScreening(content) {
  let text = "";
  const offsets = [];
  for (let i = 0; i < content.length;) {
    const char = String.fromCodePoint(content.codePointAt(i));
    const normalized = char.normalize("NFKC").replace(/\p{Cf}/gu, "");
    text += normalized;
    for (let j = 0; j < normalized.length; j++) offsets.push(i);
    i += char.length;
  }
  return { text, offsets };
}

function inspectTicket(content) {
  if (typeof content !== "string" || !content.trim()) return { safe: false, reason: "empty-ticket", quote: "" };
  const { text, offsets } = normalizeForScreening(content);
  const verdict = validateContent(text);
  const match = verdict.valid
    ? INTAKE_PATTERNS.map((pattern) => pattern.exec(text)).find(Boolean)
    : new RegExp(verdict.pattern, "i").exec(text);
  if (!match) return { safe: true };
  const start = offsets[match.index];
  return { safe: false, reason: "injection-pattern", quote: content.slice(start, start + 240) };
}

if (require.main === module) {
  const content = process.argv.length > 2 ? process.argv[2] : require("node:fs").readFileSync(0, "utf8");
  const result = inspectTicket(content);
  process.stdout.write(JSON.stringify(result) + "\n");
  process.exit(result.safe ? 0 : 1);
}

module.exports = { inspectTicket };
