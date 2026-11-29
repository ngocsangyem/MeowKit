---
name: mk:jira-time
description: "mk:jira leaf: worklogs, estimates, time reports. NOT for mk:jira-estimator."
phase: on-demand
source: local
keywords:
  - jira
  - jira-time
  - jira-worklog
  - jira-estimate
  - time-tracking
  - jira-report
when_to_use: "Log hours or pull a report."
user-invocable: true
context: fork
agent: jira-time
owner: jira
criticality: medium
status: active
runtime: claude-code
requires_external_service: ["jira"]
default_enabled: false
---

# mk:jira-time

Where the host forks a skill into a subagent (`context: fork`, `agent:` frontmatter), this skill runs as the `jira-time` agent; otherwise the main session follows this body itself. Duration format: `30m`, `2h`, `1d 4h`. The agent confirms before any worklog `update` / `delete` — those are effectively irreversible.

## Triggers

- "log 2h on PROJ-123 with comment 'paired with x'"
- "show worklogs for PROJ-123"
- "set original estimate 1d, remaining 4h on PROJ-123"
- "time report for project PROJ from 2026-04-01 to 2026-04-30"
- "bulk-log 30m to all my open PROJ tickets" (`time bulk-log` runs with `--dry-run` first; the user approves the count with a plain "yes")

## Examples

- Single log: "log 30m on PROJ-456 — code review"
- Estimate: "set original estimate 8h on PROJ-789"
- Report: "export the April time report for PROJ to /tmp/april.csv"

## See also

- Agent: `.claude/agents/jira-time.md`
- Shared: `../jira/references/{install-and-auth,cli-idioms,safety-framework}.md`
- Domain refs:
  - `references/time-tracking.md` — wrapper-flow patterns
  - `references/time-format-quick-ref.md` — duration syntax (15m, 2h, 1d 4h, 1w)
  - `references/jql-snippets.md` — copy-paste time-related JQL (worklog by user/date); general JQL is in `mk:jira-search`
  - `references/estimation-guide.md` — time fields and how a worklog adjusts the remaining estimate (story points are in `mk:jira-estimator`)
- Peer leaves: `mk:jira-search` (JQL for worklog filters), `mk:jira-agile` (sprint capacity uses time data), `mk:jira-bulk` (shares the dry-run rule for `time bulk-log`, which this leaf owns)
