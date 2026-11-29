# Trace Log Schema

Reference for `.meowkit/telemetry/trace-log.jsonl` records. Append-only JSONL written by `append-trace.cjs`.

## Contents

- [Top-Level Fields](#top-level-fields)
- [Canonical Event Types](#canonical-event-types)
- [Field Conventions](#field-conventions)
- [Secret Scrubbing](#secret-scrubbing)
- [Rotation](#rotation)
- [Reading Records](#reading-records)

## Top-Level Fields

| Field | Type | Required | Source |
|---|---|---|---|
| `schema_version` | string | yes | always `"1.0"` (current) |
| `ts` | string | yes | ISO 8601 UTC timestamp `YYYY-MM-DDTHH:MM:SSZ` |
| `event` | string | yes | one of the canonical event types below |
| `run_id` | string | optional | `MEOWKIT_RUN_ID` env var (set by `mk:autobuild`) |
| `harness_version` | string | yes | `MEOWKIT_HARNESS_VERSION` env var, default `"3.0.0"` |
| `model` | string | optional | `MEOWKIT_MODEL_HINT` or `CLAUDE_MODEL` env var |
| `density` | string | optional | `MEOWKIT_AUTOBUILD_MODE` env var (`MINIMAL\|FULL\|LEAN`) |
| `data` | object | yes | event-specific payload (see Event Types below) |

## Canonical Event Types

| Event | Emitter | Payload schema |
|---|---|---|
| `file_edited` | `learning-observer.cjs` | `{file: str, edit_count: int}` |
| `harness_run_start` | `mk:autobuild` | `{task: str, density: str, model: str, run_id: str}` |
| `contract_signed` | `mk:sprint-contract` sign action | `{slug: str, sprint: int, generator_sha: str, evaluator_sha: str}` |
| `verdict_written` | `mk:evaluate` | `{slug: str, overall: str, weighted_score: float, hard_fail: bool, evidence_count: int}` |
| `cost_sample` | `budget-tracker.sh` | `{step: str, usd: float, cumulative_usd: float}` |
| `ship_check` | `lib/core/pre-ship.cjs` (every runtime's ship check) | `{outcome: "passed" \| "not_checked" \| "failed" \| "could_not_run", cause?: str, action?: str}` — never the command text. `not_checked`: no check reached a verdict (no project type the check knows, every check skipped, or no changed files); the ship went through unverified, so it is never evidence of a pass |
| `session_end` | `post-session.cjs` | `{duration_seconds: int, total_cost_usd: float, error_count: int}` |
| `dead_weight_audit_needed` | `post-session.cjs` (model change) | `{old_model: str, new_model: str}` |
| `benchmark_result` | the `mk:benchmark` canary script, in a source checkout only | `{run_id: str, tier: str, model: str, manifest_path: str}` |

Each event type has one emitter (see the hook that writes it); the older `build_verify_result` and `loop_warning` events are no longer written, so old logs may carry them and new logs do not.

## Field Conventions

- **Timestamps:** always UTC, ISO 8601 with `Z` suffix
- **File paths:** prefer relative-to-project-root; absolute paths only when context requires
- **Costs:** USD as float (2 decimal places)
- **Verdict values:** `PASS` / `WARN` / `FAIL` / `ESCALATED` / `TIMED_OUT` (matches harness `final_status`)

## Secret Scrubbing

Every record passes through `lib/secret-scrub.cjs` before write. Patterns redacted:
- OpenAI keys (`sk-...`)
<!-- research-citation -->
- Anthropic keys (`sk-ant-...`)
- AWS access keys (`AKIA...`)
- GitHub tokens (`ghp_...`, `gho_...`)
- GitLab PATs (`glpat-...`)
- Slack tokens + webhooks
- JWTs
- Private key blocks
- Generic `key/password/secret/token=value` patterns

False positives are acceptable; missed secrets are not.

## Rotation

When `trace-log.jsonl` exceeds 50MB, `append-trace.cjs` rotates it:
1. Move to `trace-log.{YYMMDD-HHMMSS}.jsonl`
2. gzip in place → `trace-log.{YYMMDD-HHMMSS}.jsonl.gz`
3. Truncate the original

Rotated logs remain in `.meowkit/telemetry/` for historical analysis. They are NOT deleted automatically.

## Reading Records

Parse on node (no `jq` dependency, and no interpreter the project may not have):

```js
const fs = require("node:fs");
for (const line of fs.readFileSync(".meowkit/telemetry/trace-log.jsonl", "utf8").split("\n")) {
	if (!line.trim()) continue;
	const record = JSON.parse(line);
	// ... process record
}
```

`mk:trace-analyze` uses `scripts/trace-records.cjs` for this (see `references/run-procedure.md`).

## Append-Only Discipline

Records are NEVER mutated after write. Corrections come as new records with a `correction_for` field referencing the original `ts`+`event`. The append-only invariant lets the trace log serve as an audit trail.

## Schema Versioning

The current schema is `1.0`. Future schema bumps:
- **MINOR (1.1)**: add optional fields → consumers must default-handle missing fields
- **MAJOR (2.0)**: rename or remove fields → consumers must filter by `schema_version`

The `ingest` subcommand filters records by `schema_version` and warns on unknown versions.
