'use strict';
// An unbound run's settings (tools/scalpel-run-settings.cjs): settings made sound from what a file holds, a setting set
// and stepped, what they pass (FrogLight's arguments for every window, the main process's variables), said in one line,
// the more arguments read as UNBOUND_ELECTRON_FROGLIGHT_ARGS reads them, FrogLight's refusal found in a run's log. Then,
// when FrogLight is built, every option of every window setting given to the real FrogLight: each one it accepts.
const test = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const settings = require('../tools/scalpel-run-settings.cjs');
const { froglightPath } = require('../lib/froglight.cjs');

const ids = () => settings.SETTINGS.map((s) => s.id);

test('the settings: each in a group, its default first, its options its own, what each passes said', () => {
  assert.deepEqual(settings.GROUPS.map((g) => g.id), ['windows', 'main']);
  assert.equal(new Set(ids()).size, ids().length);
  for (const s of settings.SETTINGS) {
    assert.ok(settings.GROUPS.some((g) => g.id === s.group), s.id);
    assert.equal(s.options[0].value, 'default', s.id);
    assert.equal(new Set(s.options.map((o) => o.value)).size, s.options.length, s.id);
    assert.ok(s.options.every((o) => typeof (o.name || o.label) === 'string'), s.id);
    assert.ok(s.flag || s.variable, `${s.id}: what it passes is said`);
    assert.ok((s.group === 'windows') === Boolean(s.args), `${s.id}: FrogLight's arguments for the windows' settings only`);
    assert.ok(s.about.length > 20, s.id);
  }
  // (The ones asked for: the network, the trackpad's pinch, Ctrl and the wheel; the page's zoom.)
  for (const id of ['net', 'pinchZoom', 'wheelZoom', 'pageZoom', 'zoom']) assert.ok(ids().includes(id), id);
});

test("settings made sound: known ids and values only, a default left out, the more arguments a string cut to its length", () => {
  assert.deepEqual(settings.normalize(null), { values: {}, extra: '' });
  assert.deepEqual(settings.normalize('nonsense'), { values: {}, extra: '' });
  assert.deepEqual(
    settings.normalize({ values: { net: 'off', zoom: '125', bogus: 'on', pinchZoom: 'sideways', wheel: 'default' }, extra: 5 }),
    { values: { net: 'off', zoom: '125' }, extra: '' },
  );
  assert.equal(settings.normalize({ extra: 'x'.repeat(1000) }).extra.length, settings.EXTRA_MAX);
  assert.equal(settings.valueOf(null, 'net'), 'default');
  assert.equal(settings.valueOf({ values: { net: 'site' } }, 'net'), 'site');
});

test('a setting set, and stepped through its options both ways, round', () => {
  const empty = settings.normalize(null);
  let s = settings.withValue(empty, 'net', 'site');
  assert.deepEqual(s.values, { net: 'site' });
  assert.equal(settings.withValue(s, 'net', 'everywhere'), s, 'an unknown value: unchanged');
  assert.equal(settings.withValue(s, 'nope', 'on'), s, 'an unknown setting: unchanged');
  assert.deepEqual(settings.withValue(s, 'net', 'default').values, {}, 'its default: left out');
  // (net: default, the web, its files, none; then round.)
  const walk = (from, step, n) => Array.from({ length: n }, () => (from = settings.stepped(from, 'net', step))).map((x) => settings.valueOf(x, 'net'));
  assert.deepEqual(walk(empty, 1, 5), ['*', 'site', 'off', 'default', '*']);
  assert.deepEqual(walk(empty, -1, 2), ['off', 'site']);
  assert.equal(settings.stepped(empty, 'nope', 1), empty);
});

