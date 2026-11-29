# Adaptive Density Matrix

<!-- research-citation -->
The decision table for autobuild scaffolding density (`MINIMAL`, `FULL`, `LEAN`) per model tier x model id. The idea behind it comes from one vendor's engineering post, Anthropic's "Harness design for long-running apps" (one author, one planner/generator/evaluator harness building whole apps from two prompts): every harness component encodes an assumption about what the model cannot do, so each component should be re-tested when the model changes. The post does not give a per-model density table; the table below is the kit's own default.

Each statement below is labelled either **observed in the source** (with the model and harness) or **kit default** (the kit's choice, not a measured result). Two independent studies (arXiv 2609.11987, 2609.32459) report harness effects that vary by model and by task type; neither validates a per-family table like this one.

## The Matrix

| Model Tier | Model ID Pattern | Density | Planner | Contract | Iteration Loop | Context Reset | Rubric Rigor |
|---|---|---|---|---|---|---|---|
| **TRIVIAL** | `*haiku*` | `MINIMAL` | Skip (use plan-creator `--fast`) | Skip | Skip | Skip | Skip — invokes `mk:cook` instead |
| **STANDARD** | `*sonnet*` | `FULL` | `--product-level` | Required | 1–3 rounds | Optional | Full preset |
| **COMPLEX** | `opus-4-5`, older Opus, and any Opus id not listed in the next row (e.g. `opus-4-8`) | `FULL` | `--product-level` | Required | 2–3 rounds | **Required** | Full preset |
| **COMPLEX** | `opus-4-6`, `opus-4-7`, `opus-5*`, `fable*` | **`LEAN`** | `--product-level` | **Optional** (skip if <5 ACs) | 0–1 rounds | **Skip** (auto-compact) | Full preset |

Every cell is a kit default. The table names one vendor's model families only. Any other id — another vendor's model, an open-weight model, an unrecognised id — is `STANDARD` → `FULL` by default, not by evidence: nothing yet shows whether `FULL`, `LEAN` or `MINIMAL` suits those models. `--tier` and `MEOWKIT_AUTOBUILD_MODE` are the override.

## Per-Row Sources and Defaults

### TRIVIAL (Haiku) → MINIMAL

- **Observed in the source:** nothing; the post ran no Haiku model in its harness.
- **Kit default:** MINIMAL hands the task to `mk:cook`, the single-task pipeline, on the view that a multi-hour iteration loop is more scaffolding than a Haiku-class build should drive. Step-00 detects MINIMAL and delegates at once.

### STANDARD (Sonnet) → FULL

- **Observed in the source:** on Sonnet 4.5 in its app-building harness, the post reports the model wrapping up work early as its context filled, and used context resets (a fresh agent with a structured handoff) to counter it.
- **Kit default:** FULL with a contract (against silent feature substitution), 1–3 iteration rounds, and context reset `Optional`. The `Optional` reset is the kit's choice and is weaker than what the source used on Sonnet 4.5; it is left unchanged until a kit run measures it.

### COMPLEX (Opus 4.5, older Opus, unlisted Opus ids) → FULL

- **Observed in the source:** on Opus 4.5 in the same harness, the post dropped context resets and ran one continuous session with compaction.
- **Kit default:** FULL with a contract (against under-scoping), 2–3 iteration rounds, and context reset `Required`. The `Required` reset is the kit's choice; the source dropped resets on this model. An Opus id the LEAN row does not list, such as `claude-opus-4-8`, lands here as a fallback, not as a measured result.

### COMPLEX (Opus 4.6, Opus 4.7, Opus 5, Fable) → LEAN

- **Observed in the source:** on Opus 4.6 in the same harness, the post removed the sprint structure and kept the planner and one evaluator pass at the end; it reports the evaluator mattered more on tasks near the edge of what the model could do alone. The post reports components becoming unnecessary, not that the full harness gave worse output, and it gives no context size. Its one run on the simplified (V2) harness, a digital audio workstation build that does not name the model, shows three build and QA rounds; its "5 to 15 iterations" belongs to a separate frontend experiment that names no model. The kit's 0–1 rounds are its own choice.
- **Kit default:** LEAN — contract optional below 5 ACs, 0–1 iteration rounds, context reset skipped. The round counts are the kit's. Opus 4.7, Opus 5 and Fable take LEAN by extension of the Opus 4.6 row; none was run in the source, and none has been replayed against the kit's calibration set, so `MEOWKIT_AUTOBUILD_MODE=FULL` (or `--tier full`) is the fallback if a LEAN run under-delivers.

**LEAN deltas vs FULL (all kit defaults):**
- **Contract: optional.** Skip if estimated ACs < 5; the model drafts and verifies its own implicit contract from the product spec.
- **Iteration loop: 0–1 rounds.** Single-pass build by default; one iteration is the recovery option for a catastrophic verdict.
- **Context reset: skipped.** The run relies on the host's auto-compaction instead of a subagent handoff.
- **Rubric rigor: unchanged.** LEAN lowers how much scaffolding runs, not the bar the output must clear.

## Override Sources

Density resolves via this priority order:

1. **`MEOWKIT_AUTOBUILD_MODE` env var** (highest) — `MINIMAL`, `FULL`, or `LEAN`
2. **`--tier` flag on `/mk:autobuild`** — a density (`minimal`, `full`, `lean`, any letter case) sets it directly; a task tier (`trivial`, `standard`, `complex`) is combined with the model; `auto` detects. Any other value is a usage error.
3. **`density-select.sh` auto-detection** from model env vars (lowest)

The auto-detection step tries these env vars in order and uses the first set:

1. `MEOWKIT_MODEL_HINT` (explicit override)
2. `CLAUDE_MODEL` (host-runtime legacy)
3. `ANTHROPIC_MODEL` (`Anthropic` SDK)
4. (none) → defaults to `STANDARD` tier → `FULL` density (safe fallback)

Model ids are compared in lower case, so `Claude-Opus-5-5` and `claude-opus-5-5` get the same density, with or without node.

**Known limitation:** On Claude Code, the model id env var is not always exported to subagent contexts. Users running `/mk:autobuild` on a LEAN-row model who want LEAN mode should either:
- Set `export MEOWKIT_MODEL_HINT=<model id>` (for example `claude-opus-5-5`) once in their shell, OR
- Pass `--tier lean` explicitly on the autobuild invocation, OR
- Set `export MEOWKIT_AUTOBUILD_MODE=LEAN` for the session

The chosen density and its source are logged in the run report's "Density Decision" section for audit. If auto-detection used the safe fallback, the log records `Source: auto-fallback (no model env var detected)` so users can identify when they're getting `FULL` instead of the expected `LEAN`.

## When the Matrix Will Need Updating

Every model upgrade is a chance to test whether the scaffolding is still load-bearing. The kit's procedure: run the same calibration builds on FULL and on LEAN. If LEAN matches FULL within about 5%, move that tier's entry to LEAN; if LEAN beats FULL, move it at once. `mk:benchmark` records the scores. A row changes on a kit measurement, not on a vendor's report about a different harness.

## Anti-Patterns

| Anti-pattern | Why it's wrong |
|---|---|
| Hardcoding LEAN for all Opus models | The LEAN row lists specific ids; an unlisted one, such as `claude-opus-4-8`, is FULL until a kit run says otherwise |
| Setting MEOWKIT_AUTOBUILD_MODE=LEAN to "save time" on Sonnet | The kit default for Sonnet is FULL; switching it off untested trades the contract and review loop for an unmeasured saving |
| Reading the table as evidence about other vendors' models | It names one vendor's families; other models are FULL by default only |
| Skipping the calibration replay after a model upgrade | The table is a set of defaults; without the replay nothing checks them |

## See Also

- `.claude/skills/cook/references/harness-rules.md` Rule 7 — when the dead-weight audit must be re-run
- `.claude/skills/scale-routing/SKILL.md` Output Schema v2.1 — `autobuild_density` field
