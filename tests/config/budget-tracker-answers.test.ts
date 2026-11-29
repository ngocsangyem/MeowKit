// The user's answers to the budget question are a per-run record, and the
// helper says whether the run still needs one.
//
// With a cap set and spend partly unknown, a run must not start its next
// spending step until somebody answers; nothing answers for them, and an
// answer never loosens the cap's own stop. Each answer is kept in the run's
// ledger with its time and the cost state it was given against, so a resume
// sees what was decided and an inherited figure is never counted twice.
import { describe, expect, it } from "vitest";
import { ledgerLines, project, run, runMd, runTogether, sandbox } from "./lib/budget-tracker-harness";

const RUN = "261129-1500-demo";
const env = { MEOWKIT_RUN_ID: RUN };
const capped = "budget:\n  cap: 1\n";

/** The state word after `answer:` in the incomplete-total marker, or null when there is no marker. */
function answer(stderr: string): string | null {
	const m = /@@BUDGET_INCOMPLETE@@.*; answer: ([a-z-]+)/.exec(stderr);
	return m ? m[1] : null;
}

describe("the answer state", () => {
	it("needs an answer with a cap and an unreported step, and none without a cap", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: capped });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		expect(answer(run(["check"], root, { home, env }).stderr)).toBe("needs-answer");
		const free = project(base, "F");
		run(["init"], free, { home, env });
		run(["add", "unknown", "s1"], free, { home, env });
		expect(answer(run(["check"], free, { home, env }).stderr)).toBe("no-cap");
	});

	it("next-gap: no question until a step is recorded unknown after the answer", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: capped });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		expect(answer(run(["check", "--gaps", "next-gap"], root, { home, env }).stderr)).toBe("next-gap");
		run(["add", "0.2", "s2"], root, { home, env });
		expect(answer(run(["check"], root, { home, env }).stderr)).toBe("next-gap");
		run(["add", "unknown", "s3"], root, { home, env });
		expect(answer(run(["check"], root, { home, env }).stderr)).toBe("needs-answer");
	});

	it("next-gap records whether an inherited figure was open, and covers that figure until the next gap", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: capped });
		runMd(root, RUN, "0.5");
		run(["add", "unknown", "s1"], root, { home, env });
		// Answered while the figure is open: covered until the next unknown step.
		expect(answer(run(["check", "--gaps", "next-gap"], root, { home, env }).stderr)).toBe("next-gap");
		const line = ledgerLines(root, RUN).find((l) => l.gaps === "next-gap");
		expect(line).toMatchObject({ inherited_open: 1, unreported: 1 });
	});

	it("stop keeps the run stopped across resumes until a new answer replaces it", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: capped });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		expect(answer(run(["check", "--gaps", "stop"], root, { home, env }).stderr)).toBe("stopped");
		for (let resume = 0; resume < 3; resume++) {
			expect(answer(run(["check"], root, { home, env }).stderr)).toBe("stopped");
		}
		expect(answer(run(["check", "--gaps", "next-gap"], root, { home, env }).stderr)).toBe("next-gap");
	});

	it("confirmed-only covers this run, never the cap's stop, and not the next run", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: capped });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		expect(answer(run(["check", "--gaps", "confirmed-only"], root, { home, env }).stderr)).toBe("confirmed-only");
		run(["add", "unknown", "s2"], root, { home, env });
		expect(answer(run(["check"], root, { home, env }).stderr)).toBe("confirmed-only");
		run(["add", "1.5", "s3"], root, { home, env });
		const over = run(["check"], root, { home, env });
		expect(over.status).toBe(3);
		expect(answer(over.stderr)).toBe("confirmed-only");

		const other = { MEOWKIT_RUN_ID: "261129-1600-next" };
		run(["init"], root, { home, env: other });
		run(["add", "unknown", "s1"], root, { home, env: other });
		expect(answer(run(["check"], root, { home, env: other }).stderr)).toBe("needs-answer");
	});

	it("is never chosen without an answer: repeated checks leave it needing one", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: capped });
		run(["init"], root, { home, env });
		run(["add", "unknown", "s1"], root, { home, env });
		for (let i = 0; i < 3; i++) expect(answer(run(["check"], root, { home, env }).stderr)).toBe("needs-answer");
		expect(ledgerLines(root, RUN).filter((l) => l.kind === "answer")).toHaveLength(0);
	});
});

describe("the recorded answer", () => {
	it("carries its time and the cost state it was given against", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 50\n" });
		runMd(root, RUN, "40");
		run(["add", "2.5", "s1"], root, { home, env });
		run(["add", "unknown", "s2"], root, { home, env });
		run(["check", "--inherited", "set-aside", "--gaps", "next-gap"], root, { home, env });
		const answers = ledgerLines(root, RUN).filter((l) => l.kind === "answer");
		expect(answers).toHaveLength(2);
		expect(answers[0]).toMatchObject({
			inherited: "set-aside",
			applies_to_usd: 40,
			confirmed_usd: 2.5,
			unreported: 1,
			inherited_open: 1,
		});
		expect(answers[1]).toMatchObject({ gaps: "next-gap", confirmed_usd: 2.5, unreported: 1, inherited_open: 1 });
		for (const a of answers) expect(String(a.ts)).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
	});

	it("an inherited figure gets one ruling: re-runs and resumes do not count it twice", () => {
		const { base, home } = sandbox();
		const root = project(base, "P", { config: "budget:\n  cap: 100\n" });
		runMd(root, RUN, "40");
		run(["add", "5", "s1"], root, { home, env });
		run(["check", "--inherited", "count"], root, { home, env });
		run(["check", "--inherited", "count"], root, { home, env });
		run(["check", "--inherited", "set-aside"], root, { home, env });
		expect(run(["total"], root, { home, env }).stdout.trim()).toBe("45.00");
		expect(ledgerLines(root, RUN).filter((l) => l.kind === "answer")).toHaveLength(1);
	});

	it("two rulings given at once settle on one, counted once", async () => {
		for (let attempt = 0; attempt < 5; attempt++) {
			const { base, home } = sandbox();
			const root = project(base, "P");
			runMd(root, RUN, "40");
			run(["add", "5", "s1"], root, { home, env });
			await runTogether(
				[
					["check", "--inherited", "count"],
					["check", "--inherited", "set-aside"],
				],
				root,
				{ home, env },
			);
			const first = ledgerLines(root, RUN).find((l) => l.kind === "answer");
			const expected = first?.inherited === "count" ? "45.00" : "5.00";
			expect(run(["total"], root, { home, env }).stdout.trim()).toBe(expected);
			expect(run(["total"], root, { home, env }).stdout.trim()).toBe(expected);
		}
	});

	it("refuses an answer it does not know, and records nothing", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		run(["init"], root, { home, env });
		expect(run(["check", "--gaps", "maybe"], root, { home, env }).status).toBe(2);
		expect(run(["check", "--gaps"], root, { home, env }).status).toBe(2);
		expect(run(["check", "--inherited", "half"], root, { home, env }).status).toBe(2);
		expect(ledgerLines(root, RUN).filter((l) => l.kind === "answer")).toHaveLength(0);
	});

	it("ignores an inherited ruling on a run that has no inherited figure", () => {
		const { base, home } = sandbox();
		const root = project(base, "P");
		run(["init"], root, { home, env });
		const r = run(["check", "--inherited", "count"], root, { home, env });
		expect(r.stderr).toContain("no inherited figure");
		expect(ledgerLines(root, RUN).filter((l) => l.kind === "answer")).toHaveLength(0);
	});
});
