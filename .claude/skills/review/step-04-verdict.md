# Step 4: Verdict

Synthesize triaged findings into a 5-dimension verdict the user reads before shipping.

## Dimensions

| Dimension | PASS | WARN | FAIL |
|-----------|------|------|------|
| **Correctness** | No CRITICAL/MAJOR bugs | MINOR bugs only | Any CRITICAL bug |
| **Maintainability** | Clean, readable, follows conventions | Style issues, minor naming | Unreadable, violates architecture |
| **Performance** | No performance regressions | Potential issues flagged | Proven regression |
| **Security** | No security findings | MINOR security notes | Any CRITICAL security issue |
| **Coverage** | All ACs covered + tested | Partial AC coverage | Missing AC implementation |

## Verification Layer (assured PR mode)

Before finalizing the verdict, run this bounded verification against the session's
immutable diff (`diff.patch`, hash-pinned) + the review worktree:

1. **Batch verification.** Every **Critical** finding and every **low-confidence**
   finding gets an independent verify pass (re-derive the failure against the diff +
   worktree) before it may influence the verdict. Unverified Critical/low-confidence
   findings do not count.
2. **Bounded reverse audit — exactly ONE round.** After aggregation, run a single
   adversarial re-check asking "what did the roster structurally miss?" New findings
   from it go through the same batch verification. **No second round** — the reverse
   audit never loops.
3. **Build/test evidence.** Discover and run the relevant checks inside the session
   worktree; attach `command + exit code + summary` to the session dir. A red or
   unrun check is disclosed, never omitted.

Each finding must carry: location (file:line), failure scenario, severity, confidence,
and a suggested direction (the Phase 2 schema enforces this at `mewkit review compose`).

## Compose (assured PR mode)

For a `mewkit review prepare` session, DO NOT hand-write the verdict decision. Write
findings to `tasks/reviews/<id>/findings.json` (each: location, failureScenario,
severity, confidence, suggested direction; add a `snippet` for an inline anchor), then
run `mewkit review compose --session <id>`. Compose is the mechanical step: it verifies
the immutable diff hash, re-runs coverage (refusing to emit a verdict on any gap),
applies the deterministic cap table, resolves anchors by snippet, and writes the
verdict proof bundle (`<id>-verdict.json`, embedding the coverage block + hash) plus a
`SubmitPayload`. A `PASS` decision is emitted ONLY with complete, `session-observed`
coverage; attested sessions cap at `PASS_WITH_RISK`, and the verdict says so.

## Verdict Rules

- **Any FAIL dimension** → Overall FAIL → fix the findings before shipping
- **All PASS** → Overall PASS → ready to ship
- **Mix of PASS/WARN** → Overall WARN → ready to ship once the user has seen each WARN

## Presentation Format

Write the markdown verdict to `tasks/reviews/YYMMDD-name-verdict.md`:

```markdown
## Review Verdict

**Overall:** [PASS|WARN|FAIL]
**Reviewed commit:** [full `git rev-parse HEAD` at review time][, with uncommitted changes — when `git status --porcelain` listed any change, tracked or untracked]

| Dimension | Result | Summary |
|-----------|--------|---------|
| Correctness | [P/W/F] | [one-line] |
| Maintainability | [P/W/F] | [one-line] |
| Performance | [P/W/F] | [one-line] |
| Security | [P/W/F] | [one-line] |
| Coverage | [P/W/F] | [one-line] |

### Current-Change Findings ([count])
[findings list, CRITICAL first]

### Incidental Findings ([count]) — logged to backlog
[findings list, for awareness only]

### Reviewer Sources
- Blind Hunter: [N] findings
- Edge Case Hunter: [N] findings
- Criteria Auditor: [N] findings
```

## Artifact Verification (Full Scope Only)

**Skip if `review_scope = minimal`.**

After computing dimension verdicts, run the 4-level artifact verification checklist. See `references/artifact-verification.md` for the full checklist and stub pattern database.

### Procedure

1. **Level 1 (Exists):** Verify changed files compile and new exports are valid
2. **Level 2 (Substantive):** Grep changed lines for stub patterns (TODO, empty bodies, placeholder strings, empty catch blocks)
3. **Level 3 (Wired):** For each new export, grep codebase for at least one import/usage. Flag orphans.
4. **Level 4 (Data Flowing):** Heuristic check — unused params, ignored returns, hardcoded responses. Informational only.

### Wiring Findings to Dimensions

