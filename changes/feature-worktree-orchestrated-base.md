---
section: Bug Fixes
---
- `mk:worktree create <agent> --orchestrated` now starts the agent's worktree from the branch you are on, so parallel agents get the feature branch's commits (plan, partial work) instead of starting from `develop` or `main`. `--base` still wins, a detached HEAD stops with `DETACHED_HEAD`, and an invalid `--base` is now an error in orchestrated mode too. Feature-mode `create` keeps its detected base.
