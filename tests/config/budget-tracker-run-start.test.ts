// A new run opens its ledger before anything records a spend figure.
//
// Step 0 writes `budget_spent: 0` into run.md. Were run.md written first, a run
// stopped between the two would later find run.md and no ledger, take the 0 as
// an inherited figure and ask the user about an inherited $0.00.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { REPO_ROOT, project, run, runMd, sandbox } from "./lib/budget-tracker-harness";

const env = { MEOWKIT_RUN_ID: "261129-1700-demo" };

describe("opening a run", () => {
	it("step 0 runs init before it writes budget_spent", () => {
		const step = readFileSync(join(REPO_ROOT, ".claude/skills/autobuild/step-00-tier-detection.md"), "utf8");
		const init = step.indexOf("budget-tracker.sh init");
		const spent = step.indexOf("budget_spent: 0");
		expect(init).toBeGreaterThan(-1);
		expect(spent).toBeGreaterThan(init);
	});

	it("a run stopped after init, before or after run.md, asks nothing about an inherited figure", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 20\n" });
		run(["init"], root, { home, env });
		const beforeRunMd = run(["check"], root, { home, env });
		expect(beforeRunMd.stdout).toBe("OK: $0.00 (cap in force: $20.00 from project config)\n");
		runMd(root, env.MEOWKIT_RUN_ID, "0");
		const afterRunMd = run(["check"], root, { home, env });
		expect(afterRunMd.stdout).toBe("OK: $0.00 (cap in force: $20.00 from project config)\n");
		expect(afterRunMd.stderr).not.toContain("inherited");
		expect(afterRunMd.stderr).not.toContain("@@BUDGET_INCOMPLETE@@");
	});
});
