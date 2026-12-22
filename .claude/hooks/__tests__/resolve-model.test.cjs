// The resolution order for "which model is this session running?".
//
// The order is the point: the detection artifact is canonical and the
// environment is the LAST place to look, because the host does not export a
// model identifier to end-of-session hooks. An environment variable that could
// override a real artifact value would let a stale shell export rewrite what
// every record written afterwards claims the session ran on.
//
// The artifact is also writable by any process with filesystem access and its
// value flows into log records and text substitution, so the sanitiser is
// asserted on a value carrying shell metacharacters rather than on a clean one.
//
// Run with: node --test .claude/hooks/__tests__/

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { resolveModel, UNKNOWN } = require('../lib/resolve-model.cjs');

/** A throwaway project root, optionally carrying a detection artifact. */
function projectWith(artifactBody) {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'resolve-model-'));
	if (artifactBody !== undefined) {
		const dir = path.join(root, '.meowkit', 'state');
		fs.mkdirSync(dir, { recursive: true });
		fs.writeFileSync(path.join(dir, 'detected-model.json'), artifactBody);
	}
	return root;
}

/** Resolve against an explicit env, so the ambient one cannot decide a case. */
function resolve(root, env = {}) {
	return resolveModel({ root, env, warn: () => {} });
}

test('a well-formed artifact answers the question', () => {
	const root = projectWith('{"model_id":"claude-sonnet-4-6","tier":"STANDARD","density":"FULL"}');
	assert.equal(resolve(root), 'claude-sonnet-4-6');
});

test('the artifact wins over an environment hint', () => {
	const root = projectWith('{"model_id":"claude-sonnet-4-6"}');
	assert.equal(resolve(root, { MEOWKIT_MODEL_HINT: 'opus-4-7' }), 'claude-sonnet-4-6');
});

test('an absent artifact falls back to the environment hint', () => {
	const root = projectWith(undefined);
	assert.equal(resolve(root, { MEOWKIT_MODEL_HINT: 'opus-4-7' }), 'opus-4-7');
});

test('an absent artifact with no hint resolves to unknown', () => {
	const root = projectWith(undefined);
	assert.equal(resolve(root), UNKNOWN);
});

test('a partially written artifact is salvaged by reading the field textually', () => {
	// A truncated write is the realistic failure, not a random string: the
	// identifier is present and JSON.parse still throws.
	const root = projectWith('{"model_id":"claude-haiku-4-5","tier":');
	assert.equal(resolve(root), 'claude-haiku-4-5');
});

test('an artifact with no recoverable identifier resolves to unknown', () => {
	const root = projectWith('{ this is not json');
	assert.equal(resolve(root), UNKNOWN);
});

test('a literal unknown in the artifact falls through to the environment hint', () => {
	const root = projectWith('{"model_id":"unknown"}');
	assert.equal(resolve(root, { MEOWKIT_MODEL_HINT: 'haiku-4-5' }), 'haiku-4-5');
});

test('a literal unknown is reported rather than passed on silently', () => {
	const root = projectWith('{"model_id":"unknown"}');
	const warnings = [];
	resolveModel({ root, env: {}, warn: (message) => warnings.push(message) });
	assert.equal(warnings.length, 1);
	assert.match(warnings[0], /model detection at session start failed/);
});

test('the identifier is sanitised, so a crafted value cannot survive', () => {
	const root = projectWith('{"model_id":"claude;rm -rf /"}');
	assert.equal(resolve(root), 'clauderm-rf');
});

test('the environment chain is ordered hint, then host, then vendor', () => {
	const root = projectWith(undefined);
	assert.equal(resolve(root, { MEOWKIT_MODEL_HINT: 'a', CLAUDE_MODEL: 'b', ANTHROPIC_MODEL: 'c' }), 'a');
	assert.equal(resolve(root, { CLAUDE_MODEL: 'b', ANTHROPIC_MODEL: 'c' }), 'b');
	assert.equal(resolve(root, { CLAUDE_MODEL_ID: 'd', ANTHROPIC_MODEL: 'c' }), 'd');
	assert.equal(resolve(root, { ANTHROPIC_MODEL: 'c' }), 'c');
});

test('a pre-move artifact location is still read', () => {
	// An install made before the state taxonomy settled keeps resolving, so the
	// move cannot silently turn a detected session into an unknown one.
	for (const rel of ['session-state', path.join('.claude', 'session-state')]) {
		const root = fs.mkdtempSync(path.join(os.tmpdir(), 'resolve-model-legacy-'));
		fs.mkdirSync(path.join(root, rel), { recursive: true });
		fs.writeFileSync(path.join(root, rel, 'detected-model.json'), '{"model_id":"claude-opus-4-6"}');
		assert.equal(resolve(root), 'claude-opus-4-6');
	}
});

