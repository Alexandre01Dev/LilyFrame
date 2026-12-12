'use strict';
// app's methods work detached from it, as Electron's native bindings do (Discord's bootstrap calls whenReady so).
const test = require('node:test');
const assert = require('node:assert');
const { app } = require('../lib/electron/app.cjs');

test('app methods called detached from app', async () => {
  const { whenReady, isReady, getName } = app;
  assert.strictEqual(typeof getName(), 'string');
  assert.strictEqual(typeof isReady(), 'boolean');
  const ready = whenReady();
  assert.ok(ready instanceof Promise);
  app._emitReady();
  await ready;
  assert.strictEqual(isReady(), true);
});

test('a method replaced on app stays replaced', () => {
  const before = app.getVersion;
  app.getVersion = () => '9.9.9';
  assert.strictEqual(app.getVersion(), '9.9.9');
  app.getVersion = before;
});
