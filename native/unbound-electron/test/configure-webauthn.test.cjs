'use strict';
// Electron's app.configureWebAuthn (macOS). Claude's desktop app calls it once the app is ready, and got
// "u.app.configureWebAuthn is not a function" while unbound had none.
const test = require('node:test');
const assert = require('node:assert/strict');
const { app } = require('../lib/electron/app.cjs');

test('app.configureWebAuthn is there on macOS only, as Electron’s is', () => {
  assert.equal(typeof app.configureWebAuthn, process.platform === 'darwin' ? 'function' : 'undefined');
});

test('configureWebAuthn takes Electron’s options, keeps them, and refuses a wrong one', { skip: process.platform !== 'darwin' }, () => {
  assert.equal(app.configureWebAuthn({ touchID: { keychainAccessGroup: 'TEAM.com.example.app.webauthn', promptReason: 'sign in to $1' } }), undefined);
  assert.deepEqual(app._webAuthn, { touchID: { keychainAccessGroup: 'TEAM.com.example.app.webauthn', promptReason: 'sign in to $1' }, platformPasskeys: false });
  app.configureWebAuthn({ platformPasskeys: true });
  assert.equal(app._webAuthn.touchID.keychainAccessGroup, 'TEAM.com.example.app.webauthn', 'a call without touchID leaves it');
  app.configureWebAuthn({ platformPasskeys: null });
  assert.equal(app._webAuthn.platformPasskeys, true, 'null leaves the previous setting unchanged');
  app.configureWebAuthn({ touchID: { keychainAccessGroup: 'G' } });
  assert.equal(app._webAuthn.touchID.promptReason, 'verify your identity on $1', 'Electron’s default reason');
  for (const bad of [undefined, null, 'x', { touchID: {} }, { touchID: { keychainAccessGroup: 3 } }, { touchID: { keychainAccessGroup: 'G', promptReason: 1 } }]) {
    assert.throws(() => app.configureWebAuthn(bad), TypeError, JSON.stringify(bad));
  }
});
