'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { configureNodeMalloc, restoreNodeEnv } = require('../lib/malloc.cjs');
const { windowEnv } = require('../lib/froglight.cjs');

const window = (base, platform = 'darwin') => windowEnv(base, { token: 't' }, platform);

test('malloc: main and utility start efficiently, then expose only the original environment', () => {
  const original = Object.freeze({ PATH: '/bin' });
  const main = { ...original };
  assert.equal(configureNodeMalloc(main, main, 'darwin'), true);
  assert.equal(main.MallocSpaceEfficient, '1');
  restoreNodeEnv(main, 'darwin');
  assert.deepEqual(main, original);
  const utility = { ...main };
  assert.equal(configureNodeMalloc(utility, main, 'darwin'), true);
  assert.equal(utility.MallocSpaceEfficient, '1');
  assert.deepEqual(main, original);
  restoreNodeEnv(utility, 'darwin');
  assert.deepEqual(utility, original, 'terminal and tool children see no injected settings');
  const renderer = window(main);
  assert.equal(renderer.MallocSpaceEfficient, '1');
  assert.equal(renderer.UNBOUND_ELECTRON_MALLOC_SET, undefined);
  assert.deepEqual(main, original);
});

test('malloc: never replace or strip an explicit setting', () => {
  for (const value of ['0', '1', '']) {
    const base = { MallocSpaceEfficient: value };
    const child = { ...base };
    assert.equal(configureNodeMalloc(child, {}, 'darwin'), false);
    restoreNodeEnv(child, 'darwin');
    assert.deepEqual(child, base);
    assert.equal(window(base).MallocSpaceEfficient, value);
    assert.equal(window({ ...base, UNBOUND_ELECTRON_MALLOC_DEFAULT: '1' }).MallocSpaceEfficient, value);
    const custom = {};
    assert.equal(configureNodeMalloc(custom, base, 'darwin'), false);
    assert.deepEqual(custom, {}, 'a custom utility environment stays independent');
  }
});

test('malloc: runtime opt-out also prevents the window from restarting itself', () => {
  const base = { UNBOUND_ELECTRON_MALLOC_DEFAULT: '1' };
  assert.equal(configureNodeMalloc({}, base, 'darwin'), false);
  assert.equal(configureNodeMalloc({ ...base }, {}, 'darwin'), false);
  const renderer = window(base);
  assert.equal(renderer.MallocSpaceEfficient, undefined);
  assert.equal(renderer.FROGLIGHT_MALLOC_DEFAULT, '1');
  assert.equal(window({ UNBOUND_ELECTRON_MALLOC_DEFAULT: '0' }).MallocSpaceEfficient, '1');
});

test('malloc: FrogLight opt-out follows its presence check and applies only to windows', () => {
  for (const value of ['0', '1', '']) {
    const base = { FROGLIGHT_MALLOC_DEFAULT: value };
    const renderer = window(base);
    assert.equal(renderer.MallocSpaceEfficient, undefined);
    assert.equal(renderer.FROGLIGHT_MALLOC_DEFAULT, value);
    assert.equal(configureNodeMalloc({ ...base }, base, 'darwin'), true);
  }
});

test('malloc: other platforms keep their own allocator', () => {
  for (const platform of ['linux', 'win32']) {
    const env = {};
    assert.equal(configureNodeMalloc(env, env, platform), false);
    assert.deepEqual(env, {});
    assert.equal(window(env, platform).MallocSpaceEfficient, undefined);
    assert.equal(window({ UNBOUND_ELECTRON_MALLOC_DEFAULT: '1' }, platform).FROGLIGHT_MALLOC_DEFAULT, undefined);
  }
});
