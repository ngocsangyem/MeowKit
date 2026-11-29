// The output-limit guidance in development-rules.md tells an agent to report a checked command's
// own exit status: send the output to a temporary file outside the repository, save the status
// immediately, then show a bounded part of the file and delete it. This test runs that form and
// proves the status that comes out is the command's, not the display step's or the cleanup's.
//
// Display and cleanup failures are simulated with `head` and `rm` shims earlier on PATH, so the
// form under test is the same text in every case.
import { afterEach, describe, expect, it } from "vitest";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

/** The recommended capture-then-excerpt form, as POSIX sh. `$@` is the checked command. */
const CAPTURE_THEN_EXCERPT = [
	'out=$(mktemp "${TMPDIR:-/tmp}/check-output.XXXXXX") || exit 2',
	'"$@" >"$out" 2>&1',
	"status=$?",
	'head -n 100 "$out" || true',
	'rm -f "$out" || true',
	'exit "$status"',
].join("\n");

const scratch: string[] = [];

function scratchDir(prefix: string): string {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
	scratch.push(dir);
	return dir;
}

/** A git repository standing in for the project the agent works in. */
function projectRepo(): string {
	const dir = scratchDir("output-cap-project-");
	spawnSync("git", ["init", "-q"], { cwd: dir });
	return dir;
}

/** A bin directory holding one shim per name, each exiting 1 without doing its job. */
function failingShims(names: string[]): string {
	const dir = scratchDir("output-cap-shims-");
	for (const name of names) {
		const file = path.join(dir, name);
		fs.writeFileSync(file, "#!/bin/sh\nexit 1\n");
		fs.chmodSync(file, 0o755);
	}
	return dir;
}

interface Run {
	status: number | null;
	stdout: string;
	tmpLeft: string[];
	project: string;
}

function runForm(command: string[], options: { failing?: string[] } = {}): Run {
	const project = projectRepo();
	const tmp = scratchDir("output-cap-tmp-");
	const pathPrefix = options.failing?.length ? `${failingShims(options.failing)}${path.delimiter}` : "";
	const result = spawnSync("sh", ["-c", CAPTURE_THEN_EXCERPT, "form", ...command], {
		cwd: project,
		encoding: "utf8",
		env: { ...process.env, TMPDIR: tmp, PATH: `${pathPrefix}${process.env.PATH ?? ""}` },
	});
	return { status: result.status, stdout: result.stdout, tmpLeft: fs.readdirSync(tmp), project };
}

function workingTreeStatus(project: string): string {
	return spawnSync("git", ["status", "--porcelain", "--untracked-files=all"], { cwd: project, encoding: "utf8" })
		.stdout;
}

afterEach(() => {
	for (const dir of scratch.splice(0)) fs.rmSync(dir, { recursive: true, force: true });
});

describe("capture-then-excerpt keeps the checked command's exit status", () => {
	it("returns 0 for a passing command and leaves no temporary file or project change", () => {
		const run = runForm(["sh", "-c", "echo all tests passed"]);
		expect(run.status).toBe(0);
		expect(run.stdout).toContain("all tests passed");
		expect(run.tmpLeft).toEqual([]);
		expect(workingTreeStatus(run.project)).toBe("");
	});

	it("returns the failing status even when the output reads like a pass", () => {
		const run = runForm(["sh", "-c", 'echo "exit code 0"; exit 1']);
		expect(run.status).toBe(1);
		expect(run.tmpLeft).toEqual([]);
		expect(workingTreeStatus(run.project)).toBe("");
	});

	it("bounds what is shown for long output and still returns the command's status", () => {
		const run = runForm(["sh", "-c", "i=0; while [ $i -lt 20000 ]; do echo line $i; i=$((i+1)); done; exit 7"]);
		expect(run.status).toBe(7);
		expect(run.stdout.trimEnd().split("\n")).toHaveLength(100);
		expect(run.tmpLeft).toEqual([]);
		expect(workingTreeStatus(run.project)).toBe("");
	});

	it("returns 127 for a missing executable", () => {
		const run = runForm(["no-such-checker-on-this-path"]);
		expect(run.status).toBe(127);
		expect(run.tmpLeft).toEqual([]);
		expect(workingTreeStatus(run.project)).toBe("");
	});

	it("returns the saved status when the display step fails", () => {
		const run = runForm(["sh", "-c", "echo boom; exit 7"], { failing: ["head"] });
		expect(run.status).toBe(7);
		expect(run.tmpLeft).toEqual([]);
	});

	it("returns the saved status when the cleanup step fails", () => {
		const run = runForm(["sh", "-c", "echo boom; exit 7"], { failing: ["rm"] });
		expect(run.status).toBe(7);
		expect(run.stdout).toContain("boom");
		// The temporary file is outside the project, so a failed cleanup never dirties it.
		expect(workingTreeStatus(run.project)).toBe("");
	});

	it("returns the saved status when both display and cleanup fail", () => {
		const run = runForm(["sh", "-c", "echo boom; exit 7"], { failing: ["head", "rm"] });
		expect(run.status).toBe(7);
		expect(workingTreeStatus(run.project)).toBe("");
	});

	it("contrast: a pipeline ending in head reports head's status, hiding the failure", () => {
		const piped = spawnSync("sh", ["-c", "sh -c 'echo boom; exit 1' | head -n 100"], { encoding: "utf8" });
		expect(piped.status).toBe(0);
	});
});
