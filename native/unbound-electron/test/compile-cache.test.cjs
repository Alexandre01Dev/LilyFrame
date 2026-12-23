'use strict';
// session.setCompileCache (lib/electron/compile-cache.cjs): what is asked of FrogLight for each page, and what a load
// takes up of the one before.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { CompileCache, mayKeep } = require('../lib/electron/compile-cache.cjs');
const { built, appReport, probe } = require('./helpers.cjs');

const option = (args) => {
  assert.equal(args[0], '--keep-compiled');
  assert.equal(args.length, 2);
  return JSON.parse(args[1]);
};

test('nothing is asked for until it is set, nor once it is off, nor for a session in memory', () => {
  const cache = new CompileCache(() => '/profile/compiled');
  assert.deepEqual(cache.args('https://example.com/', false), []);
  cache.set({ folder: '/elsewhere' });
  assert.equal(cache.args('https://example.com/', false).length, 2);
  cache.set(null);
  assert.deepEqual(cache.args('https://example.com/', false), []);
  const memory = new CompileCache(() => null);
  memory.set({ folder: '/elsewhere' });
  assert.deepEqual(memory.args('https://example.com/', false), []);
});

test('a page has one name, whatever its fragment, which does not say its address', () => {
  const cache = new CompileCache(() => '/profile/compiled');
  cache.set({ maxBytes: 1000 });
  const a = option(cache.args('https://example.com/a?b=1#one', false));
  assert.deepEqual({ ...a, name: '' }, { folder: path.join('/profile/compiled/pages'), max: 1000, name: '', again: false });
  assert.match(a.name, /^[0-9a-f]{40}$/);
  assert.deepEqual(option(cache.args('https://example.com/a?b=1#two', true)), { ...a, again: true });
  assert.notEqual(option(cache.args('https://example.com/a?b=2', false)).name, a.name);
  // Its first picture, only when it is asked for.
  cache.set({ maxBytes: 1000, pictures: true });
  assert.deepEqual(option(cache.args('https://example.com/a?b=1', false)), { ...a, pictures: true });
  assert.deepEqual(cache.args('app://example/a', false), []);
  assert.throws(() => cache.set({ folder: 'compiled' }), TypeError);
  assert.throws(() => cache.set({ maxBytes: -1 }), TypeError);
  assert.deepEqual(cache.args('https://example.com/', false), [], 'refused: off');
});

test('a page not to be stored is not kept', () => {
  assert.equal(mayKeep({}), true);
  assert.equal(mayKeep({ 'cache-control': 'private, max-age=0, must-revalidate' }), true);
  assert.equal(mayKeep({ 'cache-control': 'private, no-cache, no-store' }), false);
  assert.equal(mayKeep({ 'Cache-Control': 'No-Store' }), false);
});

test('clearing removes the kept pages and nothing else', async () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-compiled-'));
  try {
    const cache = new CompileCache(() => folder);
    await cache.clear();
    const pages = path.join(folder, 'pages');
    fs.mkdirSync(pages);
    for (const name of ['00ff00ff00ff00ff.lfk', '00ff00ff00ff00ff.lfk.12-0a0b0c0d-1.tmp', 'other.txt']) fs.writeFileSync(path.join(pages, name), 'x');
    await cache.clear();
    assert.deepEqual(fs.readdirSync(pages), ['other.txt']);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test('a session has it', () => {
  const said = probe(`const { session } = require('electron');
    const one = session.fromPartition('persist:kept');
    one.setCompileCache({});
    const memory = session.fromPartition('memory');
    memory.setCompileCache({});
    await one.clearCompileCache();
    return { one: one._compiled.args('https://example.com/', false).length, memory: memory._compiled.args('https://example.com/', false).length, default: session.defaultSession._compiled.args('https://example.com/', false).length };`);
  assert.deepEqual(said, { one: 2, memory: 0, default: 0 });
});

test('a page loaded again takes up what its last compilation left, but for a forced reload', { skip: !built && 'FrogLight is not built' }, async () => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-compiled-'));
  try {
    const r = await appReport('compile-cache', 'compile-cache', { COMPILE_CACHE_PROFILE: profile });
    const of = ({ from, reused, total }) => [from, reused === total ? 'whole' : reused > 0 ? 'some' : 'none'];
    const [off, first, reload, forced, again, rule, text, cut] = r.loads;
    assert.equal(off, null, 'off: nothing is said');
    assert.equal(r.filesOff, 0, 'off: nothing is written');
    assert.deepEqual(of(first), ['all', 'none']);
    assert.deepEqual(of(reload), ['cache', 'whole']);
    assert.deepEqual(of(forced), ['all', 'none']);
    assert.deepEqual(of(again), ['cache', 'whole']);
    assert.equal(rule.from, 'partial', 'a rule added');
    assert.ok(rule.reused > 0 && rule.reused < rule.total, JSON.stringify(rule));
    assert.deepEqual(of(text), ['cache', 'whole'], 'a text changed');
    assert.deepEqual(of(cut), ['all', 'none'], 'a file cut short');
    assert.ok(first.total > 5 && first.ms > 0);
    assert.equal(r.styles.length, 7);
    assert.deepEqual(r.styles, ['rgb(0, 0, 200)', 'rgb(0, 0, 200)', 'rgb(0, 0, 200)', 'rgb(0, 0, 200)', 'rgb(200, 0, 0)', 'rgb(200, 0, 0)', 'rgb(200, 0, 0)']);
    assert.equal(r.scripts, 8, 'the scripts run on every load');
    assert.equal(r.noStore, null, 'no-store: nothing kept');
    assert.deepEqual(r.restFiles, ['off', 'on', 'off', 'off', 'off'], 'its pictures put in a file at rest: only once the session keeps answers; not of a no-store page, a session in memory, nor one told not to');
    // (Windows has no such rights: its folder's own are private_dir.rs's, tested there.)
    if (process.platform !== 'win32') assert.deepEqual([r.modes.folder, r.modes.files], ['700', ['600']]);
    assert.deepEqual(r.left, []);
  } finally {
    fs.rmSync(profile, { recursive: true, force: true });
  }
});