test('the density script and the model detector return the same density for every model in the table', () => {
	const { execFileSync } = require('node:child_process');
	const { lookup, MODEL_TIERS } = require('../lib/density-lookup.cjs');
	const detector = require('../handlers/model-detector.cjs');
	const script = path.join(__dirname, '../../skills/autobuild/scripts/density-select.sh');
	const env = { PATH: process.env.PATH, HOME: os.tmpdir() };
	for (const id of [...Object.keys(MODEL_TIERS), 'claude-opus-5-5', 'claude-unknown-1']) {
		const expected = (lookup(id) || { density: 'FULL' }).density;
		const fromScript = execFileSync('bash', [script, '--model', id], { env, encoding: 'utf8' }).trim();
		const saved = {};
		const state = { save: (_name, data) => Object.assign(saved, data), load: () => null };
		detector({ model: id, root: projectWith(), env: {} }, state);
		assert.equal(fromScript, expected, `script, ${id}`);
		assert.equal(saved.density, expected, `detector, ${id}`);
	}
});

/** Run the session-start detector against an explicit env; returns [saved, stdout]. */
function detect(ctx) {
	const detector = require('../handlers/model-detector.cjs');
	const saved = {};
	const state = { save: (_name, data) => Object.assign(saved, data), load: () => null };
	const out = detector({ root: projectWith(), env: {}, ...ctx }, state);
	return [saved, out];
}

test('detection and resolution read the environment in the same order', () => {
	const env = { MEOWKIT_MODEL_HINT: 'claude-haiku-4-5', CLAUDE_MODEL: 'claude-opus-4-7', ANTHROPIC_MODEL: 'claude-sonnet-4-6' };
	const [saved] = detect({ env });
	assert.equal(saved.model_id, resolve(projectWith(undefined), env));
	assert.equal(saved.tier, 'TRIVIAL');
});

test('with no model on stdin, a vendor variable still identifies the model', () => {
	const [saved] = detect({ env: { ANTHROPIC_MODEL: 'claude-opus-5-5' } });
	assert.equal(saved.tier, 'COMPLEX');
	assert.equal(saved.confidence, 'env_ANTHROPIC_MODEL');
});

test('a Claude model name behind a non-Anthropic endpoint is not trusted', () => {
	const [saved, out] = detect({ model: 'claude-opus-4-7', env: { ANTHROPIC_BASE_URL: 'https://api.deepseek.com/anthropic' } });
	assert.equal(saved.tier, 'STANDARD');
	assert.equal(saved.density, 'FULL');
	assert.equal(saved.confidence, 'third_party_endpoint');
	assert.match(out, /api\.deepseek\.com/);
});

test('an Anthropic base URL keeps normal detection', () => {
	const [saved] = detect({ model: 'claude-opus-4-7', env: { ANTHROPIC_BASE_URL: 'https://api.anthropic.com' } });
	assert.equal(saved.tier, 'COMPLEX');
});

test('the cost estimate prices a tool result at the input rate', () => {
	const tracker = require('../handlers/budget-tracker.cjs');
	const store = {};
	const state = { load: (k) => store[k] ?? (k === 'detected-model' ? { tier: 'STANDARD' } : null), save: (k, v) => { store[k] = v; } };
	// 4,000,000 characters of tool output ≈ 1M tokens read back: $2 at the STANDARD input rate.
	tracker({ root: projectWith(), tool_input: '', tool_response: 'x'.repeat(4_000_000) }, state);
	assert.equal(store['budget-state'].estimated_input_tokens, 1_000_000);
	assert.equal(store['budget-state'].estimated_output_tokens, 0);
	assert.equal(store['budget-state'].estimated_cost_usd, 2);
});

test('the cost estimate uses the tier price unless the model has its own', () => {
	const tracker = require('../handlers/budget-tracker.cjs');
	const cost = (detected) => {
		const store = {};
		const state = { load: (k) => store[k] ?? (k === 'detected-model' ? detected : null), save: (k, v) => { store[k] = v; } };
		// 1M tokens in and 1M tokens out.
		tracker({ root: projectWith(), tool_input: 'x'.repeat(4_000_000), tool_response: 'x'.repeat(4_000_000) }, state);
		return store['budget-state'].estimated_cost_usd;
	};
	assert.equal(cost({ tier: 'COMPLEX', model_id: 'claude-opus-5-6' }), 24);
	assert.equal(cost({ tier: 'STANDARD', model_id: 'claude-sonnet-5-6' }), 12);
	assert.equal(cost({ tier: 'TRIVIAL', model_id: 'claude-haiku-5-5' }), 0.6);
	assert.equal(cost({ tier: 'COMPLEX', model_id: 'claude-fable-5-2' }), 48);
	assert.equal(cost({ tier: 'COMPLEX', model_id: 'claude-fable-5-1' }), 60);
	assert.equal(cost({ tier: 'TRIVIAL', model_id: 'us.anthropic.claude-haiku-4-5-20251001-v1:0' }), 6);
	assert.equal(cost(null), 12, 'an undetected model is priced as STANDARD');
});

