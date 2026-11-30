'use strict';
// config-keys.cjs — what the project config may contain, for the hook-side reader.
//
// The CLI holds the same surface as a zod schema and publishes it as JSON Schema.
// A hook cannot load either (no npm on a hook path, and the published schema is
// not part of an installed project), so the surface is spelled out once more here
// and a drift test asserts the two agree. Declaring it twice is the cost of the
// zero-dependency guarantee; a test that fails on a one-sided change is what
// makes that cost safe.
//
// Observer names are NOT listed: they are read from the registry, so adding an
// observer gives it a toggle automatically and the key can never name a handler
// that does not exist.

/**
 * Hooks that may never be switched off, each with why, for the rejection
 * message: the credential guard, the ship check, and the hard-blocking guards.
 */
const PROTECTED_REASON = {
  'privacy-block': 'it blocks reads of credential files',
  'pre-ship': 'it runs lint, related tests and type-check before a commit, push or merge',
  'check-careful': 'it is a hard-blocking guard',
  'check-freeze': 'it is a hard-blocking guard',
  'check-report-path': 'it is a hard-blocking guard',
};

/** The same names as a list, derived so the two cannot fall out of step. */
const PROTECTED_HOOKS = Object.keys(PROTECTED_REASON);

/**
 * Settings that live in session state and may never become config keys, with
 * the reason each one stays out. A committed key here would let a pull request
 * suppress a review step for everyone, which is a different thing from a user
 * opting out on their own machine — so the refusal names the state command
 * rather than reporting an unknown key.
 */
const STATE_ONLY_KEYS = {
  skip_eng_review: 'it suppresses the review step before shipping, so it is a per-project choice rather than a committed one',
};

/** Key prefixes that are rejected outright rather than being unknown keys. */
const FORBIDDEN_NAMESPACES = {
  gates: 'There are no configurable gates; the ship check is not a preference',
  paths: 'a configurable workflow path would move writes out of the paths the guards key off',
};

/** Scalar keys with a fixed name. `enum` constrains a string key. */
const SCALAR_KEYS = {
  tdd: { type: 'boolean' },
  'autobuild.mode': { type: 'string', enum: ['MINIMAL', 'FULL', 'LEAN'] },
  'budget.cap': { type: 'integer' },
  'budget.warn': { type: 'integer' },
  'budget.block': { type: 'integer' },
  'buildVerify.timeoutMs': { type: 'integer' },
  'projectContext.maxBytes': { type: 'integer' },
  'workflow.telemetry': { type: 'string', enum: ['off', 'community', 'anonymous'] },
  'workflow.proactive': { type: 'boolean' },
};

/**
 * Machine-wide keys, legal only in ~/.meowkit/config.yaml: they tune a watcher
 * and a queue every project on the machine shares, so a committed project file
 * must not change them. Kept out of SCALAR_KEYS so no project stub offers them.
 */
const USER_ONLY_KEYS = {
  'host.enabled': { type: 'boolean' },
  'host.auto_clean': { type: 'boolean' },
  'host.max_heavy': { type: 'integer' },
};

/** True for a key only the user config may set. */
const isUserOnlyKey = (key) => key.split('.')[0] === 'host';

/**
 * Observer toggle names, kebab-case, taken from the registry. The registry is
 * required here rather than at module load because the registry reader asks this
 * module for the toggle rules, and a top-level require either way would leave
 * one of the two holding a half-initialised copy of the other.
 */
function observerNames(root) {
  // eslint-disable-next-line global-require
  const { loadRegistry } = require('./handler-registry.cjs');
  const names = new Set();
  try {
    for (const entry of loadRegistry(root)) names.add(entry.toggleKey);
  } catch {
    // No registry means nothing is registered, so no `hooks.<name>` key can be
    // legal. An empty list says exactly that; throwing would turn a project
    // mid-install into a crash in every observer that reads a setting.
    return [];
  }
  return [...names].sort();
}

/**
 * Per-runtime model sections. A child key is a tier or an agent name, so it is
 * not a fixed list: any key-shaped child holding a string is legal, and what
 * the value means is decided at projection time. Grok and Pi have no model
 * field; their sections exist so a key there is reported, not refused.
 * `codexEfforts` and `ompEfforts` are reserved for a later effort family.
 */
const MODEL_SECTIONS = [
  'claudeCodeModels',
  'codexModels',
  'cursorModels',
  'ompModels',
  'antigravityModels',
  'grokModels',
  'piModels',
];
const MODEL_CHILD = /^[A-Za-z][A-Za-z0-9_-]*$/;

/** `{ type: 'string' }` for `<model section>.<child>`, else undefined. */
function modelSectionSpec(key) {
  const dot = key.indexOf('.');
  if (dot < 0) return undefined;
  const section = key.slice(0, dot);
  const child = key.slice(dot + 1);
  return MODEL_SECTIONS.includes(section) && MODEL_CHILD.test(child) ? { type: 'string' } : undefined;
}

/** The spec of `key` among `keys` (from knownKeys), or as a model-section child. */
function specFor(keys, key) {
  return Object.hasOwn(keys, key) ? keys[key] : modelSectionSpec(key);
}

/** Every legal key: scalar keys, user-only keys, one toggle per observer. */
function knownKeys(root) {
  const keys = { ...SCALAR_KEYS, ...USER_ONLY_KEYS };
  for (const name of observerNames(root)) keys[`hooks.${name}`] = { type: 'boolean' };
  return keys;
}

module.exports = {
  PROTECTED_HOOKS,
  STATE_ONLY_KEYS,
  PROTECTED_REASON,
  FORBIDDEN_NAMESPACES,
  SCALAR_KEYS,
  USER_ONLY_KEYS,
  isUserOnlyKey,
  observerNames,
  knownKeys,
  MODEL_SECTIONS,
  specFor,
};
