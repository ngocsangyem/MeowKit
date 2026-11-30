'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const net = require('node:net');
const { findAvailablePort } = require('../.claude/skills/markdown-reader/scripts/lib/port-finder.cjs');

test('custom ports above the default range are searched and invalid ports fail', async (t) => {
  await assert.rejects(findAvailablePort(65536), /Port must be/);
  await assert.rejects(findAvailablePort(NaN), /Port must be/);
  const canBind = await new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.once('error', (error) => error.code === 'EPERM' || error.code === 'EACCES' ? resolve(false) : reject(error));
    probe.listen(0, '127.0.0.1', () => probe.close(() => resolve(true)));
  });
  if (!canBind) return t.skip('sandbox does not allow localhost binds');
  const port = await findAvailablePort(40000);
  assert.ok(port >= 40000 && port <= 40044);
});
