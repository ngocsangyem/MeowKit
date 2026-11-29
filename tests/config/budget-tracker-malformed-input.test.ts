// Input the budget helper did not expect leaves the run open and the ledger valid.
//
// A cost brake fails open: a ledger it cannot read is reported on stderr and
// never turned into a warning exit. What it writes stays valid JSON, run ids
// are compared as text (a `.` in one is not a wildcard), and sums stay exact
// past $2147.48, where an awk that clamps `%d` to 2^31-1 millionths would stop.
import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ledgerLines, ledgerPath, project, run, runMd, sandbox } from "./lib/budget-tracker-harness";

const RUN = "261129-1600-demo";
const env = { MEOWKIT_RUN_ID: RUN };
const canChmodShut = process.platform !== "win32" && process.getuid?.() !== 0;

describe("an unreadable ledger", () => {
	it.runIf(canChmodShut)("fails open: total prints one number, check exits 0, one diagnostic each", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		run(["init"], root, { home, env });
		run(["add", "5", "s1"], root, { home, env });
		chmodSync(ledgerPath(root, RUN), 0o000);
		try {
			const total = run(["total"], root, { home, env });
			expect(total.status).toBe(0);
			expect(total.stdout).toBe("0.00\n");
			expect(total.stderr).toContain("cannot read the ledger");
			const check = run(["check"], root, { home, env });
			expect(check.status).toBe(0);
			expect(check.stderr).toContain("cannot read the ledger");
			expect(check.stderr).toContain("cap not evaluated");
			expect(check.stderr).not.toContain("unbound variable");
		} finally {
			chmodSync(ledgerPath(root, RUN), 0o644);
		}
	});

	it("an empty ledger reads as nothing spent", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 1\n" });
		mkdirSync(join(root, "tasks", "autobuild-runs", RUN), { recursive: true });
		writeFileSync(ledgerPath(root, RUN), "", "utf8");
		expect(run(["total"], root, { home, env }).stdout).toBe("0.00\n");
		expect(run(["check"], root, { home, env }).status).toBe(0);
	});
});

describe("amounts with a leading zero", () => {
	it("are refused by add and --cap, while 0 and 0.5 are accepted", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		run(["init"], root, { home, env });
		expect(run(["add", "007", "s1"], root, { home, env }).status).toBe(2);
		expect(run(["add", "00.5", "s1"], root, { home, env }).status).toBe(2);
		expect(run(["add", "0", "s2"], root, { home, env }).status).toBe(0);
		expect(run(["add", "0.5", "s3"], root, { home, env }).status).toBe(0);
		expect(run(["check", "--cap", "05"], root, { home, env }).status).toBe(2);
		expect(ledgerLines(root, RUN).map((l) => l.usd)).toEqual([undefined, 0, 0.5]);
	});

	it("in run.md's budget_spent are written as a valid JSON number", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		runMd(root, RUN, "007.50");
		run(["add", "1", "s1"], root, { home, env });
		expect(ledgerLines(root, RUN)[0]).toMatchObject({ origin: "inherited", inherited_usd: 7.5 });
	});
});

describe("run ids", () => {
	it("are matched as text, in the run's ledger and in the old shared log", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		const dotted = { MEOWKIT_RUN_ID: "261129-1600-a.b" };
		mkdirSync(join(root, ".meowkit", "telemetry"), { recursive: true });
		writeFileSync(
			join(root, ".meowkit", "telemetry", "cost-log.json"),
			'{"run_id": "261129-1600-aXb", "step": "s0", "usd": 5, "ts": "t"}\n' +
				'{"run_id": "261129-1600-a.b", "step": "s1", "usd": 12345.678, "ts": "t"}\n',
			"utf8",
		);
		const r = run(["check"], root, { home, env: dotted });
		expect(r.stderr).toContain("old shared log held 1 helper line(s) totalling $12345.678,");
		const shared = { ...dotted, MEOWKIT_COST_LOG: ".meowkit/telemetry/cost-log.json" };
		expect(run(["total"], root, { home, env: shared }).stdout).toBe("12345.678\n");
	});
});

/** PATH variants that put each awk found on this machine first. */
function awkVariants(base: string): { name: string; path: string }[] {
	const out = [{ name: "awk", path: process.env.PATH ?? "" }];
	for (const name of ["mawk", "gawk"]) {
		const found = spawnSync("bash", ["-c", `command -v ${name}`], { encoding: "utf8" }).stdout.trim();
		if (!found) continue;
		const bin = join(base, `bin-${name}`);
		mkdirSync(bin);
		symlinkSync(found, join(bin, "awk"));
		out.push({ name, path: `${bin}:${process.env.PATH ?? ""}` });
	}
	return out;
}

describe("large sums", () => {
	it("stay exact and trip the cap above $2147.48 with every awk on this machine", () => {
		const { base, home } = sandbox();
		for (const awk of awkVariants(base)) {
			const root = project(base, `P-${awk.name}`, { config: "budget:\n  warn: 100000\n  block: 100000\n" });
			const opts = { home, env, path: awk.path };
			run(["init"], root, opts);
			run(["add", "2000", "s1"], root, opts);
			run(["add", "500.000001", "s2"], root, opts);
			expect(run(["total"], root, opts).stdout, awk.name).toBe("2500.000001\n");
			expect(run(["check", "--cap", "2500"], root, opts).status, awk.name).toBe(3);
			expect(run(["check", "--cap", "2500.000001"], root, opts).status, awk.name).toBe(0);
		}
	});
});

describe("usage", () => {
	it("names every subcommand and answer flag when a subcommand is unknown", () => {
		const { base, home } = sandbox();
		const r = run(["nope"], project(base, "P"), { home });
		expect(r.status).toBe(2);
		for (const word of ["init", "add", "total", "check", "--cap", "--inherited", "--gaps"]) {
			expect(r.stderr).toContain(word);
		}
	});
});
