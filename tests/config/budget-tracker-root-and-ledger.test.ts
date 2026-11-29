// The budget helper answers for the project the shell is in, and keeps one
// run's spend in a ledger nothing else rewrites.
//
// The cap and the ledger are pinned together: reading another project's cap is
// as wrong as reading none, and a ledger created in a subfolder is a run that
// silently restarts at zero. A run that predates its ledger carries its earlier
// figure once, apart from confirmed spend, however often it resumes.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
	REPO_ROOT,
	ledgerLines,
	ledgerPath,
	project,
	run,
	runMd,
	runTogether,
	sandbox,
	tree,
} from "./lib/budget-tracker-harness";

const RUN = "261129-1200-demo";

describe("the project root", () => {
	it("is the same from a git project's root and from a subfolder, which stays untouched", () => {
		const { base, home } = sandbox();
		const root = project(base, "repo", { config: "budget:\n  cap: 1\n", git: true });
		const sub = join(root, "src", "deep");
		mkdirSync(sub, { recursive: true });
		const env = { MEOWKIT_RUN_ID: RUN };
		run(["init"], root, { home, env });
		run(["add", "2", "s1"], sub, { home, env });
		expect(run(["check"], root, { home, env }).status).toBe(3);
		expect(run(["check"], sub, { home, env }).status).toBe(3);
		expect(tree(sub)).toEqual([]);
	});

	it("without git, from two folders down, takes the root's cap and ledger and creates nothing below", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		const xy = join(root, "x", "y");
		mkdirSync(xy, { recursive: true });
		run(["add", "2", "s1"], xy, { home });
		const r = run(["check"], xy, { home });
		expect(r.status).toBe(3);
		expect(r.stderr).toContain(`project root ${root}`);
		expect(tree(join(root, "x"))).toEqual(["y"]);
		expect(existsSync(ledgerPath(root, "current"))).toBe(true);
	});

	it("is a nested project's own when it carries a marker, not the enclosing project's", () => {
		const { base, home } = sandbox();
		const parent = project(base, "P", { config: "budget:\n  cap: 1\n" });
		const nested = project(parent, "n", { marker: "ownership" });
		const z = join(nested, "z");
		mkdirSync(z);
		run(["add", "2", "s1"], z, { home });
		expect(run(["check"], z, { home }).status).toBe(0);
		expect(existsSync(ledgerPath(nested, "current"))).toBe(true);
		expect(existsSync(join(parent, "tasks"))).toBe(false);
	});

	it("is not a folder holding only a stray telemetry folder", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		const stray = join(root, "sub");
		mkdirSync(join(stray, ".meowkit", "telemetry"), { recursive: true });
		run(["add", "2", "s1"], stray, { home });
		expect(run(["check"], stray, { home }).status).toBe(3);
		expect(existsSync(join(stray, "tasks"))).toBe(false);
	});

	it("ignores a host variable naming an unrelated project, names both paths, and writes nothing there", () => {
		const { base, home } = sandbox();
		const a = project(base, "A", { config: "budget:\n  cap: 1\n" });
		const b = project(base, "B", { config: "budget:\n  cap: 500\n" });
		const env = { CLAUDE_PROJECT_DIR: b };
		run(["add", "2", "s1"], a, { home, env });
		const r = run(["check"], a, { home, env });
		expect(r.status).toBe(3);
		expect(r.stderr).toContain(`ignoring CLAUDE_PROJECT_DIR=${b}`);
		expect(r.stderr).toContain(a);
		expect(existsSync(join(b, "tasks"))).toBe(false);
		expect(existsSync(ledgerPath(a, "current"))).toBe(true);
	});

	it("is not found from a shell outside every project, and the cap is then not evaluated", () => {
		const { base, home } = sandbox();
		const outside = join(base, "loose");
		mkdirSync(outside);
		const r = run(["check"], outside, { home });
		expect(r.status).toBe(0);
		expect(r.stderr).toContain("no project found");
		expect(r.stderr).toContain("cap not evaluated");
		expect(tree(outside)).toEqual([]);
	});
});

