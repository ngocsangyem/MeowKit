// The home folder is never a project root because of what sits in it.
//
// `~/.meowkit/config.yaml` is the user-scope config and a global install may
// keep its record in `~/.meowkit/state/ownership`. Taking either as a project
// marker would give every project-less shell under home one shared ledger in
// `~/tasks/`, and the "no project found" diagnostic would never show.
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ledgerPath, project, run, sandbox, tree, userConfig } from "./lib/budget-tracker-harness";

const env = { MEOWKIT_RUN_ID: "261129-1500-demo" };

/** A home folder holding the user config and a global install record. */
function homeWithUserScope(): { base: string; home: string } {
	const box = sandbox();
	userConfig(box.home, "budget:\n  cap: 50\n");
	mkdirSync(join(box.home, ".meowkit", "state", "ownership"), { recursive: true });
	writeFileSync(join(box.home, ".meowkit", "state", "ownership", "claude-code.json"), "{}\n", "utf8");
	return box;
}

describe("a shell under home", () => {
	it("with no project marker below home finds no project and writes nothing anywhere", () => {
		const { home } = homeWithUserScope();
		const shell = join(home, "scratch", "x");
		mkdirSync(shell, { recursive: true });
		const before = tree(home);
		const added = run(["add", "2", "s1"], shell, { home, env });
		expect(added.status).toBe(0);
		expect(added.stderr).toContain("no project found");
		for (const sub of [["check"], ["total"], ["init"]]) {
			const r = run(sub, shell, { home, env });
			expect(r.status).toBe(0);
			expect(r.stderr).toContain("no project found");
			expect(r.stderr).toContain("cap not evaluated");
		}
		expect(tree(home)).toEqual(before);
	});

	it("with only the install record in home, and no user config, still finds no project", () => {
		const { home } = sandbox();
		mkdirSync(join(home, ".meowkit", "state", "ownership"), { recursive: true });
		const shell = join(home, "y");
		mkdirSync(shell);
		const r = run(["add", "2", "s1"], shell, { home, env });
		expect(r.stderr).toContain("no project found");
		expect(tree(home)).toEqual([".meowkit", ".meowkit/state", ".meowkit/state/ownership", "y"]);
	});

	it("uses a project marked below home, and its own cap, not the user scope's folder", () => {
		const { home } = homeWithUserScope();
		const root = project(home, "work/P", { config: "budget:\n  cap: 1\n" });
		const shell = join(root, "src");
		mkdirSync(shell);
		run(["add", "2", "s1"], shell, { home, env });
		const r = run(["check"], shell, { home, env });
		expect(r.status).toBe(3);
		expect(r.stderr).toContain(`project root ${root}`);
		expect(existsSync(ledgerPath(root, env.MEOWKIT_RUN_ID))).toBe(true);
		expect(tree(home).filter((p) => p.startsWith("tasks"))).toEqual([]);
	});
});
