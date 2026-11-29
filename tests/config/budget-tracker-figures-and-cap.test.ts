// Confirmed, unreported and inherited spend stay apart, and the cap in force is
// the one the helper says it is.
//
// Exit codes come from confirmed spend alone, so a script reading them keeps
// working; what the exit code cannot show (steps the host did not price, a
// figure carried from before the ledger) is said on stderr, together with
// whether the run must pause and ask before it spends again. Thresholds compare
// the exact sum: rounding a sub-cent cost to 0.00 first would let it through.
import { spawnSync } from "node:child_process";
import { describe, expect, it } from "vitest";
import { pathWithoutNode, project, run, runMd, sandbox, userConfig } from "./lib/budget-tracker-harness";

const RUN = "261129-1300-demo";
const env = { MEOWKIT_RUN_ID: RUN };

describe("unreported steps", () => {
	it("all unreported: the cap is not evaluated", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(0);
		expect(r.stderr).toContain("@@BUDGET_INCOMPLETE@@: confirmed $0.00; unreported steps 1");
		expect(r.stderr).toContain("cap not evaluated");
	});

	it("mixed under the cap exits 0 with the marker; mixed over it exits 3 with the marker", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		run(["add", "0.40", "s2"], root, { home, env });
		const under = run(["check"], root, { home, env });
		expect(under.status).toBe(0);
		expect(under.stderr).toContain("lower bound");
		run(["add", "0.70", "s3"], root, { home, env });
		const over = run(["check"], root, { home, env });
		expect(over.status).toBe(3);
		expect(over.stderr).toContain("@@BUDGET_INCOMPLETE@@: confirmed $1.10; unreported steps 1");
	});

	it("a recorded zero is a real zero, not an unreported step", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		run(["init"], root, { home, env });
		run(["add", "0", "s1"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.stdout).toBe("OK: $0.00 (cap in force: $1.00 from project config)\n");
		expect(r.stderr).not.toContain("@@BUDGET_INCOMPLETE@@");
	});
});

describe("an inherited figure", () => {
	it("is never added silently: confirmed decides the exit until the user counts it as spent", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 50\n" });
		runMd(root, RUN, "40");
		run(["add", "15", "s3"], root, { home, env });
		const before = run(["check"], root, { home, env });
		expect(before.status).toBe(0);
		expect(before.stderr).toContain("confirmed plus inherited $55.00 would pass the cap $50.00 from project config");
		expect(before.stderr).toContain("answer: needs-answer");
		const counted = run(["check", "--inherited", "count"], root, { home, env });
		expect(counted.status).toBe(3);
		expect(counted.stderr).not.toContain("@@BUDGET_INCOMPLETE@@");
		// Asked once: a later answer does not overturn the first.
		expect(run(["check", "--inherited", "set-aside"], root, { home, env }).status).toBe(3);
	});

	it("set aside, it no longer counts or marks the total incomplete", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 50\n" });
		runMd(root, RUN, "40");
		run(["add", "15", "s3"], root, { home, env });
		const r = run(["check", "--inherited", "set-aside"], root, { home, env });
		expect(r.status).toBe(0);
		expect(r.stdout).toBe("OK: $15.00 (cap in force: $50.00 from project config)\n");
	});
});

describe("the cap in force", () => {
	it("is the user scope's when the project file is rejected, and the helper says so", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 2.5\n" });
		userConfig(home, "budget:\n  cap: 80\n");
		run(["init"], root, { home, env });
		run(["add", "81", "s1"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.stderr).toContain(`config error: ${root}/.meowkit/config.yaml (project config)`);
		expect(r.stderr).toContain("cap in force: $80.00 from user config");
		expect(r.status).toBe(3);
	});

	it("is none when no other scope sets one, and the helper says so", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 2.5\n" });
		run(["init"], root, { home, env });
		run(["add", "5", "s1"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.stderr).toContain("config error:");
		expect(r.stderr).toContain("cap in force: none");
		expect(r.status).toBe(0);
	});

	it("falls back to the defaults, open, when node is absent", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		const path = pathWithoutNode(base);
		expect(spawnSync("bash", ["-c", "command -v node"], { env: { PATH: path } }).status).not.toBe(0);
		run(["init"], root, { home, env, path });
		run(["add", "2", "s1"], root, { home, env, path });
		const r = run(["check"], root, { home, env, path });
		expect(r.stderr).toContain("node not found");
		expect(r.status).toBe(0);
	});

	it("takes the lower of --cap and budget.cap, and refuses what add would refuse", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 20\n" });
		run(["init"], root, { home, env });
		run(["add", "10", "s1"], root, { home, env });
		expect(run(["check", "--cap", "25"], root, { home, env }).status).toBe(0);
		const lower = run(["check", "--cap", "2.5"], root, { home, env });
		expect(lower.status).toBe(3);
		expect(lower.stderr).toContain("$2.50 from flag (--cap)");
		expect(run(["check", "--cap", "0"], root, { home, env }).status).toBe(0);
		expect(run(["check", "--cap", "abc"], root, { home, env }).status).toBe(2);
		run(["add", "15", "s2"], root, { home, env });
		const config = run(["check", "--cap", "25"], root, { home, env });
		expect(config.status).toBe(3);
		expect(config.stderr).toContain("$20.00 from project config");
	});
});

describe("precision", () => {
	it("keeps sub-cent sums exact and compares them unrounded", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		run(["init"], root, { home, env });
		run(["add", "0.004", "s1"], root, { home, env });
		expect(Number(run(["total"], root, { home, env }).stdout.trim())).toBe(0.004);
		run(["add", "0.004", "s2"], root, { home, env });
		expect(Number(run(["total"], root, { home, env }).stdout.trim())).toBe(0.008);
		expect(run(["check", "--cap", "0.007"], root, { home, env }).status).toBe(3);
	});

	it("applies a sub-cent flag cap", () => {
		const { base, home } = sandbox();
		const over = project(base, "A");
		run(["init"], over, { home, env });
		run(["add", "0.004", "s1"], over, { home, env });
		expect(run(["check", "--cap", "0.003"], over, { home, env }).status).toBe(3);
		const under = project(base, "B");
		run(["init"], under, { home, env });
		run(["add", "0.002", "s1"], under, { home, env });
		expect(run(["check", "--cap", "0.003"], under, { home, env }).status).toBe(0);
	});

	it("does not trip a cap on binary rounding of decimal sums", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		run(["init"], root, { home, env });
		run(["add", "0.1", "s1"], root, { home, env });
		run(["add", "0.2", "s2"], root, { home, env });
		expect(run(["check", "--cap", "0.3"], root, { home, env }).status).toBe(0);
	});
});
