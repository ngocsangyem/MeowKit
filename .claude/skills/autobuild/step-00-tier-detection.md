# Step 0: Tier Detection

**Goal:** choose the scaffolding density and open the run.

**Inputs:** `task_description`, optional `--tier`, `--max-iter`, `--budget`, the `MEOWKIT_AUTOBUILD_MODE` env var.

## Do

1. Resolve density. The override order and the model table are in `references/adaptive-density-matrix.md`; `scripts/density-select.sh` implements them (pass `--tier` through: `minimal|full|lean` sets the density, `trivial|standard|complex` combines with the model, `auto` means detect). An unknown model gets `FULL` by default, not by evidence. Record which source decided: the env var, the flag, the model table, or `auto-fallback`.
2. Capture the model id for the run report.

For the run report. Use the same env var fallback chain as `density-select.sh` (POSIX parameter expansion, not echo trick):

```bash
model_id="${MEOWKIT_MODEL_HINT:-${CLAUDE_MODEL:-${ANTHROPIC_MODEL:-unknown}}}"
```

3. Open the run's budget ledger before anything records a spend figure: `MEOWKIT_RUN_ID={run_id} scripts/budget-tracker.sh init`. A run stopped after run.md but before `init` would later take run.md's `budget_spent` as an inherited figure and ask about it.
4. Create `tasks/autobuild-runs/{run_id}/run.md` (run id and state: `workflow.md`) with `status: in_progress`, `iterations: 0`, `next_step: step-01-plan.md`, the density, the model, `budget_flag` (the `--budget` value, `0` when absent), `budget_spent: 0`, `budget_unreported: 0` and `budget_inherited: none`. Step 6 owns the body sections; write only the title and a Density Decision section here (detected model, density, source). Then read the cap in force: `check`, with `--cap {budget_flag}` when `--budget` was given. Record the cap and its source from the `cap in force:` text in `budget_cap` (for example `20 (project config)` or `none`); there is no default cap.
5. Tell the user: `Density: {density} ({model}). Run: {run_id}. Cap: {budget_cap}`.

## Done when

`run.md` exists with the density and its source and the cap in force, the run's ledger exists, and `density` is one of the three values.

## Next

`MINIMAL`: run `/mk:cook "$task_description"`, note it in the report and go to `step-06-run-report.md`. Otherwise `step-01-plan.md`.