- Level 2 stub findings in new code → add WARN to **Correctness** dimension
- Level 2 empty auth/validation stubs → add WARN to **Security** dimension
- Level 3 orphan exports → add WARN to **Coverage** dimension
- Level 4 findings → informational only, do not affect any dimension

### Output

Append to verdict as a distinct section:

```markdown
### Artifact Verification
- Level 1 (Exists): [PASS|findings]
- Level 2 (Substantive): [PASS|N stub patterns found]
- Level 3 (Wired): [PASS|N orphan exports found]
- Level 4 (Data Flowing): [PASS|N suspicious patterns flagged]
```

### Reviewer Sources (Updated)

Include Phase B persona sources alongside base reviewers:

```markdown
### Reviewer Sources
- Blind Hunter: [N] findings
- Edge Case Hunter: [N] findings
- Criteria Auditor: [N] findings
- [Phase B] Security Adversary: [N] findings (if activated)
- [Phase B] Failure Mode Analyst: [N] findings (if activated)
- [Phase B] Assumption Destroyer: [N] findings (if activated)
- [Phase B] Scope Complexity Critic: [N] findings (if activated)
- Artifact Verification: [N] findings across 4 levels
```

## Side-Effect Signal (additive, positive-presence-only)

When findings indicate a regression, side effect, or workflow break in **existing** behavior caused by the diff (not new code the agent introduced and got wrong), append a plaintext signal line to the verdict BEFORE the `## After Verdict` section:

```
Side Effects Detected: Yes
- <one-line bullet per detected effect>
```

**Authoring rules:**
- Emit ONLY when an existing-behavior break is the cause. New-code bugs go in the dimension table as normal CRITICAL/MAJOR findings.
- Plaintext line only — NOT a markdown header (`## Side Effects Detected: Yes` reads as a section, not a signal).
- Each bullet names the affected behavior or caller (e.g., `- POST /api/users no longer accepts trailing slashes — breaks 3 existing callers`).
- Absence of the line = no signal. Backward-compatible.

When this signal is present, the cook orchestrator MUST follow the "Regression Recovery Options" pattern in `.claude/skills/cook/references/review-cycle.md`: present 2–4 options to the user and record the chosen one as a `## User Decision Addendum` block on the verdict file. Until that addendum exists the change is not ready to ship, and the review says so.

## Proof Bundle (machine-readable verdict)

Alongside the markdown verdict, emit a Zod-validated JSON proof bundle so the verdict
can be read by a tool without parsing prose. Write it next to the markdown
verdict at `tasks/reviews/<slug>-verdict.json` (atomic write):

```json
{
  "schema_version": "1.0",
  "slug": "<plan-or-review-slug>",
  "gate": "review",
  "decision": "PASS | PASS_WITH_RISK | BLOCKED",
  "dimensions": [
    { "name": "Correctness", "verdict": "PASS|WARN|FAIL", "note": "<one-line>" }
  ],
  "evidence_refs": ["tasks/reviews/<slug>-verdict.md"],
  "reviewed_commit": "<full sha of HEAD at review time>",
  "reviewed_dirty": false,
  "reviewed_files": { "<path>": "<git hash-object of the file, or null if deleted>" },
  "created_at": "<ISO-8601 UTC>"
}
```

Map the overall verdict to `decision`: Overall **PASS** → `PASS`; Overall **WARN** →
`PASS_WITH_RISK`; Overall **FAIL** → `BLOCKED`. List all five dimensions.
`reviewed_commit` and `reviewed_dirty` match the markdown's **Reviewed commit** line. When
`reviewed_dirty` is true, `reviewed_files` lists every uncommitted path the review saw (changed,
new or deleted) with `git hash-object <path>` at review time; omit it for a clean tree. `mk:ship`
uses these to tell whether the verdict still describes what it ships, including after the
reviewed edits are committed.

The markdown verdict remains the authoritative human narrative; the JSON is the same
verdict in a form a tool can read. The bundle stays under `tasks/` and is never
injected into model context.

## After Verdict

- **PASS/WARN:** Present the verdict to the user, each WARN named, and say the change is ready to ship
- **FAIL:** List the required fixes, say the change is not ready, and route back to the developer agent (or `mk:fix`). The review reports; it edits only with `--fix`

## Status block

When the review returns to a controller, end with:

```
**Status:** DONE | DONE_WITH_CONCERNS | BLOCKED | NEEDS_CONTEXT
**Summary:** [verdict and the main driver, 1-2 sentences]
**Concerns/Blockers:** [coverage gaps, an attested evidence cap, anything not reviewed]
```
