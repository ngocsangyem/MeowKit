---
name: mk:jira-search
description: "mk:jira leaf: JQL search, export. NOT for mk:jira-bulk."
phase: on-demand
source: local
keywords:
  - jira
  - jira-search
  - jql
  - jql-query
  - jira-filter
  - jira-export
when_to_use: "Find issues."
user-invocable: true
context: fork
agent: jira-search
owner: jira
criticality: medium
status: active
runtime: claude-code
requires_external_service: ["jira"]
default_enabled: false
---

# mk:jira-search

Where the host forks a skill into a subagent (`context: fork`, `agent:` frontmatter), this skill runs as the `jira-search` agent; otherwise the main session follows this body itself. JQL is positional on `search query` and `search validate`; flags everywhere else. The agent enforces JQL sanitization for any user-derived term via `../jira/scripts/jql-sanitize.sh`.

## Triggers

- "search jira for ..."
- "find issues where assignee = me and sprint is open"
- "build a jql for ..."
- "export the search to /tmp/out.csv"
- "list / create / update / delete a saved filter"

## Examples

- "find unresolved bugs in PROJ created in the last 7 days, top 20"
- "validate this jql: project = PROJ AND status = 'In Progress'"
- "save a filter named 'My open bugs' with this jql: ..."

## See also

- Agent: `.claude/agents/jira-search.md`
- Shared: `../jira/references/{install-and-auth,cli-idioms,safety-framework}.md`
- Domain refs:
  - `references/jql-patterns.md` — read first: curated templates plus examples per scenario
  - `references/jql-reference.md` — read only for operator or function syntax
- Peer leaves: `mk:jira-bulk` (a `search bulk-update` above 10 issues goes there, with the same dry-run rule), `mk:jira-time` (time-related JQL → see `.claude/skills/jira-time/references/jql-snippets.md`)
