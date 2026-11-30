# Harness Rules

<!-- Canonical lifecycle source: .claude/skills/workflow-orchestrator/workflow.yaml -->
<!-- autobuild pipeline steps are Step 0–6 (not Phase N) to avoid clashing with the 7 lifecycle phases. -->

These rules govern the autonomous multi-hour build pipeline (`mk:autobuild`) and the generator/evaluator architecture. Apply them only when `mk:autobuild` is installed and invoked; ordinary `mk:cook` runs do not load its density matrix, budget tracker, or evaluator persona. If autobuild is unavailable, continue with the ordinary cook workflow; do not claim its budget controls ran.

## Rule 1: Planner Stays Product-Level

The planner agent in product-level mode (`mk:plan-creator --product-level`) MUST produce user stories, features, and design language — NOT file paths, class names, schemas, or step-by-step code instructions.

**WHY:** Micro-sharded plans reduce capable-model solution search; planner sets ambition, generator finds the path.

Use product stories like "As a returning user, I want to log in with my email and password so that I can access my saved work."

## Rule 2: Generator ≠ Evaluator (Hard Separation)

The generator (developer agent) and evaluator (evaluator agent) are distinct subagents with isolated contexts. Self-evaluation is forbidden.

**WHY:** Self-evaluation drifts lenient; an isolated skeptic evaluator mitigates it.

Flow: generator → handoff → evaluator fresh context → graded verdict with evidence → ship/loop.

## Rule 3: Sprint Contract by Density

Per the adaptive density policy (`.claude/skills/autobuild/references/adaptive-density-matrix.md`):

- `MINIMAL` — contract skipped (harness short-circuits to `mk:cook`)
- `FULL` — write and sign the contract before any source-code edit; no hook checks it, so the discipline is the harness's own
- `LEAN` — contract optional; skip when few criteria are needed

Which model gets which density is the matrix's decision, not this file's.

**WHY:** Contracts prevent silent substitution on intermediate tiers but add dead weight on trivial/capable tiers.

## Rule 4: Iteration Cap = 3 Rounds Before Escalation

The harness iteration loop (generator ⇄ evaluator) is capped at 3 rounds by default (configurable via `--max-iter`). After round 3, the harness escalates to a human by asking the user.

**WHY:** Non-convergence after 3 rounds usually needs human judgment, not more budget.

## Rule 5: Adaptive Density Decided by `mk:scale-routing` + Model String

The harness scaffolding density (`MINIMAL | FULL | LEAN`) is selected by `mk:scale-routing` based on the detected model tier and model id. The decision matrix is the single source of truth at `.claude/skills/autobuild/references/adaptive-density-matrix.md`.

**WHY:** Each harness component encodes an assumption about what the model cannot do; one a model no longer needs costs time and money for no gain. The matrix marks which rows rest on a vendor observation and which are kit defaults.

**Override:** `MEOWKIT_AUTOBUILD_MODE=MINIMAL|FULL|LEAN` overrides auto-detection and is logged.

## Rule 6: Budget Thresholds

`.claude/skills/autobuild/scripts/budget-tracker.sh` signals them and `.meowkit/config.yaml` (`budget.warn`, `budget.block`, `budget.cap`) holds the values: a warning, then a hard block that halts the run with `final_status=TIMED_OUT`, and an optional cap (the lower of `budget.cap` and `--budget`; 0 or unset adds none). The block stays in force with a cap, so the run stops at the lower of the two; a cap above the block needs `budget.block` raised too. Read the script rather than restating its numbers.

It is a stop signal the run must obey, not a host spending limit: it cannot stop a process that ignores its exit code, it sees only spend recorded with `add`, and its exit codes count confirmed spend only. A step whose cost the host did not report is recorded `unknown`, and spend from before a run's ledger existed is an inherited, unverified figure; neither is counted silently, and with a cap set either pauses the run before its next spending step (`.claude/skills/autobuild/workflow.md`). It answers for the project the shell is in and stays fail-open. Host or provider spending limits are the hard bound.

**WHY:** multi-hour runs can spend quickly; thresholds catch a runaway the run itself reports.

## Rule 7: Re-check the Scaffolding When the Model Changes

Every harness component encodes an assumption about what the model cannot do. After a model upgrade, check that each component is still load-bearing; `mk:benchmark` and its dead-weight audit rules are the maintainers' procedure for it. `post-session.cjs` flags a change only when `MEOWKIT_MODEL_HINT` is set, because the host does not export the model id to hooks.

**WHY:** model upgrades can turn useful scaffolding into dead weight.

## Rule 8: Active Verification Is Required of the Evaluator

The evaluator (autobuild Step 4 — evaluator stage) MUST drive the running build via active verification — browser navigation, curl, CLI invocation. Static-analysis-only verdicts are forbidden. `validate-verdict.sh` rejects PASS verdicts with empty `evidence/` directories and converts them to FAIL.

**WHY:** Static checks miss real runtime failures; evaluator evidence must exercise the artifact.

## Rule 9: Skeptic Persona Reloaded Per Criterion

The evaluator MUST re-anchor its skeptic persona (`.claude/skills/evaluate/prompts/skeptic-persona.md`) before grading each criterion. Leniency drift accumulates over a session.

**WHY:** Persona re-anchoring prevents leniency drift during long grading sessions.

## Rule 10: No Density Override Lowers the Quality Bar

`MEOWKIT_AUTOBUILD_MODE=LEAN` and any `--tier` flag override scaffolding density, not the work. The plan, the review verdict, the autobuild contract stage (Step 2) and the evaluator's active verification still apply regardless of density mode.

**WHY:** Density changes scaffolding amount, not the quality bar.
