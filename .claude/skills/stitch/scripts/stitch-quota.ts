/**
 * stitch-quota.ts — Local quota tracker for Stitch daily credits.
 *
 * Usage:
 *   npx tsx stitch-quota.ts check       # Show remaining credits
 *   npx tsx stitch-quota.ts increment   # Bump count after generation
 *   npx tsx stitch-quota.ts reset       # Force reset counter
 *
 * State persists in ${CLAUDE_PLUGIN_DATA}/stitch/.stitch-quota.json
 * (falls back to ~/.meowkit/stitch/ when CLAUDE_PLUGIN_DATA is unset).
 * Auto-resets when date changes (UTC midnight).
 *
 * Note: STITCH_API_KEY is intentionally NOT read here — this script
 * only manages a local JSON file and makes no network calls.
 */

import fs from "fs";
import path from "path";
import os from "os";

// ── Config ────────────────────────────────────────────────────────────────────

// Quota state persists in CLAUDE_PLUGIN_DATA to survive skill upgrades (skill-authoring-rules Rule 2).
const PLUGIN_DATA = process.env.CLAUDE_PLUGIN_DATA ?? path.join(os.homedir(), ".meowkit");
const QUOTA_DIR = path.join(PLUGIN_DATA, "stitch");
const QUOTA_FILE = path.join(QUOTA_DIR, ".stitch-quota.json");
// Stitch free tier: 400 daily credits (generate, variants), 15 redesign credits (edit).
// Source: stitch.withgoogle.com dashboard. No API endpoint to fetch real usage.
const rawLimit = process.env.STITCH_QUOTA_LIMIT ?? "400";
const DEFAULT_LIMIT = Number(rawLimit);
if (!/^\d+$/.test(rawLimit) || !Number.isSafeInteger(DEFAULT_LIMIT) || DEFAULT_LIMIT <= 0) {
  console.error("STITCH_QUOTA_LIMIT must be a positive integer.");
  process.exit(1);
}
const WARN_THRESHOLD = 0.2; // Warn when <20% remaining

interface QuotaState {
  date: string;
  count: number;
  limit: number;
}

// ── Helpers ───────────────────────────────────────────────────────────────────

function todayUTC(): string {
  return new Date().toISOString().slice(0, 10);
}

function loadQuota(): QuotaState {
  if (!fs.existsSync(QUOTA_FILE)) {
    return { date: todayUTC(), count: 0, limit: DEFAULT_LIMIT };
  }
  let data: QuotaState;
  try {
    data = JSON.parse(fs.readFileSync(QUOTA_FILE, "utf-8")) as QuotaState;
  } catch {
    throw new Error("Cannot read quota state; inspect it before resetting.");
  }
  if (!data || typeof data.date !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(data.date)
      || !Number.isSafeInteger(data.count) || data.count < 0
      || !Number.isSafeInteger(data.limit) || data.limit <= 0) {
    throw new Error("Invalid quota state; inspect it before resetting.");
  }
  if (data.date !== todayUTC()) return { date: todayUTC(), count: 0, limit: data.limit };
  return data;
}

function saveQuota(state: QuotaState): void {
  fs.mkdirSync(QUOTA_DIR, { recursive: true });
  fs.writeFileSync(QUOTA_FILE, JSON.stringify(state, null, 2));
}

// ── Commands ──────────────────────────────────────────────────────────────────

function check(): void {
  const state = loadQuota();
  saveQuota(state); // Persist auto-reset if date changed
  const remaining = state.limit - state.count;
  const pct = remaining / state.limit;

  console.log(JSON.stringify({
    date: state.date,
    used: state.count,
    remaining,
    limit: state.limit,
    percentRemaining: Math.round(pct * 100),
  }, null, 2));

  if (remaining <= 0) {
    console.error("[X] Daily quota exhausted. Use mk:frontend-design as fallback.");
    process.exit(2);
  } else if (pct < WARN_THRESHOLD) {
    console.error(`[!] Low quota: ${remaining}/${state.limit} credits remaining (${Math.round(pct * 100)}%)`);
  } else {
    console.error(`[OK] ${remaining}/${state.limit} credits remaining`);
  }
}

function increment(): void {
  const state = loadQuota();
  state.count += 1;
  saveQuota(state);

  const remaining = state.limit - state.count;
  console.error(`[OK] Quota updated: ${state.count}/${state.limit} used (${remaining} remaining)`);

  if (remaining <= 0) {
    console.error("[!] Daily quota now exhausted.");
  } else if (remaining / state.limit < WARN_THRESHOLD) {
    console.error(`[!] Low quota warning: ${remaining} credits remaining`);
  }
}

function reset(): void {
  const state: QuotaState = { date: todayUTC(), count: 0, limit: DEFAULT_LIMIT };
  saveQuota(state);
  console.error(`[OK] Quota reset: 0/${state.limit} used`);
}

// ── Main ──────────────────────────────────────────────────────────────────────

const command = process.argv[2];

switch (command) {
  case "check":
    check();
    break;
  case "increment":
    increment();
    break;
  case "reset":
    reset();
    break;
  default:
    console.error("Usage: npx tsx stitch-quota.ts <check|increment|reset>");
    process.exit(1);
}
