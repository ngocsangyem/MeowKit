// The shell scripts take their cost thresholds from the committed config.
//
// They used to read them from the environment, and the sprint that moved the
// thresholds into `.meowkit/config.yaml` left those reads in place: the kit then
// told a user to unset the variables while two shipped scripts were the only
// things still reading them, so following the advice silently removed a cost
// brake. A shell cannot parse YAML, so it asks the hook-side reader — and what
// has to be asserted is the end-to-end behaviour, not the presence of the call.
//
// Both scripts are cost brakes, so the fallback direction is asserted too: with
// no config at all they keep their documented defaults rather than failing shut.
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = join(HERE, "..", "..");
const TRACKER = join(REPO_ROOT, ".claude/skills/autobuild/scripts/budget-tracker.sh");
const CANARY = join(REPO_ROOT, ".claude/skills/benchmark/scripts/run-canary.sh");

/**
 * A throwaway project, optionally carrying a config and a spend of `usd` in the
 * budget helper's ledger for its default run. The install record marks it as a
 * project, the way every install does, so the helper finds it with or without a
 * config file.
 */
function scratch(config: string | null, usd?: number): string {
	const dir = mkdtempSync(join(tmpdir(), "mewkit-shell-"));
	mkdirSync(join(dir, ".meowkit", "state", "ownership"), { recursive: true });
	// The observer names come from the project's own registry; without one every
	// `hooks.<name>` key would read as unknown and reject the whole file.
	mkdirSync(join(dir, ".claude", "hooks"), { recursive: true });
	execFileSync("cp", [join(REPO_ROOT, ".claude/hooks/handlers.json"), join(dir, ".claude/hooks/handlers.json")]);
	if (config !== null) writeFileSync(join(dir, ".meowkit", "config.yaml"), config, "utf8");
	if (usd !== undefined) {
		const runDir = join(dir, "tasks", "autobuild-runs", "current");
		mkdirSync(runDir, { recursive: true });
		writeFileSync(
			join(runDir, "budget-ledger.jsonl"),
			`{"run_id": "current", "kind": "created", "origin": "init", "ts": "t"}\n{"run_id": "current", "step": "s", "usd": ${usd}, "ts": "t"}\n`,
			"utf8",
		);
	}
	return dir;
}

/** Run one of the scripts inside `dir`, with no inherited environment to lean on. */
function run(script: string, args: string[], dir: string): { status: number; out: string } {
	const result = spawnSync("bash", [script, ...args], {
		cwd: dir,
		encoding: "utf8",
		env: { PATH: process.env.PATH ?? "", HOME: join(dir, "no-home") },
	});
	return { status: result.status ?? -1, out: `${result.stdout ?? ""}${result.stderr ?? ""}` };
}

describe("the budget tracker resolves its thresholds from the config", () => {
	it("blocks on a user cap the config sets", () => {
		const dir = scratch("budget:\n  cap: 20\n", 25);
		const { status, out } = run(TRACKER, ["check"], dir);
		expect(out).toContain("exceeds user cap $20");
		expect(status).toBe(3);
	});

	it("blocks on a hard block the config lowers", () => {
		const dir = scratch("budget:\n  block: 10\n", 25);
		const { status, out } = run(TRACKER, ["check"], dir);
		expect(out).toContain("exceeds hard block $10");
		expect(status).toBe(2);
	});

	it("warns on a warn threshold the config lowers", () => {
		const dir = scratch("budget:\n  warn: 5\n", 7);
		const { status, out } = run(TRACKER, ["check"], dir);
		expect(out).toContain("exceeds warn threshold $5");
		expect(status).toBe(1);
	});

	it("keeps its documented defaults when there is no config", () => {
		const dir = scratch(null, 25);
		const { status, out } = run(TRACKER, ["check"], dir);
		expect(out).toContain("OK: $25.00");
		expect(status).toBe(0);
	});

	it("keeps them when the config cannot be parsed, rather than failing shut", () => {
		const dir = scratch("budget:\n\tcap: 1\n", 25);
		const { status } = run(TRACKER, ["check"], dir);
		expect(status).toBe(0);
	});
});

describe("the config reader's two output modes", () => {
	const READER = join(REPO_ROOT, ".claude/hooks/lib/config-get.cjs");
	const read = (args: string[], dir: string, home: string): string =>
		execFileSync("node", [READER, ...args], {
			encoding: "utf8",
			env: { PATH: process.env.PATH ?? "", HOME: home, CLAUDE_PROJECT_DIR: dir },
		});

	it("prints one value line by default, as callers in command substitution expect", () => {
		const dir = scratch("budget:\n  cap: 20\n");
		expect(read(["budget.cap", "0"], dir, join(dir, "no-home"))).toBe("20\n");
	});

	it("with --with-source, also names the level that answered and each rejected file", () => {
		const dir = scratch("budget:\n  cap: 2.5\n");
		const home = join(dir, "home");
		mkdirSync(join(home, ".meowkit"), { recursive: true });
		writeFileSync(join(home, ".meowkit", "config.yaml"), "budget:\n  cap: 80\n", "utf8");
		const lines = read(["--with-source", "budget.cap", "0"], dir, home).trimEnd().split("\n");
		expect(lines[0]).toBe("80");
		expect(lines[1]).toBe("level user");
		expect(lines[2]).toMatch(new RegExp(`^error ${dir}/\\.meowkit/config\\.yaml \\(project config\\): `));
		expect(lines).toHaveLength(3);
		expect(read(["budget.cap", "0"], dir, home)).toBe("80\n");
	});
});

describe("the canary cap comes from the config", () => {
	it("prefers the configured cap over the one passed in", () => {
		const dir = scratch("budget:\n  cap: 20\n");
		writeFileSync(join(dir, "ledger.jsonl"), '{"costUsd": 21}\n', "utf8");
		const { status, out } = run(CANARY, ["check-cap", "ledger.jsonl", "100"], dir);
		expect(out).toContain("$20.00");
		expect(status).toBe(2);
	});

	it("falls back to the cap passed in when the config sets none", () => {
		const dir = scratch("budget:\n  cap: 0\n");
		writeFileSync(join(dir, "ledger.jsonl"), '{"costUsd": 21}\n', "utf8");
		const { status } = run(CANARY, ["check-cap", "ledger.jsonl", "100"], dir);
		expect(status).toBe(0);
	});
});