// ---------------------------------------------------------------------------
// The density selector's command line. Every case runs with an environment
// built here, so an exported MEOWKIT_AUTOBUILD_MODE or model variable in the
// shell running the tests cannot decide one.

const { spawnSync, execFileSync } = require('node:child_process');
const DENSITY_SCRIPT = path.join(__dirname, '../../skills/autobuild/scripts/density-select.sh');
// The selector is a sh script and the no-node PATH is built from sh lookups and symlinks, so
// these cases run where sh does; the hooks-windows job has no /bin/sh.
const SH_ONLY = process.platform === 'win32' ? 'the density selector is a sh script' : false;
const BASH = SH_ONLY ? '' : execFileSync('/bin/sh', ['-c', 'command -v bash'], { encoding: 'utf8' }).trim();

/** A PATH holding only the tools the selector needs, and shown to hold no node. */
const NO_NODE_PATH = SH_ONLY ? '' : (() => {
	const bin = fs.mkdtempSync(path.join(os.tmpdir(), 'density-no-node-'));
	for (const tool of ['dirname', 'tr', 'sed']) {
		const at = execFileSync('/bin/sh', ['-c', `command -v ${tool}`], { encoding: 'utf8' }).trim();
		fs.symlinkSync(at, path.join(bin, tool));
	}
	return bin;
})();
const WITH_NODE_PATH = `${path.dirname(process.execPath)}${path.delimiter}${process.env.PATH}`;

function select(args, { env = {}, node = true } = {}) {
	const out = spawnSync(BASH, [DENSITY_SCRIPT, ...args], {
		env: { PATH: node ? WITH_NODE_PATH : NO_NODE_PATH, HOME: os.tmpdir(), ...env },
		encoding: 'utf8',
	});
	return { code: out.status, stdout: out.stdout.trim(), stderr: out.stderr };
}

test('the selector finds the shared table where it looks for it, so the node run reaches it', () => {
	// density-select.sh reads ../../../hooks/lib/density-lookup.cjs from its own folder; if that
	// file moves, both runs silently use the inline table and the parity test checks nothing.
	const lookup = path.resolve(path.dirname(DENSITY_SCRIPT), '../../../hooks/lib/density-lookup.cjs');
	assert.ok(fs.existsSync(lookup), `${lookup} is missing: the node run would use the inline table`);
	assert.match(fs.readFileSync(DENSITY_SCRIPT, 'utf8'), /\.\.\/\.\.\/\.\.\/hooks\/lib\/density-lookup\.cjs/);
});

test('the no-node PATH really has no node, and the other one does', { skip: SH_ONLY }, () => {
	const probe = (p) => spawnSync(BASH, ['-c', 'command -v node'], { env: { PATH: p } }).status;
	assert.notEqual(probe(NO_NODE_PATH), 0, `node is reachable on ${NO_NODE_PATH}`);
	assert.equal(probe(WITH_NODE_PATH), 0);
});

test('a density word under --tier prints that density in any letter case, whatever the model', { skip: SH_ONLY }, () => {
	for (const node of [true, false]) {
		for (const [word, density] of [['minimal', 'MINIMAL'], ['full', 'FULL'], ['lean', 'LEAN']]) {
			const cased = [word, word.toUpperCase(), word[0].toUpperCase() + word.slice(1)];
			for (const w of cased) {
				assert.deepEqual([select(['--tier', w], { node }).code, select(['--tier', w], { node }).stdout], [0, density], `${w}, node=${node}`);
				assert.equal(select(['--tier', w, '--model', 'claude-haiku-4-5'], { node }).stdout, density, `${w} beats haiku`);
			}
		}
	}
});

test('complexity words and auto answer as before, with and without a model', { skip: SH_ONLY }, () => {
	const cases = [
		[['--tier', 'trivial'], 'MINIMAL'],
		[['--tier', 'TRIVIAL', '--model', 'claude-opus-5-5'], 'MINIMAL'],
		[['--tier', 'standard'], 'FULL'],
		[['--tier', 'standard', '--model', 'claude-opus-5-5'], 'FULL'],
		[['--tier', 'complex'], 'FULL'],
		[['--tier', 'complex', '--model', 'claude-opus-5-5'], 'LEAN'],
		[['--tier', 'COMPLEX', '--model', 'claude-sonnet-5'], 'FULL'],
		[['--tier', 'auto', '--model', 'claude-haiku-4-5'], 'MINIMAL'],
		[['--tier', 'auto'], 'FULL'],
		[[], 'FULL'],
	];
	for (const node of [true, false]) {
		for (const [args, density] of cases) {
			const out = select(args, { node });
			assert.deepEqual([out.code, out.stdout], [0, density], `${args.join(' ')}, node=${node}`);
		}
	}
});