describe("the per-run ledger", () => {
	it("survives the session-end handler, which keeps its own session history", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		mkdirSync(join(root, ".meowkit", "state"), { recursive: true });
		writeFileSync(join(root, ".meowkit", "state", "budget-state.json"), '{"estimated_cost_usd": 0.5}', "utf8");
		const env = { MEOWKIT_RUN_ID: RUN };
		run(["init"], root, { home, env });
		run(["add", "2", "s1"], root, { home, env });
		const handler = join(REPO_ROOT, ".claude/hooks/handlers/post-session.cjs");
		execFileSync(
			"node",
			["-e", `require(${JSON.stringify(handler)})({ root: ${JSON.stringify(root)}, session_id: "sess-1" }, {})`],
			{ env: { PATH: process.env.PATH ?? "", HOME: home } },
		);
		expect(run(["check"], root, { home, env }).status).toBe(3);
		const history = JSON.parse(readFileSync(join(root, ".meowkit", "telemetry", "cost-log.json"), "utf8")) as {
			session_id: string;
		}[];
		expect(history.map((e) => e.session_id)).toEqual(["sess-1"]);
	});

	it("a run that predates it starts inherited at the first call, even an add, and keeps both figures over resumes", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 100\n" });
		runMd(root, RUN, "40");
		const env = { MEOWKIT_RUN_ID: RUN };
		run(["add", "5", "s3"], root, { home, env });
		for (let resume = 0; resume < 4; resume++) {
			const r = run(["check"], root, { home, env });
			expect(r.status).toBe(0);
			expect(r.stderr).toContain("@@BUDGET_INCOMPLETE@@: confirmed $5.00");
			expect(r.stderr).toContain("inherited $40.00 unverified, unresolved");
		}
		const created = ledgerLines(root, RUN).filter((l) => l.kind === "created");
		expect(created).toHaveLength(1);
		expect(created[0]).toMatchObject({ origin: "inherited", inherited_usd: 40 });
		expect(run(["total"], root, { home, env }).stdout.trim()).toBe("5.00");
	});

	it("is created once when two first calls start together, and loses no line", async () => {
		for (let attempt = 0; attempt < 5; attempt++) {
			const { base, home } = sandbox();
			const root = project(base, "P");
			runMd(root, RUN, "7");
			const results = await runTogether(
				[
					["add", "1", "a"],
					["add", "2", "b"],
					["check"],
				],
				root,
				{ home, env: { MEOWKIT_RUN_ID: RUN } },
			);
			expect(results.map((r) => r.status)).toEqual([0, 0, 0]);
			const lines = ledgerLines(root, RUN);
			expect(lines.filter((l) => l.kind === "created")).toHaveLength(1);
			expect(lines.filter((l) => l.step === "a" || l.step === "b")).toHaveLength(2);
		}
	});

	it("after an upgrade mid-run, with helper lines in the old shared log, is incomplete at the first check", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 50\n" });
		runMd(root, RUN, "0");
		mkdirSync(join(root, ".meowkit", "telemetry"), { recursive: true });
		writeFileSync(
			join(root, ".meowkit", "telemetry", "cost-log.json"),
			'{"runs": {}}\n{"run_id": "current", "step": "s1", "usd": 3.5, "ts": "t"}\n',
			"utf8",
		);
		const r = run(["check"], root, { home, env: { MEOWKIT_RUN_ID: RUN } });
		expect(r.stdout).toContain("total incomplete");
		expect(r.stderr).toContain("@@BUDGET_INCOMPLETE@@");
		expect(r.stderr).toContain("old shared log held 1 helper line(s) totalling $3.50");
	});

	it("a run opened with init is clean and checks complete", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 50\n" });
		const env = { MEOWKIT_RUN_ID: RUN };
		expect(run(["init"], root, { home, env }).stdout).toContain(ledgerPath(root, RUN));
		run(["add", "1.25", "s1"], root, { home, env });
		const r = run(["check"], root, { home, env });
		expect(r.stdout).toBe("OK: $1.25 (cap in force: $50.00 from project config)\n");
		expect(r.stderr).not.toContain("@@BUDGET_INCOMPLETE@@");
		run(["init"], root, { home, env });
		expect(ledgerLines(root, RUN).filter((l) => l.kind === "created")).toHaveLength(1);
	});

	it("refuses a run id that could leave the run folder", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		expect(run(["check"], root, { home, env: { MEOWKIT_RUN_ID: "../x" } }).status).toBe(2);
	});
});
