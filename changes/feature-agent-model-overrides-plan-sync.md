---
section: Improvements
---
- On Claude Code the `plan-state-sync` hook now brings a plan's phase status and plan.md table up to date right after a tool call that edits a plan file (or a Bash command that names one), not only when the turn ends.
