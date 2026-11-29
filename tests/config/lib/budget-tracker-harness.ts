// Throwaway projects and a runner for the autobuild budget helper.
//
// Every run gets an explicit environment (PATH, HOME, optional variables) so
// nothing from the machine running the suite answers for the project: a real
// user config or project variable would otherwise decide the cap.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import {
	existsSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	readdirSync,
	realpathSync,
	symlinkSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = join(HERE, "..", "..", "..");
export const TRACKER = join(REPO_ROOT, ".claude/skills/autobuild/scripts/budget-tracker.sh");

export interface Result {
	status: number;
	stdout: string;
	stderr: string;
}

/** A fresh folder for one test, holding an empty home directory. */
export function sandbox(): { base: string; home: string } {
	// The helper names folders by their physical path; macOS links /var to /private/var.
	const base = realpathSync(mkdtempSync(join(tmpdir(), "mewkit-budget-")));
	const home = join(base, "home");
	mkdirSync(home);
	return { base, home };
}

/**
 * A project folder under `base`. `marker`: `config` writes `.meowkit/config.yaml`
 * (with `config` text, empty when omitted), `ownership` writes only the install
 * record, `none` writes neither.
 */
export function project(
	base: string,
	rel: string,
	opts: { marker?: "config" | "ownership" | "none"; config?: string; git?: boolean } = {},
): string {
	const dir = join(base, rel);
	mkdirSync(dir, { recursive: true });
	const marker = opts.marker ?? "config";
	if (marker === "config") {
		mkdirSync(join(dir, ".meowkit"), { recursive: true });
		writeFileSync(join(dir, ".meowkit", "config.yaml"), opts.config ?? "", "utf8");
	} else if (marker === "ownership") {
		mkdirSync(join(dir, ".meowkit", "state", "ownership"), { recursive: true });
		writeFileSync(join(dir, ".meowkit", "state", "ownership", "codex.json"), "{}\n", "utf8");
	}
	if (opts.git) execFileSync("git", ["init", "-q", dir]);
	return dir;
}

export function userConfig(home: string, text: string): void {
	mkdirSync(join(home, ".meowkit"), { recursive: true });
	writeFileSync(join(home, ".meowkit", "config.yaml"), text, "utf8");
}

/** A run folder holding a run.md whose frontmatter says `budget_spent`. */
export function runMd(root: string, runId: string, spent: string): string {
	const dir = join(root, "tasks", "autobuild-runs", runId);
	mkdirSync(dir, { recursive: true });
	writeFileSync(join(dir, "run.md"), `---\nrun_id: ${runId}\nbudget_spent: ${spent}\n---\n\n# Run\n`, "utf8");
	return dir;
}

export function ledgerPath(root: string, runId: string): string {
	return join(root, "tasks", "autobuild-runs", runId, "budget-ledger.jsonl");
}

export function ledgerLines(root: string, runId: string): Record<string, unknown>[] {
	return readFileSync(ledgerPath(root, runId), "utf8")
		.split("\n")
		.filter((l) => l.trim() !== "")
		.map((l) => JSON.parse(l) as Record<string, unknown>);
}

/** Every path under `dir`, relative, for asserting that nothing was created there. */
export function tree(dir: string): string[] {
	const out: string[] = [];
	const walk = (d: string, prefix: string): void => {
		for (const entry of readdirSync(d, { withFileTypes: true })) {
			const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
			out.push(rel);
			if (entry.isDirectory()) walk(join(d, entry.name), rel);
		}
	};
	if (existsSync(dir)) walk(dir, "");
	return out.sort();
}

export interface RunOptions {
	home: string;
	env?: Record<string, string>;
	path?: string;
	script?: string;
}

function environment(opts: RunOptions): Record<string, string> {
	return { PATH: opts.path ?? process.env.PATH ?? "", HOME: opts.home, ...(opts.env ?? {}) };
}

/** Run the helper in `cwd` with nothing inherited but PATH. */
export function run(args: string[], cwd: string, opts: RunOptions): Result {
	const r = spawnSync("bash", [opts.script ?? TRACKER, ...args], { cwd, encoding: "utf8", env: environment(opts) });
	return { status: r.status ?? -1, stdout: r.stdout ?? "", stderr: r.stderr ?? "" };
}

/** Several helper calls started at the same moment. */
export function runTogether(calls: string[][], cwd: string, opts: RunOptions): Promise<Result[]> {
	return Promise.all(
		calls.map(
			(args) =>
				new Promise<Result>((resolve) => {
					const child = spawn("bash", [opts.script ?? TRACKER, ...args], { cwd, env: environment(opts) });
					let stdout = "";
					let stderr = "";
					child.stdout.on("data", (d: Buffer) => (stdout += d.toString()));
					child.stderr.on("data", (d: Buffer) => (stderr += d.toString()));
					child.on("close", (code) => resolve({ status: code ?? -1, stdout, stderr }));
				}),
		),
	);
}

/**
 * A PATH holding the tools the helper uses but no `node`, so the test can assert
 * node is absent rather than assume it.
 */
export function pathWithoutNode(base: string): string {
	const bin = join(base, "bin-no-node");
	mkdirSync(bin);
	for (const tool of ["bash", "awk", "sed", "date", "dirname", "mkdir", "ln", "rm", "cat", "git", "env"]) {
		const found = spawnSync("bash", ["-c", `command -v ${tool}`], { encoding: "utf8" }).stdout.trim();
		if (found) symlinkSync(found, join(bin, tool));
	}
	return bin;
}
