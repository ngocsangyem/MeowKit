# mk:autobuild — Workflow

Seven steps, numbered 0–6, run in order: tier detection, plan, contract, generate, evaluate, iterate or ship, run report.

## Step-File Contract

- Load one step file at a time, read all of it before acting on it, and finish it before opening the next, because each step consumes the previous step's output.
- Keep the step order; a step whose goal cannot be met stops the run and goes to the report.
- Exact wording matters only at the fragile steps the step files name (budget check, ship question, signed contract); elsewhere reach the step's goal by judgment.
- Persist what the next step needs in `run.md` frontmatter, so it survives a context reset.

## Run state

`tasks/autobuild-runs/{run_id}/run.md` is the run's state and its audit trail. Its frontmatter holds `run_id`, `density`, `model`, `budget_cap` (the cap in force and its source, as `check` reports it), `budget_flag` (the `--budget` value, `0` when absent), `budget_spent` (confirmed spend), `budget_unreported` (steps recorded `unknown`), `budget_inherited` (the inherited figure and its ruling, or `none`), `iterations`, `status`, `next_step`, `started`, and `supervisionRunId` when `--advice` is on. `budget_spent` is a lower bound only when unreported steps are the sole gap. A step reads it on entry and updates it with the edit tool on exit. `next_step` names the file to open after the current step and defaults to the next in order; it lives in the file so a subagent or a restarted session finds it. Step 6 owns the final report format.

`run_id` is `YYMMDD-HHMM-{slug}`, with a short kebab-case slug of the task. A killed run restarts from `run.md`: open the file named by `next_step`; finished steps are not repeated.

## Shared rules

- **Iteration cap.** `--max-iter`, default 3. At the cap, ask the user.
- **Report always.** Step 6 runs on every end state: pass, fail, timeout, escalation.
- **Commit per step**, so the run can restart from the last finished step.
- **Budget.** `scripts/budget-tracker.sh` is a stop signal the run must obey, not a host spending limit: it cannot stop a process that ignores its exit code, and it sees only spend recorded with `add`. Host or provider spending limits are the hard bound. Every call names the run, `MEOWKIT_RUN_ID={run_id} scripts/budget-tracker.sh …`; its ledger is `budget-ledger.jsonl` beside `run.md`. Step 0 runs `init`. After each step that spends, record its cost: `add <usd> <step>` from a figure the host reported, otherwise `add unknown <step>`, never an estimate (`add 0` means the step was free). Then run `check`, adding `--cap {budget_flag}` when `--budget` was given. Exit 0 is fine, 1 a warning, 2 or 3 halts the run with `final_status=TIMED_OUT`; the exit code counts confirmed spend only. Thresholds: `.meowkit/config.yaml`. The run stops at the lower of `budget.block` and the cap, which is the lower of `--budget` and `budget.cap`; `--budget` 0 or absent, and `budget.cap` unset or 0, add no cap. A cap above `budget.block` needs `budget.block` raised too.
- **Incomplete total (fragile).** `check` prints `@@BUDGET_INCOMPLETE@@` on stderr while a step's cost went unreported or an inherited figure (spend from before the ledger, unverified either way) is unresolved; it gives confirmed spend, the unreported step count and the inherited figure, and ends `answer: <state>`. `needs-answer` means no answer covers the gap and `stopped` means the user stopped this run (it stays stopped after a resume): with either, do not start the next step that can incur cost. `next-gap`, `confirmed-only` and `no-cap` mean the run may continue; `next-gap` turns back into `needs-answer` after the next `add unknown`. First say that the cap cannot be compared with real total spend while unknown or unresolved inherited amounts remain and show the three figures, then ask (header "Budget"): **Stop** (`check --gaps stop`, `final_status=ESCALATED`, step 6); **Continue until the next gap** (`check --gaps next-gap`); **Continue this run on confirmed spend only** (`check --gaps confirmed-only`; the run still stops when confirmed spend passes the cap). The answer covers this run only; the helper records it in the ledger, and step 6 puts it in the report. Never choose an answer for the user. When nobody can be asked (an unattended run), write the waiting state to `run.md` (`status: waiting`, `waiting_reason`, the three figures, `next_step` set to the step it stopped before), return `BLOCKED` and end; a resume asks the same question and continues from `next_step`.
- **Inherited figure on resume.** When a resumed run's `check` shows `inherited … unresolved`, ask the user once whether to count it as spent (`check --inherited count`) or set it aside (`check --inherited set-aside`). The helper keeps the first answer.
- **Wall-clock.** At 6 hours, stop and report.
- **Evaluator separation.** The generator never grades its own work; the evaluator runs the build and cites evidence from it. A density override or `--tier` changes the scaffolding, not that rule or the review.
- **Subagent returns.** Every brief asks for the four-status block (`DONE | DONE_WITH_CONCERNS | BLOCKED | NEEDS_CONTEXT`, `.claude/rules/agent-conduct.md`) plus the artifact path. `BLOCKED` and `NEEDS_CONTEXT` get an answer (more context, a smaller task, or the user) before any retry; the same approach is not retried.
- **Briefs** carry the goal, the fixed constraints, the files in scope and the return shape (template: `.claude/skills/cook/references/orchestration-rules.md`). Do the work in the session instead of delegating when it is small and sequential.

## Variables

| Variable | Set by | Meaning |
|---|---|---|
| `task_description` | invoker | the original task |
| `density` | step 0 | `MINIMAL`, `FULL` or `LEAN` |
| `run_id`, `run_dir` | step 0 | run identity and `tasks/autobuild-runs/{run_id}/` |
| `plan_dir`, `slug` | step 1 | product plan directory and task slug |
| `contract_path` | step 2 | signed contract, or `null` when skipped |
| `handoff_path` | step 3 | generator handoff file |
| `verdict_path`, `verdict` | step 4 | evaluator verdict file and `PASS`, `WARN` or `FAIL` |
| `iteration`, `max_iter` | step 3, invoker | current round and the cap |
| `budget_flag`, `budget_cap`, `budget_spent`, `budget_unreported`, `budget_inherited` | invoker, steps | USD (count for `budget_unreported`) |
| `final_status` | step 5 | `PASS`, `WARN`, `FAIL`, `ESCALATED` or `TIMED_OUT` |

`final_status` has no other values. A user who ships a build despite a FAIL at the cap is recorded as `FAIL` with the decision noted in the report, not as a new status.

## Density

A one-line summary; the matrix owns the rules. `MINIMAL` hands the task to `mk:cook`. `FULL` runs every step with a required contract and up to 3 rounds. `LEAN` makes the contract optional and expects 0–1 rounds. The selection order and the model table are in `references/adaptive-density-matrix.md`.

## End states and returns

| End state | Return status |
|---|---|
| shipped or accepted by the user, no unresolved WARN | `DONE` |
| shipped or accepted with WARNs or a FAIL the user accepted | `DONE_WITH_CONCERNS` |
| budget block, timeout, escalation, a budget question nobody could answer (waiting state), or a step that cannot continue | `BLOCKED` |
| the task or spec is too vague to plan | `NEEDS_CONTEXT` |

Start with `step-00-tier-detection.md`.