test('the environment override beats --tier, and a bad override or flag is a usage error', { skip: SH_ONLY }, () => {
	assert.equal(select(['--tier', 'lean'], { env: { MEOWKIT_AUTOBUILD_MODE: 'FULL' } }).stdout, 'FULL');
	assert.equal(select(['--tier', 'lean'], { env: { MEOWKIT_AUTOBUILD_MODE: 'fast' } }).code, 2);
	const bogus = select(['--tier', 'bogus']);
	assert.equal(bogus.code, 2);
	assert.match(bogus.stderr, /minimal\|full\|lean/);
	assert.match(bogus.stderr, /trivial\|standard\|complex/);
	assert.equal(select(['--tier']).code, 2);
});

test('the model variables are read hint, then host, then vendor', { skip: SH_ONLY }, () => {
	const env = { MEOWKIT_MODEL_HINT: 'claude-haiku-4-5', CLAUDE_MODEL: 'claude-opus-5-5', ANTHROPIC_MODEL: 'claude-sonnet-5' };
	for (const node of [true, false]) {
		assert.equal(select([], { env, node }).stdout, 'MINIMAL');
		assert.equal(select([], { env: { CLAUDE_MODEL: 'claude-opus-5-5', ANTHROPIC_MODEL: 'claude-haiku-4-5' }, node }).stdout, 'LEAN');
		assert.equal(select([], { env: { ANTHROPIC_MODEL: 'claude-haiku-4-5' }, node }).stdout, 'MINIMAL');
	}
});

// Today's answers at the version boundaries and for other vendors' ids. A change
// to any of them is a change to the table and should be made on purpose.
const PINNED = {
	'claude-opus-4-5': 'FULL',
	'claude-opus-4-5-20251101': 'FULL',
	'claude-opus-4-6': 'LEAN',
	'claude-opus-4-7': 'LEAN',
	// Unlisted Opus ids fall back to FULL: a default, not a measured result.
	'claude-opus-4-8': 'FULL',
	'claude-opus-5': 'LEAN',
	'claude-opus-5-5': 'LEAN',
	'claude-opus-5-6': 'LEAN',
	'claude-fable-5-2': 'LEAN',
	'claude-sonnet-4-5': 'FULL',
	'claude-sonnet-5-5': 'FULL',
	'claude-sonnet-5-6': 'FULL',
	'claude-haiku-4-5': 'MINIMAL',
	'claude-haiku-5-5': 'MINIMAL',
	'anthropic/claude-opus-5-5': 'LEAN',
	'us.anthropic.claude-opus-4-6-v1:0': 'LEAN',
	'claude-opus-4-6@20250805': 'LEAN',
	'openrouter/anthropic/claude-haiku-4-5': 'MINIMAL',
	'gpt-6.2-astra': 'FULL',
	'gemini-3.8-flash': 'FULL',
	'glm-5.2': 'FULL',
	'deepseek-v4-pro': 'FULL',
	'qwen3-coder-480b': 'FULL',
	'claude-unknown-1': 'FULL',
};

/** The id in lower, mixed (each segment capitalised) and upper case. */
function cases(id) {
	const mixed = id.replace(/(^|[-/.])([a-z])/g, (_m, sep, c) => sep + c.toUpperCase());
	return [id, mixed, id.toUpperCase()];
}

test('an id gets the same density with and without node, in any letter case', { skip: SH_ONLY }, () => {
	const { lookup, MODEL_TIERS } = require('../lib/density-lookup.cjs');
	const ids = [...new Set([...Object.keys(MODEL_TIERS), ...Object.keys(PINNED)])];
	for (const id of ids) {
		const expected = PINNED[id] ?? (lookup(id) || { density: 'FULL' }).density;
		for (const cased of cases(id)) {
			const withNode = select(['--model', cased]).stdout;
			const withoutNode = select(['--model', cased], { node: false }).stdout;
			assert.equal(withNode, expected, `with node, ${cased}`);
			assert.equal(withoutNode, expected, `without node, ${cased}`);
		}
	}
});

test('other vendors stay FULL under --tier complex: only a listed id gets LEAN', { skip: SH_ONLY }, () => {
	for (const id of ['gpt-6.2-astra', 'gemini-3.8-flash', 'glm-5.2', 'deepseek-v4-pro', 'claude-opus-4-8']) {
		for (const node of [true, false]) {
			assert.equal(select(['--tier', 'complex', '--model', id], { node }).stdout, 'FULL', `${id}, node=${node}`);
		}
	}
});
