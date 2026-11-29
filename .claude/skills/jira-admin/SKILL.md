---
name: mk:jira-admin
description: "mk:jira leaf: project, user admin. NOT for mk:jira-jsm."
phase: on-demand
source: local
keywords:
  - jira
  - jira-admin
  - project-admin
  - user-admin
  - group-admin
  - permission-scheme
  - jira-automation
when_to_use: "Manage projects or users."
user-invocable: true
context: fork
agent: jira-admin
owner: jira
criticality: medium
status: active
runtime: claude-code
requires_external_service: ["jira"]
default_enabled: false
---

# mk:jira-admin

Where the host forks a skill into a subagent (`context: fork`, `agent:` frontmatter), this skill runs as the `jira-admin` agent; otherwise the main session follows this body itself. Highest-blast-radius leaf in the family.

## Triggers

- "create JIRA project"
- "list users"
- "delete user USERNAME"
- "list permission schemes"
- "create group NAME"
- "enable automation rule X on PROJ"

## Examples

- Project create: "create project KEY 'Project Name' as Software-Scrum"
- Project delete (DESTRUCTIVE): "delete project STAGING" → irreversible, so the agent asks for the typed token from `../jira/references/safety-framework.md`.
- User deactivate: "deactivate user alice@..." (preferred over delete: deactivation preserves attribution on past issues)

## Required Permissions

Admin role. Insufficient permission → exit code 3.

## DESTRUCTIVE Operations

- `project delete` — IRREVERSIBLE
- `user delete` — IRREVERSIBLE (use `deactivate` instead when possible)
- `group delete` with members — affects member access globally

The agent confirms each one per `../jira/references/safety-framework.md` (typed token for the irreversible deletes) and never runs one without that reply.

## Limitations

- 11 sub-domains, ~65 verbs total — see `jira-as admin <sub-domain> --help` for the authoritative flag list.

## See also

- Agent: `.claude/agents/jira-admin.md`
- Shared: `../jira/references/{install-and-auth,cli-idioms,safety-framework}.md`
- Domain refs:
  - `references/voodoo-constants.md` — magic numbers (event IDs, scheme IDs, common custom field IDs) and how to discover yours
- Peer leaves: `mk:jira-fields` (field admin overlap; `fields create` requires admin), `mk:jira-jsm` (JSM-specific admin lives in jira-jsm). Most users invoke `mk:jira-admin` once per project setup, then never again.
