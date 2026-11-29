// The cap and `budget.block` are both in force: the run gets the stop signal
// when confirmed spend passes the lower of the two.
//
// The cap is the lower of `--cap` (the run's `--budget`) and `budget.cap`; a
// flag of 0 or an unset cap adds no limit. A cap never lifts the block, so a
// user who wants a cap above the block raises `budget.block` too. Exit 3 names
// the cap, exit 2 the block; both stop the run.
import { describe, expect, it } from "vitest";
import { project, run, sandbox } from "./lib/budget-tracker-harness";

const env = { MEOWKIT_RUN_ID: "261129-1400-demo" };

function spent(config: string, usd: string): { root: string; home: string } {
	const { base, home } = sandbox();
	const root = project(base, "P", { config });
	run(["init"], root, { home, env });
	run(["add", usd, "s1"], root, { home, env });
	return { root, home };
}

describe("cap and block together", () => {
	it("a cap lower than the block stops the run at the cap", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 100\n  cap: 20\n", "25");
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(3);
		expect(r.stderr).toContain("exceeds user cap $20.00");
	});

	it("a cap equal to the block stops the run there, reported as the cap", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 100\n  cap: 100\n", "100");
		expect(run(["check"], root, { home, env }).status).toBe(0);
		run(["add", "0.01", "s2"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(3);
		expect(r.stderr).toContain("exceeds user cap $100.00");
	});

	it("a cap higher than the block does not lift it: the block still stops the run", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 100\n  cap: 200\n", "150");
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(2);
		expect(r.stderr).toContain("exceeds hard block $100 (cap in force: $200.00 from project config)");
	});

	it("a cap above the block applies once budget.block is raised too", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 300\n  cap: 200\n", "150");
		expect(run(["check"], root, { home, env }).status).toBe(0);
		run(["add", "60", "s2"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(3);
		expect(r.stderr).toContain("exceeds user cap $200.00");
	});

	it("with no cap set, the block alone stops the run", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 100\n", "150");
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(2);
		expect(r.stderr).toContain("cap in force: none");
	});

	it("budget.cap 0 is no cap", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 100\n  cap: 0\n", "50");
		const r = run(["check"], root, { home, env });
		expect(r.status).toBe(0);
		expect(r.stdout).toContain("cap in force: none");
	});

	it("a flag cap of 0 adds no limit: budget.cap, else the block, decides", () => {
		const capped = spent("budget:\n  warn: 1000\n  block: 100\n  cap: 20\n", "25");
		const withConfig = run(["check", "--cap", "0"], capped.root, { home: capped.home, env });
		expect(withConfig.status).toBe(3);
		expect(withConfig.stderr).toContain("$20.00 from project config");
		const open = spent("budget:\n  warn: 1000\n  block: 100\n", "50");
		expect(run(["check", "--cap", "0"], open.root, { home: open.home, env }).status).toBe(0);
		run(["add", "60", "s2"], open.root, { home: open.home, env });
		expect(run(["check", "--cap", "0"], open.root, { home: open.home, env }).status).toBe(2);
	});

	it("a flag cap above the block does not lift it either", () => {
		const { root, home } = spent("budget:\n  warn: 1000\n  block: 100\n", "150");
		const r = run(["check", "--cap", "500"], root, { home, env });
		expect(r.status).toBe(2);
		expect(r.stderr).toContain("cap in force: $500.00 from flag (--cap)");
	});
});