test("what they pass: FrogLight's arguments in the settings' order, then the more ones; the variables, an empty one set", () => {
  assert.deepEqual(settings.runOf(settings.normalize(null)), { args: [], env: {}, problem: null });
  const s = { values: { locale: 'fr-FR', zoom: '125', net: '*', appearance: 'dark', clipboard: 'read-write', jsFlags: 'v8', threads: 'threads', output: 'quiet' }, extra: '--states off' };
  const run = settings.runOf(s);
  assert.deepEqual(run.args, ['--net', '*', '--zoom', '125', '--color-scheme', 'dark', '--grant', 'clipboard-read,clipboard-write', '--states', 'off']);
  assert.deepEqual(run.env, { UNBOUND_ELECTRON_DARK: '1', UNBOUND_ELECTRON_JS_FLAGS: '', UNBOUND_ELECTRON_UTILITY_THREADS: '1', UNBOUND_ELECTRON_LOCALE: 'fr-FR', UNBOUND_ELECTRON_QUIET: '1' });
  assert.equal(run.problem, null);
  assert.equal(
    settings.describe(run),
    "--net * --zoom 125 --color-scheme dark --grant clipboard-read,clipboard-write --states off UNBOUND_ELECTRON_DARK=1 UNBOUND_ELECTRON_JS_FLAGS='' UNBOUND_ELECTRON_UTILITY_THREADS=1 UNBOUND_ELECTRON_LOCALE=fr-FR UNBOUND_ELECTRON_QUIET=1",
  );
  assert.deepEqual(settings.runOf({ values: { appearance: 'light', clipboard: 'write' } }), { args: ['--color-scheme', 'light', '--grant', 'clipboard-write'], env: { UNBOUND_ELECTRON_DARK: '0' }, problem: null });
  // (One with a space in it, quoted; more arguments that do not read: nothing of theirs, and why.)
  assert.equal(settings.describe(settings.runOf({ extra: '["--title", "My app"]' })), '--title "My app"');
  assert.deepEqual(settings.runOf({ values: { zoom: '90' }, extra: '[1, 2]' }), { args: ['--zoom', '90'], env: {}, problem: 'not a JSON array of strings' });
});

test('the more arguments, as UNBOUND_ELECTRON_FROGLIGHT_ARGS reads them: on spaces, or a JSON array of strings', () => {
  assert.deepEqual(settings.extraArgs('  --states off   --trim off '), { args: ['--states', 'off', '--trim', 'off'] });
  assert.deepEqual(settings.extraArgs(''), { args: [] });
  assert.deepEqual(settings.extraArgs(undefined), { args: [] });
  assert.deepEqual(settings.extraArgs(' ["--title", "My app"]'), { args: ['--title', 'My app'] });
  assert.deepEqual(settings.extraArgs('[--states'), { args: [], problem: 'not a JSON array of strings' });
  assert.deepEqual(settings.extraArgs('["--zoom", 125]'), { args: [], problem: 'not a JSON array of strings' });
});

test("FrogLight's refusal found in a run's log: what it said before the usage of its options; its other usage is none", () => {
  const usage = 'usage: froglight <page.lfb> [--size WxH] [--scroll y] [--capture shot.bmp] [--memory] … (see docs/froglight.md)';
  assert.equal(settings.refusal(['window 1 opening', 'froglight: --wheel chromium|instant|<px>|<pct>%', usage]), '--wheel chromium|instant|<px>|<pct>%');
  assert.equal(settings.refusal(['[window 1] froglight: --renderer gles: opengl, vulkan, metal, d3d11 or d3d12', `[window 1] ${usage}`]), '--renderer gles: opengl, vulkan, metal, d3d11 or d3d12');
  assert.equal(settings.refusal([usage]), 'its arguments');
  assert.equal(settings.refusal(['froglight: folder access user', 'usage: froglight <page.lfb> [options]; make a bundle with: LilyFrameDesktop --site <folder> --bundle page.lfb']), null);
  assert.equal(settings.refusal(['all is well']), null);
});

// ---- the real FrogLight ----

const froglight = froglightPath();

/** What FrogLight answers to `args` alone: it reads them all before it needs a page, then says it has none (64). */
function answer(args) {
  const r = spawnSync(froglight, args, { encoding: 'utf8', timeout: 20000 });
  return { code: r.status, lines: `${r.stdout}\n${r.stderr}`.split('\n').filter(Boolean) };
}

test("every option of every window setting: one the real FrogLight accepts; a bad one, refused and found", { skip: froglight ? false : 'FrogLight not built' }, () => {
  const windows = settings.SETTINGS.filter((s) => s.args);
  const most = Math.max(...windows.map((s) => s.options.length));
  // (Run k: every window setting at its k-th option, the ones with fewer at their last: all of them, in a few runs.)
  for (let k = 1; k < most; k++) {
    const values = Object.fromEntries(windows.map((s) => [s.id, s.options[Math.min(k, s.options.length - 1)].value]));
    const { args } = settings.runOf({ values });
    const { code, lines } = answer(args);
    assert.equal(settings.refusal(lines), null, `${args.join(' ')}\n${lines.join('\n')}`);
    assert.equal(code, 64, lines.join('\n'));
    assert.ok(lines.some((l) => /make a bundle with/.test(l)), `read to the end, no page: ${lines.join('\n')}`);
  }
  const refused = answer(['--zoom', '125', '--wheel', 'sideways']);
  assert.equal(refused.code, 64);
  assert.match(settings.refusal(refused.lines), /^--wheel chromium\|instant/);
});
