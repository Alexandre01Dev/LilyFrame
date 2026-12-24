'use strict';
// scalpel's FrogLight labels and its experimental unbound option (tools/scalpel-unbound.cjs, tools/scalpel-ui.cjs):
// FrogLight said as what it runs (native, or unbound-electron's) and whether it is on the JS bridge; asar archives read
// and unpacked in plain JS, refusing what would step out of their folder; a bundle probed; a run's environment; the
// model's flow, from the confirmation to the comparison and the run stopped; the run's settings, chosen, passed, kept.
// Then, when FrogLight, the engine and the JS bridge are built (macOS): a fake Electron app's code started for real on
// unbound-electron and stopped, its settings reaching its window, FrogLight refusing one found, and the LilyFrame
// window driving the whole option on a fake Electron app that is running, a setting chosen.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const scalpel = require('../tools/scalpel.cjs');
const ui = require('../tools/scalpel-ui.cjs');
const unbound = require('../tools/scalpel-unbound.cjs');
const { noLinks } = require('./helpers.cjs');

const ROOT = path.join(__dirname, '..');
const MB = 1048576;
const AT = new Date(2026, 10, 30, 14, 5, 9).getTime();
const tmp = (what) => fs.mkdtempSync(path.join(os.tmpdir(), `scalpel-${what}-`));
// The runs these tests start (and the processes they spawn, which inherit it) keep their logs in a folder of their
// own. scalpel keeps only the newest runs of its logs folder (KEPT_LOGS): in the user's, the tests' runs pushed out the
// user's own, such as the Claude run they were about to report.
const TEST_LOGS = tmp('logs');
process.env.SCALPEL_LOGS = TEST_LOGS;
test.after(() => fs.rmSync(TEST_LOGS, { recursive: true, force: true }));

test("the tests' runs keep their logs apart from the user's", () => {
  assert.equal(unbound.logsBase(), TEST_LOGS);
  assert.notEqual(unbound.logsBase(), path.join(os.tmpdir(), 'scalpel-logs'));
});

/** An asar archive written as Electron's tooling writes one: `tree` names → text, { text, executable }, { link }, { unpacked } or a folder. */
function writeAsar(file, tree) {
  const chunks = [];
  let offset = 0;
  const walk = (node) => {
    const files = {};
    for (const [name, v] of Object.entries(node)) {
      if (typeof v === 'string' || typeof v.text === 'string') {
        const bytes = Buffer.from(typeof v === 'string' ? v : v.text);
        files[name] = { size: bytes.length, offset: String(offset), ...(v.executable ? { executable: true } : {}) };
        chunks.push(bytes);
        offset += bytes.length;
      } else if (typeof v.link === 'string') files[name] = { link: v.link };
      else if (typeof v.unpacked === 'string') {
        files[name] = { size: Buffer.byteLength(v.unpacked), unpacked: true };
      } else files[name] = walk(v);
    }
    return { files };
  };
  const json = Buffer.from(JSON.stringify(walk(tree)));
  const padded = Math.ceil(json.length / 4) * 4;
  const header = Buffer.alloc(8 + padded);
  header.writeUInt32LE(4 + padded, 0);
  header.writeUInt32LE(json.length, 4);
  json.copy(header, 8);
  const size = Buffer.alloc(8);
  size.writeUInt32LE(4, 0);
  size.writeUInt32LE(header.length, 4);
  fs.writeFileSync(file, Buffer.concat([size, header, ...chunks]));
}

/** A fake .app bundle: Electron's framework folder (empty), and its code as an archive or a folder. */
function fakeBundle(dir, { name = 'Fake', asar = null, folder = null } = {}) {
  const bundle = path.join(dir, `${name}.app`);
  fs.mkdirSync(path.join(bundle, 'Contents', 'Frameworks', 'Electron Framework.framework'), { recursive: true });
  const resources = path.join(bundle, 'Contents', 'Resources');
  fs.mkdirSync(resources, { recursive: true });
  fs.writeFileSync(path.join(resources, 'icon.icns'), 'an icon');
  if (asar) writeAsar(path.join(resources, 'app.asar'), asar);
  if (folder) fs.cpSync(folder, path.join(resources, 'app'), { recursive: true });
  return bundle;
}

/** A tree's sample: one main process holding `mb` MB. */
function sampleOf(pid, mb = 40) {
  const main = { name: 'node', pid, footprint: mb * MB, categories: [{ category: 'App-Specific Tag 16', dirty: mb * MB, clean: 0, reclaimable: 0, regions: 1 }] };
  return scalpel.dissect([{ pid, role: 'main', label: 'node' }], new Map([[pid, main]]), []);
}

function run(state, ...inputs) {
  const asked = [];
  for (const input of inputs) {
    state = ui.update(state, input);
    asked.push(...state.effects);
    state = { ...state, effects: [] };
  }
  return { state, asked };
}

const SLACK = { pid: 500, kind: 'electron', name: 'Slack 500', label: '', processes: 3, rss: 400 * MB, native: null, bundle: '/Applications/Slack.app', froglights: [], jsBridge: null };
const TREES = [
  { pid: 100, kind: 'unbound-electron', name: 'unbound-electron 100', label: 'examples/hello', processes: 2, rss: 300 * MB, native: null, bundle: null, froglights: [101], jsBridge: true },
  { pid: 300, kind: 'froglight', name: 'FrogLight 300', label: 's/web · app.html', processes: 1, rss: 80 * MB, native: true, bundle: null, froglights: [300], jsBridge: false },
  SLACK,
  { pid: 600, kind: 'chromium', name: 'Brave Browser 600', label: '', processes: 2, rss: 500 * MB, native: null, bundle: '/Applications/Brave Browser.app', froglights: [], jsBridge: null },
];
const PROBE = { kind: 'asar', path: '/Applications/Slack.app/Contents/Resources/app.asar', resources: '/Applications/Slack.app/Contents/Resources', files: 1234, bytes: 96 * MB, free: 4000 * MB, problem: null };
const names = (state) => state.screens.map((s) => s.name);

test('FrogLight said as what it runs: native, or unbound-electron (FrogLight); on the JS bridge or not; an app carries its bundle', () => {
  const table = [
    '  200     1  5000 /opt/node /x/bin/unbound-electron.js /apps/foo/myapp',
    '  201   200  3000 /x/froglight --site /a/b/site --page index.html --electron /tmp/e.sock --electron-window 1',
    '  300     1  8000 /x/froglight --site /s/web --page app.html',
    '  310     1  8000 /x/froglight --site /s/orphan --page index.html --electron /tmp/gone.sock --electron-window 2',
    '  500     1  7000 /Applications/Slack.app/Contents/MacOS/Slack',
    '  501   500  2000 /Applications/Slack.app/Contents/Frameworks/Slack Helper.app/Contents/MacOS/Slack Helper --type=gpu-process',
  ].join('\n');
  const found = ui.findTrees(table, 0, () => true);
  assert.deepEqual(
    found.map((t) => [t.kind, t.name, t.native, t.bundle, t.froglights]),
    [
      ['unbound-electron', 'unbound-electron 200', null, null, [201]],
      ['froglight', 'FrogLight 300', true, null, [300]],
      ['froglight', 'unbound-electron (FrogLight) 310', false, null, [310]],
      ['electron', 'Slack 500', null, '/Applications/Slack.app', []],
    ],
  );
  // (lsof's mapped files: 201 and 310 have the bridge, 300 has not.)
  const lsof = ['p201', 'ftxt', 'n/x/froglight', 'ftxt', 'n/x/bin/liblilyframe_jsbridge.dylib', 'p300', 'ftxt', 'n/x/froglight', 'n/usr/lib/dyld', 'p310', 'n/elsewhere/liblilyframe_jsbridge_v8.dylib', 'p320', 'n/x/not_lilyframe_jsbridge.dylib'].join('\n');
  assert.deepEqual([...ui.bridgeMapped(lsof)], [201, 310]);
  const trees = ui.withBridges(found, ui.bridgeMapped(lsof));
  assert.deepEqual(trees.map((t) => t.jsBridge), [true, false, true, null]);
  const items = ui.view(ui.initial({ trees })).trees.items;
  assert.deepEqual(
    items.map((i) => [i.kindLabel, i.tags, i.unbound]),
    [
      ['unbound-electron (FrogLight)', ['JS bridge'], false],
      ['FrogLight', ['native', 'without the JS bridge library'], false],
      ['unbound-electron (FrogLight)', ['JS bridge'], false],
      ['Electron', [], true],
    ],
  );
  assert.equal(ui.frogLightAs(trees[0]), 'unbound-electron (FrogLight) · JS bridge');
  assert.equal(ui.frogLightAs(trees[1]), 'FrogLight · native · without the JS bridge library');
  assert.equal(ui.frogLightAs(trees[3]), null);
  // (The terminal: the kind, then the tags; an app that the option can start says so.)
  const lines = ui.renderText(ui.view(ui.initial({ trees })), { cols: 140 });
  assert.ok(lines.some((l) => /FrogLight\s+300\s+1\s+7\.8 RSS\s+\[native, without the JS bridge library\] s\/web · app\.html$/.test(l)), lines.join('\n'));
  assert.ok(lines.some((l) => /Electron\s+500 .*Slack\s+\(x: unbound\)$/.test(l)), lines.join('\n'));
  // (In a tree, its FrogLight processes are said so too.)
  const sample = scalpel.dissect([{ pid: 201, role: 'window', label: 'froglight' }], new Map([[201, { name: 'froglight', pid: 201, footprint: MB, categories: [{ category: 'Malloc Small', dirty: MB, clean: 0, reclaimable: 0, regions: 1 }] }]]), []);
  let { state } = run(ui.initial({ trees, now: AT }), 'enter', { type: 'sample', slot: 'a', pid: 200, sample, at: AT }, '1');
  const view = ui.view(state).tree;
  assert.ok(view.rows.some((r) => r.label === '201 unbound-electron (FrogLight) · JS bridge'), view.rows.map((r) => r.label).join('\n'));
  assert.deepEqual([view.kindLabel, view.tags], ['unbound-electron (FrogLight)', ['JS bridge']]);
  ({ state } = run(state, 'down', 'i'));
  assert.equal(ui.view(state).process.label, 'unbound-electron (FrogLight) · JS bridge');
});

test('an asar archive unpacked: folders, files, the executable ones, links, the unpacked ones from beside it', { skip: noLinks }, () => {
  const dir = tmp('asar');
  try {
    const file = path.join(dir, 'app.asar');
    writeAsar(file, {
      'package.json': '{"name":"fake","main":"main.js"}',
      'main.js': 'console.log(1)',
      lib: { 'a.js': 'module.exports = 2', bin: { 'run.sh': { text: '#!/bin/sh\necho hi\n', executable: true } }, 'same.js': { link: 'lib/a.js' } },
      'native.node': { unpacked: 'not really a module' },
      empty: {},
    });
    fs.mkdirSync(`${file}.unpacked`);
    fs.writeFileSync(path.join(`${file}.unpacked`, 'native.node'), 'not really a module');
    const { header } = unbound.readAsar(file);
    assert.deepEqual(unbound.asarSize(header), { files: 5, bytes: 32 + 14 + 18 + 18 + 19 });
    const dest = path.join(dir, 'out');
    assert.deepEqual(unbound.extractAsar(file, dest), { files: 5, bytes: 101 });
    assert.equal(fs.readFileSync(path.join(dest, 'main.js'), 'utf8'), 'console.log(1)');
    assert.equal(fs.readFileSync(path.join(dest, 'lib', 'a.js'), 'utf8'), 'module.exports = 2');
    assert.equal(fs.statSync(path.join(dest, 'lib', 'bin', 'run.sh')).mode & 0o111, 0o111);
    assert.equal(fs.readlinkSync(path.join(dest, 'lib', 'same.js')), 'a.js');
    assert.equal(fs.readFileSync(path.join(dest, 'lib', 'same.js'), 'utf8'), 'module.exports = 2');
    assert.equal(fs.readFileSync(path.join(dest, 'native.node'), 'utf8'), 'not really a module');
    assert.ok(fs.statSync(path.join(dest, 'empty')).isDirectory());
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('an archive that would step out of its folder is refused; one cut short or not an archive says so', () => {
  const dir = tmp('asar-bad');
  try {
    const cases = [
      [{ '..': { 'x.js': '1' } }, /entry "\.\.": refused/],
      [{ 'a/b': '1' }, /entry "a\/b": refused/],
      [{ out: { link: '../../etc/passwd' } }, /points "\.\.\/\.\.\/etc\/passwd" out of its folder/],
      [{ abs: { link: '/etc/passwd' } }, /points "\/etc\/passwd" out of its folder/],
    ];
    for (const [i, [tree, error]] of cases.entries()) {
      const file = path.join(dir, `bad${i}.asar`);
      writeAsar(file, tree);
      assert.throws(() => unbound.extractAsar(file, path.join(dir, `out${i}`)), error);
    }
    assert.ok(!fs.existsSync(path.join(dir, 'etc')) && !fs.existsSync(path.join(os.tmpdir(), 'x.js')));
    const file = path.join(dir, 'short.asar');
    writeAsar(file, { 'big.js': 'x'.repeat(5000) });
    fs.truncateSync(file, fs.statSync(file).size - 100);
    assert.throws(() => unbound.extractAsar(file, path.join(dir, 'short')), /big\.js: the archive is cut short/);
    fs.writeFileSync(path.join(dir, 'text.asar'), 'not an archive at all');
    assert.throws(() => unbound.readAsar(path.join(dir, 'text.asar')), /is not an asar archive/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a bundle probed: its archive's size, or its folder; why it cannot start; a bundle without an app", () => {
  const dir = tmp('probe');
  try {
    const asar = fakeBundle(dir, { name: 'Packed', asar: { 'package.json': '{"main":"m.js"}', 'm.js': 'x' } });
    const p = unbound.probe(asar, { free: 4000 * MB });
    assert.deepEqual([p.kind, p.files, p.bytes, p.problem], ['asar', 2, 16, null]);
    assert.match(unbound.probe(asar, { free: 100 * MB }).problem, /unpacking it needs 0\.0 MB, and 100\.0 MB are free/);
    const nopkg = fakeBundle(dir, { name: 'NoPackage', asar: { 'm.js': 'x' } });
    assert.match(unbound.probe(nopkg).problem, /no package\.json at its top/);
    const folder = fakeBundle(dir, { name: 'Folder', folder: path.join(ROOT, 'examples', 'hello') });
    assert.deepEqual([unbound.probe(folder).kind, unbound.probe(folder).problem], ['folder', null]);
    assert.throws(() => unbound.probe(fakeBundle(dir, { name: 'Empty' })), /no app\.asar and no app folder in Contents\/Resources/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a run's environment: what belongs to the one starting it left out, the window's default bridge check off, its own set", () => {
  const base = { PATH: '/bin', HOME: '/Users/me', UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_MAIN: '/x.js', SCALPEL_WINDOW_TEST: '[]', UNBOUND_ELECTRON_HEAP_STATS: '/h', FROGLIGHT_STATS: '/h', UNBOUND_ELECTRON_BRIDGE_CHECK: '0', SCALPEL_BRIDGE_CHECK_DEFAULTED: '1' };
  const env = unbound.runEnv(base, { HOME: '/scratch/home', UNBOUND_ELECTRON_PACKAGED: '1', FROG_ENGINE: null });
  assert.deepEqual(env, { PATH: '/bin', HOME: '/scratch/home', UNBOUND_ELECTRON_PACKAGED: '1' });
  // (The run's windows write how they draw beside its isolates' heaps, not into the folder of the scalpel starting it.)
  assert.deepEqual(unbound.runEnv(base, { UNBOUND_ELECTRON_HEAP_STATS: '/run/heaps', FROGLIGHT_STATS: '/run/heaps' }).FROGLIGHT_STATS, '/run/heaps');
  // (A check turned off by the person stays off.)
  assert.equal(unbound.runEnv({ UNBOUND_ELECTRON_BRIDGE_CHECK: '0' }, {}).UNBOUND_ELECTRON_BRIDGE_CHECK, '0');
  // (Its settings: their variables set, an empty one too, the one starting it's quiet left out but theirs kept; their
  // FrogLight arguments after those already given, as a JSON array.)
  const settings = { args: ['--zoom', '125', '--grant', 'clipboard-read,clipboard-write'], env: { UNBOUND_ELECTRON_JS_FLAGS: '', UNBOUND_ELECTRON_QUIET: '1' } };
  assert.deepEqual(unbound.runEnv({ PATH: '/bin', UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden' }, {}, settings), {
    PATH: '/bin',
    UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden","--zoom","125","--grant","clipboard-read,clipboard-write"]',
    UNBOUND_ELECTRON_JS_FLAGS: '',
    UNBOUND_ELECTRON_QUIET: '1',
  });
  assert.equal(unbound.runEnv({ UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--title", "My app"]' }, {}, { args: ['--net', 'off'], env: {} }).UNBOUND_ELECTRON_FROGLIGHT_ARGS, '["--title","My app","--net","off"]');
  assert.deepEqual(unbound.runEnv({ UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden' }, {}, { args: [], env: { UNBOUND_ELECTRON_LOCALE: 'fr-FR' } }), { UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden', UNBOUND_ELECTRON_LOCALE: 'fr-FR' });
});

test("VS Code kept apart: a portable folder, its own user data (no updates, no telemetry), extensions and shared data; the options that point it there", () => {
  const dir = tmp('vscode-isolation');
  try {
    const kept = unbound.vscodeIsolation(dir);
    const root = path.join(dir, 'vscode');
    assert.deepEqual(kept.folders, { portable: path.join(root, 'portable'), userData: path.join(root, 'user-data'), extensions: path.join(root, 'extensions'), shared: path.join(root, 'shared') });
    for (const folder of Object.values(kept.folders)) assert.ok(fs.statSync(folder).isDirectory(), folder);
    assert.deepEqual(kept.env, { VSCODE_PORTABLE: kept.folders.portable });
    assert.deepEqual(kept.args, ['--user-data-dir', kept.folders.userData, '--extensions-dir', kept.folders.extensions, '--shared-data-dir', kept.folders.shared]);
    // (Every folder it is pointed at inside the one given: nothing of the user's VS Code, nothing in their home.)
    for (const value of [...Object.values(kept.env), ...kept.args.filter((a) => !a.startsWith('--'))]) assert.ok(value.startsWith(`${root}${path.sep}`), value);
    const settings = JSON.parse(fs.readFileSync(path.join(kept.folders.userData, 'User', 'settings.json'), 'utf8'));
    assert.deepEqual(settings, unbound.VSCODE_SETTINGS);
    assert.equal(settings['update.mode'], 'none');
    assert.equal(settings['telemetry.telemetryLevel'], 'off');
    assert.equal(settings['extensions.autoUpdate'], false);
    assert.equal(fs.readdirSync(kept.folders.extensions).length, 0, 'no extension in it');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("x on VS Code: offered like any Electron app, the confirmation says how it is kept apart, the run asked isolated", () => {
  const vsc = { pid: 700, kind: 'electron', vscode: true, name: 'Visual Studio Code 700', label: '', processes: 13, rss: 900 * MB, native: null, bundle: '/Applications/Visual Studio Code.app', froglights: [], jsBridge: null };
  const resources = '/Applications/Visual Studio Code.app/Contents/Resources';
  let { state, asked } = run(ui.initial({ trees: [vsc, SLACK], now: AT }));
  assert.ok(ui.view(state).keys.some(([k, what]) => k === 'x' && /experimental/.test(what)), 'x offered on it');
  ({ state, asked } = run(state, 'x'));
  assert.deepEqual(names(state), ['trees', 'unbound']);
  assert.deepEqual(asked, [{ kind: 'unbound-probe', pid: 700, bundle: vsc.bundle }]);
  ({ state } = run(state, { type: 'unbound-probe', pid: 700, probe: { kind: 'folder', path: `${resources}/app`, resources, files: null, bytes: 0, free: 4000 * MB, problem: null } }));
  const u = ui.view(state).unbound;
  assert.equal(u.ready, true);
  assert.match(u.steps[0], /the folder Contents\/Resources\/app, is started on unbound-electron from there/);
  assert.match(u.steps[1], /^It runs as a portable VS Code in a scratch folder: its own user data, extensions and shared data, no extension installed, no updates, no telemetry; Visual Studio Code's own data and ~\/\.vscode are neither read nor changed\.$/);
  ({ state, asked } = run(state, 'enter'));
  assert.deepEqual(asked.filter((e) => e.kind === 'unbound'), [{ kind: 'unbound', id: 1, pid: 700, bundle: vsc.bundle, vscode: true }]);
  assert.deepEqual(names(state), ['trees', 'tree', 'compare']);
  // (Another app's run is not.)
  ({ state, asked } = run(ui.initial({ trees: [vsc, SLACK], now: AT }), 'down', 'x', { type: 'unbound-probe', pid: 500, probe: PROBE }));
  assert.match(ui.view(state).unbound.steps[1], /scratch home folder: it starts signed out/);
  ({ asked } = run(state, 'enter'));
  assert.equal(asked.find((e) => e.kind === 'unbound').vscode, undefined);
});

test("a run's home folder is what a process there reads its own from, on each system", () => {
  assert.equal(unbound.homeBase('win32'), null);
  assert.equal(unbound.homeBase('darwin'), '/tmp');
  assert.equal(unbound.homeBase('linux'), '/tmp');
  assert.deepEqual(unbound.homeEnv('/tmp/h', 'darwin'), { HOME: '/tmp/h' });
  // (HOME alone: the app was in the user's own folders.)
  assert.deepEqual(unbound.homeEnv('D:\\t\\home', 'win32'), {
    HOME: 'D:\\t\\home', USERPROFILE: 'D:\\t\\home', HOMEDRIVE: 'D:', HOMEPATH: '\\t\\home', APPDATA: 'D:\\t\\home\\AppData\\Roaming', LOCALAPPDATA: 'D:\\t\\home\\AppData\\Local',
  });
  const dir = tmp('unbound-home');
  try {
    assert.deepEqual(unbound.makeHome(dir, null), { home: path.join(dir, 'home'), own: false });
    const seen = JSON.parse(execFileSync(process.execPath, ['-p', "JSON.stringify([os.homedir(), process.env.APPDATA || ''])"], { encoding: 'utf8', env: { ...process.env, APPDATA: '', ...unbound.homeEnv(path.join(dir, 'home')) } }));
    assert.equal(seen[0], path.join(dir, 'home'));
    assert.ok(process.platform !== 'win32' || seen[1].startsWith(dir), seen[1]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a run's home: under /tmp on macOS and Linux, short enough for a socket an app makes in its caches; <scratch>/home links to it", { skip: process.platform === 'win32' && 'a run on Windows has its home in its own folder' }, () => {
  const dir = tmp('unbound-home');
  let made = null;
  try {
    made = unbound.makeHome(dir, '/tmp');
    assert.equal(made.own, true);
    assert.equal(fs.realpathSync(path.join(dir, 'home')), fs.realpathSync(made.home));
    assert.equal(fs.statSync(made.home).mode & 0o777, 0o700, 'only its owner reads it');
    // (Bitwarden's IPC socket: sun_path holds 104 bytes on macOS, 108 on Linux. From the system's temporary folder,
    // /var/folders/xx/…/T/scalpel-unbound-XXXXXX/home/…, it was 113 and the app could not listen.)
    for (const where of [made.home, fs.realpathSync(made.home)]) {
      const socket = path.join(where, 'Library', 'Caches', 'com.bitwarden.desktop', 's.af');
      assert.ok(Buffer.byteLength(socket) < 104, `${socket} is ${Buffer.byteLength(socket)} bytes`);
    }
    // (No base, or one that cannot be written: <scratch>/home itself, nothing left behind.)
    const inside = tmp('unbound-home');
    try {
      assert.deepEqual(unbound.makeHome(inside, null), { home: path.join(inside, 'home'), own: false });
      assert.ok(fs.statSync(path.join(inside, 'home')).isDirectory());
    } finally {
      fs.rmSync(inside, { recursive: true, force: true });
    }
    const unwritable = tmp('unbound-home');
    try {
      assert.deepEqual(unbound.makeHome(unwritable, path.join(unwritable, 'nowhere')), { home: path.join(unwritable, 'home'), own: false });
      fs.rmSync(path.join(unwritable, 'home'), { recursive: true });
      // (A folder made, then its link refused: the folder goes too.)
      fs.writeFileSync(path.join(unwritable, 'home'), '');
      const before = new Set(fs.readdirSync('/tmp'));
      assert.throws(() => unbound.makeHome(unwritable, '/tmp'), /EEXIST/);
      assert.deepEqual(fs.readdirSync('/tmp').filter((n) => n.startsWith('scalpel-home-') && !before.has(n)), []);
    } finally {
      fs.rmSync(unwritable, { recursive: true, force: true });
    }
  } finally {
    if (made?.own) fs.rmSync(made.home, { recursive: true, force: true });
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('the option offered: Electron apps only, each other kind told why; the confirmation says it is not the best way', () => {
  let { state, asked } = run(ui.initial({ trees: TREES, now: AT }), 'x');
  assert.match(state.message, /unbound-electron 100 already runs on FrogLight/);
  assert.deepEqual(asked, []);
  ({ state } = run(state, 'end', 'x'));
  assert.match(state.message, /select one/, 'the pid line');
  ({ state } = run(state, 'home', 'down', 'down', 'down', 'x'));
  assert.match(state.message, /Brave Browser 600 is a Chromium app: its backend is native code, with no JavaScript main process/);
  ({ state } = run(state, 'up'));
  assert.ok(ui.view(state).keys.some(([k, what]) => k === 'x' && /experimental/.test(what)));
  ({ state, asked } = run(state, 'x'));
  assert.deepEqual(names(state), ['trees', 'unbound']);
  assert.deepEqual(asked, [{ kind: 'unbound-probe', pid: 500, bundle: '/Applications/Slack.app' }]);
  let u = ui.view(state).unbound;
  assert.match(u.title, /^Experimental: not the best way to optimize an application$/);
  assert.match(u.warning, /JavaScript backend still runs/);
  assert.match(u.warning, /only the interface is compiled/);
  assert.match(u.warning, /develop the backend in Froglet/);
  assert.equal(u.reading, true);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'Slack on unbound-electron']);
  ({ state, asked } = run(state, 'enter'));
  assert.match(state.message, /still reading Slack's bundle/);
  assert.deepEqual(asked, []);
  ({ state } = run(state, { type: 'unbound-probe', pid: 500, probe: PROBE }));
  u = ui.view(state).unbound;
  assert.equal(u.ready, true);
  assert.match(u.steps[0], /app\.asar \(1234 files, 96\.0 MB\), is unpacked to a scratch folder/);
  assert.match(u.steps[1], /scratch home folder: it starts signed out/);
  assert.match(u.steps[3], /stops the run and deletes its scratch folder/);
  // (The terminal's confirmation: the warning first, what it does, its limits, how to start.)
  const lines = ui.renderText(ui.view(state), { cols: 100 });
  assert.ok(lines.some((l) => /! Experimental: not the best way to optimize an application/.test(l)), lines.join('\n'));
  assert.ok(lines.some((l) => /Froglet/.test(l)) && lines.some((l) => /⏎ starts it, q cancels/.test(l)), lines.join('\n'));
  assert.ok(lines.every((l) => l.length <= 100));
  ({ state, asked } = run(state, 'q'));
  assert.deepEqual(names(state), ['trees']);
  assert.deepEqual(asked, []);
  // (A row's button, by index; a probe that failed, or a problem it found: no start.)
  ({ state } = run(state, { type: 'unbound', index: 2 }, { type: 'unbound-probe', pid: 500, probe: null, problem: 'no app.asar and no app folder' }));
  assert.equal(ui.view(state).unbound.problem, 'no app.asar and no app folder');
  ({ state, asked } = run(state, 'enter'));
  assert.match(state.message, /Slack cannot start: no app\.asar/);
  assert.deepEqual(asked, []);
  ({ state } = run(state, 'q', { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: { ...PROBE, problem: 'unpacking it needs 96.0 MB' } }, 'enter'));
  assert.match(state.message, /cannot start: unpacking it needs/);
  // (Not from the list of a comparison.)
  ({ state } = run(ui.initial({ trees: TREES, now: AT }), '3', { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(500), at: AT }, 'c', { type: 'trees', trees: TREES }));
  ({ state, asked } = run(state, 'x', { type: 'unbound', index: 0 }));
  assert.deepEqual([names(state), asked], [['trees', 'tree', 'trees'], []]);
});

test('a run: the app and its run side by side, its output, sampled as they go; it ends; leaving stops it, quitting too', () => {
  let { state, asked } = run(ui.initial({ trees: TREES, now: AT }), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }, 'enter');
  assert.deepEqual(names(state), ['trees', 'tree', 'compare']);
  assert.deepEqual(asked.slice(1), [{ kind: 'unbound', id: 1, pid: 500, bundle: '/Applications/Slack.app' }, { kind: 'sample', slot: 'a', pid: 500 }]);
  assert.equal(state.auto, true);
  let c = ui.view(state).compare;
  assert.deepEqual([c.loading, c.waiting, c.unbound.phase, c.unbound.state], [true, 'sampling Slack 500…', 'starting', 'starting…']);
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(500, 300), at: AT }, { type: 'unbound-log', id: 1, lines: ['unpacking Resources/app.asar: 1234 files'] }, { type: 'unbound-log', id: 7, lines: ['another run'] }));
  c = ui.view(state).compare;
  assert.equal(c.waiting, 'unpacking Slack and starting it on unbound-electron…');
  assert.deepEqual(c.unbound.log, ['unpacking Resources/app.asar: 1234 files']);
  assert.deepEqual(ui.view(state).crumbs, ['running trees', 'Slack 500', 'with Slack · unbound-electron']);
  ({ state, asked } = run(state, { type: 'unbound-started', id: 1, pid: 900, dir: '/tmp/scalpel-unbound-x' }));
  assert.deepEqual(asked, [{ kind: 'sample', slot: 'b', pid: 900 }]);
  assert.deepEqual([state.b.kind, state.b.name], ['unbound-electron', 'Slack · unbound-electron 900']);
  ({ state } = run(state, { type: 'sample', slot: 'b', pid: 900, sample: sampleOf(900, 120), at: AT }));
  c = ui.view(state).compare;
  assert.deepEqual([Boolean(c.loading), c.names, c.unbound.state, c.total.a, c.total.b], [false, ['Slack 500', 'Slack · unbound-electron 900'], 'running, pid 900', 300, 120]);
  assert.ok(ui.view(state).keys.some(([k, what]) => k === 'q' && /stop the run/.test(what)));
  // (Auto refresh samples both.)
  ({ asked } = run(state, { type: 'tick', now: AT + 5000 }));
  assert.deepEqual(asked.map((e) => [e.slot, e.pid]), [['a', 500], ['b', 900]]);
  // (The terminal: the run's lines above the comparison, the reminder in them.)
  const lines = ui.renderText(ui.view(state), { cols: 120 });
  assert.match(lines[2], /Slack on unbound-electron, experimental: running, pid 900/);
  assert.ok(lines.some((l) => /only the interface is compiled/.test(l)) && lines.some((l) => /│ unpacking/.test(l)), lines.join('\n'));
  // (It ends: its last sample kept, the app's own still sampled, alone.)
  ({ state } = run(state, { type: 'unbound-exit', id: 1, code: 1, signal: null }));
  assert.match(state.message, /Slack on unbound-electron ended, code 1: its log is below/);
  assert.deepEqual([ui.view(state).compare.unbound.state, state.b.gone, state.auto], ['ended, code 1', true, true]);
  ({ asked } = run(state, 'r'));
  assert.deepEqual(asked.map((e) => e.slot), ['a']);
  // (Leaving stops it, and says so; the app's tree below.)
  ({ state, asked } = run(state, 'q'));
  assert.deepEqual(asked, [{ kind: 'unbound-stop', id: 1 }]);
  assert.deepEqual([names(state), state.unbound, state.b, state.auto], [['trees', 'tree'], null, null, false]);
  assert.match(state.message, /Slack on unbound-electron stopped, its scratch folder deleted/);
  // (From the app's tree: kept as it is, sampled already; quitting stops the run first.)
  ({ state, asked } = run(state, 'x', { type: 'unbound-probe', pid: 500, probe: PROBE }, 'enter'));
  assert.deepEqual([names(state), state.a.sample !== null, state.unbound.id], [['trees', 'tree', 'compare'], true, 2]);
  assert.deepEqual(asked.slice(1), [{ kind: 'unbound', id: 2, pid: 500, bundle: '/Applications/Slack.app' }], 'its sample kept');
  ({ asked } = run(state, 'ctrl-c'));
  assert.deepEqual(asked, [{ kind: 'unbound-stop', id: 2 }, { kind: 'quit' }]);
  // (A breadcrumb back stops it too.)
  ({ asked } = run(state, { type: 'back', depth: 0 }));
  assert.deepEqual(asked, [{ kind: 'unbound-stop', id: 2 }]);
});

test("a run's log: thousands of lines kept, its last ones drawn, numbered; lines picked by number through new lines and old ones dropped, copied, all of them too", () => {
  let { state, asked } = run(ui.initial({ trees: TREES, now: AT }), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }, 'enter');
  const said = (from, n) => Array.from({ length: n }, (_, i) => `line ${from + i}`);
  const log = () => ui.view(state).compare.unbound;
  assert.ok(ui.LOG_LINES >= 5000 && ui.LOG_SHOWN >= 400, 'thousands kept, hundreds drawn');
  ({ state } = run(state, { type: 'unbound-log', id: 1, lines: said(0, 600) }, { type: 'unbound-log', id: 1, lines: said(600, 400) }));
  let u = log();
  assert.deepEqual([u.lines, u.written, u.log.length, u.from, u.log[0], u.log.at(-1), u.pick, u.picked], [1000, 1000, ui.LOG_SHOWN, 1000 - ui.LOG_SHOWN, `line ${1000 - ui.LOG_SHOWN}`, 'line 999', null, 0]);
  // (A click picks a line, a shift-click the range from it, either way; the picked lines copied, in order.)
  ({ state } = run(state, { type: 'log-pick', line: 990 }, { type: 'log-pick', line: 985, extend: true }));
  assert.deepEqual([log().pick, log().picked], [{ from: 985, to: 990 }, 6]);
  ({ state, asked } = run(state, { type: 'log-copy' }));
  assert.deepEqual(asked, [{ kind: 'copy', text: said(985, 6).join('\n') }]);
  assert.equal(state.message, 'copied 6 lines');
  // (What copying said is the log's note too, the window drawing it in the log's head, not above the page: a banner
  // there would push the button just clicked from under the pointer. New lines leave it; picking other lines ends it.)
  assert.equal(log().note, 'copied 6 lines');
  ({ state } = run(state, { type: 'unbound-log', id: 1, lines: ['x'] }));
  assert.deepEqual([state.message, log().note], ['copied 6 lines', 'copied 6 lines']);
  state = { ...state, unbound: { ...state.unbound, log: state.unbound.log.slice(0, -1) } };
  assert.deepEqual([run(state, { type: 'log-pick', line: 990 }).state.message, ui.view(run(state, { type: 'log-pick', line: 990 }).state).compare.unbound.note], [null, null]);
  // (Another message in its place: the note is not drawn any more, the message is, above the page.)
  assert.equal(ui.view({ ...state, message: 'something else' }).compare.unbound.note, null);
  // (New lines, the oldest dropped past LOG_LINES: the same lines stay picked, by their numbers, drawn or not.)
  ({ state } = run(state, { type: 'unbound-log', id: 1, lines: said(1000, ui.LOG_LINES - 20) }));
  u = log();
  assert.deepEqual([u.lines, u.written, u.from, u.pick], [ui.LOG_LINES, ui.LOG_LINES + 980, ui.LOG_LINES + 980 - ui.LOG_SHOWN, { from: 985, to: 990 }]);
  ({ asked } = run(state, { type: 'log-copy' }));
  assert.deepEqual(asked, [{ kind: 'copy', text: said(985, 6).join('\n') }]);
  // (A shift-click goes from the line clicked first, the other end let go; a line no longer kept cannot be picked.)
  ({ state } = run(state, { type: 'log-pick', line: 983, extend: true }));
  assert.deepEqual(log().pick, { from: 983, to: 990 });
  // (Esc lets the picked lines go, wherever the keys are (the Copy just pressed has them): it does not leave the
  // comparison, which would stop the run and delete its log; the next Esc does.)
  {
    const { state: unpicked, asked: none } = run(state, 'escape');
    assert.deepEqual([names(unpicked), ui.view(unpicked).compare.unbound.pick, none], [names(state), null, []]);
    const { state: left, asked: stop } = run(unpicked, 'escape');
    assert.deepEqual([names(left).length, stop], [names(state).length - 1, [{ kind: 'unbound-stop', id: 1 }]]);
  }
  assert.deepEqual(run(state, { type: 'log-pick', line: 12 }).state.unbound, state.unbound);
  assert.deepEqual(run(state, { type: 'log-pick', line: ui.LOG_LINES + 980 }).state.unbound, state.unbound);
  // (The picked lines dropped in turn: cut, then none picked, and Copy says how to pick.)
  ({ state } = run(state, { type: 'unbound-log', id: 1, lines: said(ui.LOG_LINES + 980, 5) }));
  assert.deepEqual(log().pick, { from: 985, to: 990 });
  ({ state } = run(state, { type: 'unbound-log', id: 1, lines: said(ui.LOG_LINES + 985, 10) }));
  assert.deepEqual([log().pick, log().picked], [null, 0]);
  ({ state, asked } = run(state, { type: 'log-copy', key: '⌘' }));
  assert.deepEqual(asked, []);
  assert.equal(state.message, 'No line picked: click one, shift-click another for a range, or press ⌘A for all');
  assert.equal(log().note, state.message);
  // (⌘A picks every line kept; Copy all takes them all, drawn or not, picked or not; Esc unpicks.)
  ({ state } = run(state, { type: 'log-all' }));
  assert.deepEqual([log().pick, log().picked], [{ from: 995, to: ui.LOG_LINES + 994 }, ui.LOG_LINES]);
  ({ state } = run(state, { type: 'log-pick', line: null }));
  assert.equal(log().pick, null);
  ({ state, asked } = run(state, { type: 'log-copy', all: true }));
  assert.deepEqual(asked, [{ kind: 'copy', text: said(995, ui.LOG_LINES).join('\n') }]);
  assert.equal(state.message, `copied ${ui.LOG_LINES} lines`);
  ({ state, asked } = run(state, { type: 'log-pick', line: 4000 }, { type: 'log-copy' }));
  assert.deepEqual([asked, state.message], [[{ kind: 'copy', text: 'line 4000' }], 'copied 1 line']);
  // (The terminal still says its last lines.)
  assert.ok(ui.renderText(ui.view(state), { cols: 120 }).some((l) => l.includes(`│ line ${ui.LOG_LINES + 994}`)));
});

test("the window's log box follows new lines at its end; lines picked there hold it still until nothing is picked; scrolled up, it stays", () => {
  // (The page's own two functions, run on a box of 20 px rows, 100 px high: a redraw puts new rows in, the scroll left as it was.)
  const page = fs.readFileSync(path.join(ROOT, 'tools', 'scalpel-window', 'index.html'), 'utf8');
  const from = page.indexOf('const logHeld') >= 0 ? page.indexOf('const logHeld') : page.indexOf('function logPlace(');
  const code = page.slice(from, page.indexOf('function drawUnbound('));
  const { logPlace, logRestore } = new Function(`${code}; return { logPlace, logRestore };`)();
  const ROW = 20;
  const log = {
    scrollTop: 0,
    clientHeight: 100,
    children: [],
    get scrollHeight() {
      return this.children.length * ROW;
    },
    querySelector(selector) {
      if (selector === '.ln.on') return this.children.find((r) => r.on) || null;
      const line = /^\[data-line="(\d+)"\]$/.exec(selector);
      return line ? this.children.find((r) => r.dataset.line === line[1]) || null : null;
    },
  };
  const main = { querySelector: (selector) => (selector === '.log[data-log]' ? log : null) };
  // (A redraw: rows 0 to n-1, the picked ones tinted; the box keeps its scroll, cut to its end.)
  const draw = (n, pick = []) => {
    const was = logPlace(main);
    log.children = Array.from({ length: n }, (_, i) => ({ dataset: { line: String(i) }, offsetTop: i * ROW, offsetHeight: ROW, on: pick.includes(i) }));
    log.scrollTop = Math.min(log.scrollTop, Math.max(0, log.scrollHeight - log.clientHeight));
    logRestore(main, was);
    return log.scrollTop;
  };
  const top = () => log.scrollTop / ROW;
  assert.equal(draw(10), 100, 'drawn at its end');
  assert.equal(draw(12), 140, 'following');
  // (Line 8 picked at the end: the lines that come leave it where it is; the range's other end can be clicked there.)
  assert.equal(draw(12, [8]), 140);
  assert.equal(draw(16, [8]), 140, 'held while picked');
  assert.equal(draw(20, [8, 9, 10]), 140);
  assert.equal(top(), 7);
  // (Nothing picked: back to its end, following again.)
  assert.equal(draw(20), 300);
  assert.equal(draw(22), 340);
  // (Scrolled up by hand: it stays, picked or not, as lines come.)
  log.scrollTop = 40;
  assert.equal(draw(24), 40);
  assert.equal(draw(24, [3]), 40);
  assert.equal(draw(30, [3]), 40);
  assert.equal(draw(30), 40, 'unpicked away from its end: it stays');
  assert.equal(draw(32), 40);
  // (A hold ends with its pick: picking again at the end holds it again.)
  log.scrollTop = log.scrollHeight - log.clientHeight;
  assert.equal(draw(34), 580);
  assert.equal(draw(34, [33]), 580);
  assert.equal(draw(40, [33]), 580);
  assert.equal(draw(40), 700);
});

test('a run that never got going: it failed, or went before its first sample; the comparison stays, with its log', () => {
  const start = () => run(ui.initial({ trees: TREES, now: AT }), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }, 'enter', { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(500), at: AT }).state;
  let { state } = run(start(), { type: 'unbound-failed', id: 1, message: 'unbound-electron: the JS bridge is older than this unbound-electron' });
  let c = ui.view(state).compare;
  assert.deepEqual([c.unbound.phase, c.unbound.state], ['failed', 'did not start']);
  assert.match(c.waiting, /did not start: its log says why/);
  ({ state } = run(start(), { type: 'unbound-started', id: 1, pid: 901 }, { type: 'sample', slot: 'b', pid: 901, sample: { processes: [], heaps: [] }, at: AT }));
  assert.deepEqual([names(state), state.b.gone], [['trees', 'tree', 'compare'], true]);
  assert.match(state.message, /went before it was sampled/);
  ({ state } = run(state, { type: 'unbound-exit', id: 1, code: 1 }));
  assert.match(ui.view(state).compare.waiting, /ended before it was sampled/);
});

test("its settings: chosen on the confirmation by key or click, the more arguments typed, passed to the run, kept for the app's next one", () => {
  const offered = () => run(ui.initial({ trees: TREES, now: AT }), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }).state;
  const settingsOf = (state) => ui.view(state).unbound.settings;
  const row = (state, id) => settingsOf(state).groups.flatMap((g) => g.rows).find((r) => r.id === id);
  let state = offered();
  let st = settingsOf(state);
  assert.deepEqual(st.groups.map((g) => [g.id, g.rows.length]), [['windows', 11], ['main', 4]]);
  assert.deepEqual([st.changed, st.passes, row(state, 'net').selected, st.extra.text, st.extra.typing], [0, '', true, '', false]);
  assert.match(st.about, /What the page's scripts may reach/);
  assert.deepEqual(row(state, 'net').options.map((o) => [o.label, o.on]), [['default', true], ['the web', false], ['its files', false], ['none', false]]);
  assert.deepEqual(row(state, 'zoom').options.map((o) => o.label).slice(0, 3), ['default', '75%', '90%']);
  // (→ and ← step the selected one; ↓ to the next, space steps it too.)
  ({ state } = run(state, 'right', 'right'));
  assert.deepEqual([row(state, 'net').value, row(state, 'net').changed, settingsOf(state).passes], ['site', true, '--net site']);
  ({ state } = run(state, 'left', 'down', 'down', 'space', 'space'));
  assert.deepEqual([row(state, 'net').value, row(state, 'pinchZoom').value, row(state, 'pinchZoom').selected], ['*', 'off', true]);
  assert.match(settingsOf(state).about, /The pinch magnifies the page/);
  // (A click: an option chosen, its row selected; a value it has not, nothing.)
  ({ state } = run(state, { type: 'setting', id: 'zoom', value: '125' }, { type: 'setting', id: 'locale', value: 'fr-FR' }, { type: 'setting', id: 'wheel', value: 'sideways' }));
  assert.deepEqual([row(state, 'zoom').value, row(state, 'locale').value, row(state, 'wheel').value, row(state, 'wheel').selected], ['125', 'fr-FR', 'default', true]);
  assert.equal(settingsOf(state).passes, '--net * --pinch-zoom off --zoom 125 UNBOUND_ELECTRON_LOCALE=fr-FR');
  assert.ok(ui.view(state).keys.some(([k, what]) => k === '←→' && what === 'its value'));
  // (The more arguments: the last row, ⏎ types them, every key is text, L too; ⏎ ends; esc puts back what was.)
  ({ state } = run(state, 'end'));
  assert.ok(ui.view(state).keys.some(([k, what]) => k === '→' && what === 'type them'));
  ({ state } = run(state, 'enter', ...[...'--states offL'].map((c) => (c === ' ' ? 'space' : c)), 'backspace'));
  st = settingsOf(state);
  assert.deepEqual([st.extra.text, st.extra.typing, st.extra.selected, state.lang], ['--states off', true, true, 'en']);
  assert.deepEqual(ui.view(state).keys.map(([k]) => k), ['type', '⏎', 'esc']);
  ({ state } = run(state, 'enter'));
  assert.deepEqual([settingsOf(state).extra.typing, settingsOf(state).changed], [false, 5]);
  ({ state } = run(state, 'enter', 'q', 'escape'));
  assert.deepEqual([settingsOf(state).extra.text, settingsOf(state).extra.typing], ['--states off', false], 'esc: what was put back');
  ({ state } = run(state, 'enter', 'up'));
  assert.deepEqual([settingsOf(state).extra.typing, settingsOf(state).userAgent.selected], [false, true], '↑ ends the typing');
  // (The window's field: its whole text as it is typed; its focus gone, the typing ended; a click on it, typed.)
  ({ state } = run(state, { type: 'setting', id: 'extra' }, { type: 'setting-text', text: '[1' }));
  assert.deepEqual([settingsOf(state).extra.text, settingsOf(state).extra.typing, settingsOf(state).extra.problem, settingsOf(state).passes], ['[1', true, 'not a JSON array of strings', '']);
  ({ state } = run(state, { type: 'setting-done' }, 'home'));
  assert.equal(settingsOf(state).extra.typing, false);
  // (Ones that do not read: no start, the row selected, said why.)
  let asked;
  ({ state, asked } = run(state, 'x'));
  assert.deepEqual([asked, names(state), settingsOf(state).extra.selected], [[], ['trees', 'unbound'], true]);
  assert.equal(state.message, 'More FrogLight arguments: not a JSON array of strings');
  // (The terminal: a line a setting, the selected marked, the value in brackets, its flag when changed, what it passes.)
  ({ state } = run(state, { type: 'setting-text', text: '--states off' }, { type: 'setting-done' }, 'home'));
  let lines = ui.renderText(ui.view(state), { cols: 110, height: 80 });
  const text = lines.join('\n');
  assert.match(text, /Its settings: 5 changed/);
  assert.match(text, /› Network +default \[the web\] its files none +--net/);
  assert.match(text, /  Zoom at start +default 75% 90% 110% \[125%\] 150% 200% +--zoom/);
  assert.match(text, /  Locale +default en-US \[fr-FR\] .* UNBOUND_ELECTRON_LOCALE/);
  assert.match(text, /  More FrogLight arguments +--states off$/m);
  assert.match(text, /passes: --net \* --pinch-zoom off --zoom 125 --states off UNBOUND_ELECTRON_LOCALE=fr-FR/);
  assert.ok(lines.every((l) => l.length <= 110), lines.find((l) => l.length > 110));
  // (Started: the run told its settings, the window told to keep them; the run's lines say them.)
  ({ state, asked } = run(state, 'enter'));
  const all = { '/Applications/Slack.app': { values: { net: '*', pinchZoom: 'off', zoom: '125', locale: 'fr-FR' }, userAgent: '', extra: '--states off' } };
  assert.deepEqual(asked, [
    { kind: 'unbound', id: 1, pid: 500, bundle: '/Applications/Slack.app', settings: { args: ['--net', '*', '--pinch-zoom', 'off', '--zoom', '125', '--states', 'off'], env: { UNBOUND_ELECTRON_LOCALE: 'fr-FR' } } },
    { kind: 'run-settings', all },
    { kind: 'sample', slot: 'a', pid: 500 },
  ]);
  assert.equal(ui.view(state).compare.unbound.settings, '--net * --pinch-zoom off --zoom 125 --states off UNBOUND_ELECTRON_LOCALE=fr-FR');
  ({ state } = run(state, { type: 'sample', slot: 'a', pid: 500, sample: sampleOf(500), at: AT }, { type: 'unbound-started', id: 1, pid: 900 }));
  lines = ui.renderText(ui.view(state), { cols: 120 });
  assert.ok(lines.some((l) => /its settings: --net \* --pinch-zoom off/.test(l)), lines.join('\n'));
  // (A window's FrogLight refusing them: said, whether its two lines come together or apart.)
  const refused = "FrogLight refused its arguments (--wheel chromium|instant|<px>|<pct>%): change the run's settings";
  const usage = 'usage: froglight <page.lfb> [--size WxH] [--scroll y] … (see docs/froglight.md)';
  assert.equal(run(state, { type: 'unbound-log', id: 1, lines: ['froglight: --wheel chromium|instant|<px>|<pct>%', usage] }).state.message, refused);
  assert.equal(run(state, { type: 'unbound-log', id: 1, lines: ['froglight: --wheel chromium|instant|<px>|<pct>%'] }, { type: 'unbound-log', id: 1, lines: [usage] }).state.message, refused);
  assert.equal(run(state, { type: 'unbound-log', id: 1, lines: ['all is well'] }).state.message, null);
  // (The app's next run: its settings kept, not saved again; 0 puts them all back to their defaults, forgotten.)
  ({ state, asked } = run(state, 'q', 'x', { type: 'unbound-probe', pid: 500, probe: PROBE }));
  assert.deepEqual([settingsOf(state).changed, settingsOf(state).passes.startsWith('--net *')], [5, true]);
  ({ asked } = run(state, 'enter'));
  assert.deepEqual(asked.map((e) => e.kind), ['unbound']);
  ({ state, asked } = run(state, '0'));
  assert.deepEqual([settingsOf(state).changed, state.runSettings], [0, {}]);
  ({ asked } = run(state, 'enter'));
  assert.deepEqual(asked, [{ kind: 'unbound', id: 2, pid: 500, bundle: '/Applications/Slack.app' }, { kind: 'run-settings', all: {} }]);
  // (Given saved ones, as the window reads its file: made sound.)
  state = run(ui.initial({ trees: TREES, now: AT, runSettings: { '/Applications/Slack.app': { values: { zoom: '150', net: 'everywhere', bogus: '1' }, extra: 7 } } }), { type: 'unbound', pid: 500 }).state;
  assert.deepEqual([settingsOf(state).changed, settingsOf(state).passes], [1, '--zoom 150']);
});

test('its user agent: typed on the confirmation, or given by --user-agent, passed as UNBOUND_ELECTRON_USER_AGENT; empty, not passed at all', () => {
  const settingsOf = (state) => ui.view(state).unbound.settings;
  const offered = (options = {}) => run(ui.initial({ trees: TREES, now: AT, ...options }), { type: 'unbound', pid: 500 }, { type: 'unbound-probe', pid: 500, probe: PROBE }).state;
  const started = (state) => run(state, 'x').asked.find((e) => e.kind === 'unbound');
  // (Its row: in the main process's group, after its options, before the more arguments; empty, nothing offered.)
  let state = offered();
  let st = settingsOf(state);
  assert.deepEqual(st.texts.map((x) => [x.id, x.group]), [['userAgent', 'main'], ['extra', 'windows']]);
  assert.deepEqual([st.userAgent.text, st.userAgent.placeholder, st.userAgent.variable, st.userAgent.fromOption], ['', "empty: LilyFrame's own user agent", 'UNBOUND_ELECTRON_USER_AGENT', false]);
  ({ state } = run(state, 'end', 'up'));
  st = settingsOf(state);
  assert.deepEqual([st.userAgent.selected, st.passes], [true, '']);
  assert.match(st.about, /in place of LilyFrame's own.*Empty: LilyFrame's own user agent/);
  assert.ok(ui.view(state).keys.some(([k, what]) => k === '→' && what === 'type it'));
  assert.match(ui.renderText(ui.view(state), { cols: 110, height: 80 }).join('\n'), /› User agent +— empty: LilyFrame's own user agent$/m);
  assert.equal(started(state).settings, undefined, 'empty: the run is given no user agent');
  // (Typed: every key is text; ⏎ ends it; the run's environment has it, the app keeps it for its next run.)
  ({ state } = run(state, 'enter', ...[...'Example/1.0 (mine)'].map((c) => (c === ' ' ? 'space' : c))));
  assert.deepEqual(ui.view(state).keys.map(([k, what]) => [k, what]).slice(0, 1), [['type', 'the user agent']]);
  ({ state } = run(state, 'enter'));
  st = settingsOf(state);
  assert.deepEqual([st.userAgent.text, st.userAgent.typing, st.changed, st.passes], ['Example/1.0 (mine)', false, 1, 'UNBOUND_ELECTRON_USER_AGENT="Example/1.0 (mine)"']);
  let { asked } = run(state, 'x');
  assert.deepEqual(asked.slice(0, 2), [
    { kind: 'unbound', id: 1, pid: 500, bundle: '/Applications/Slack.app', settings: { args: [], env: { UNBOUND_ELECTRON_USER_AGENT: 'Example/1.0 (mine)' } } },
    { kind: 'run-settings', all: { '/Applications/Slack.app': { values: {}, userAgent: 'Example/1.0 (mine)', extra: '' } } },
  ]);
  // (The window's field: its whole text, on one line (a header's), the spaces round it not passed; esc puts back what was.)
  ({ state } = run(state, { type: 'setting', id: 'userAgent' }, { type: 'setting-text', id: 'userAgent', text: '  Other/2\r\n (x)\t ' }));
  assert.deepEqual([settingsOf(state).userAgent.text, settingsOf(state).userAgent.typing], ['  Other/2 (x) ', true]);
  assert.equal(settingsOf(state).passes, 'UNBOUND_ELECTRON_USER_AGENT="Other/2 (x)"');
  assert.equal(started(state), undefined, 'while it is typed, x is text');
  ({ state } = run(state, 'escape'));
  assert.equal(settingsOf(state).userAgent.text, 'Example/1.0 (mine)');
  // (Emptied, or only spaces: not passed, as if never set.)
  ({ state } = run(state, { type: 'setting', id: 'userAgent' }, { type: 'setting-text', id: 'userAgent', text: '   ' }, { type: 'setting-done' }));
  assert.deepEqual([settingsOf(state).passes, started(state).settings], ['', undefined]);
  ({ state } = run(state, { type: 'setting-text', id: 'userAgent', text: 'Example/1.0' }, '0'));
  assert.equal(settingsOf(state).userAgent.text, 'Example/1.00', 'while it is typed, 0 is text');
  ({ state } = run(state, { type: 'setting-text', id: 'userAgent', text: 'Example/1.0' }, { type: 'setting-done' }, '0'));
  assert.deepEqual([settingsOf(state).userAgent.text, state.runSettings], ['', {}], '0: back to its default, empty');
  // (--user-agent: every run's this session, in place of the app's own, shown and not typed; given empty, LilyFrame's own.)
  const saved = { '/Applications/Slack.app': { values: {}, userAgent: 'Saved/1', extra: '' } };
  state = offered({ userAgent: 'Given/3 (option)', runSettings: saved });
  st = settingsOf(state);
  assert.deepEqual([st.userAgent.text, st.userAgent.fromOption, st.passes], ['Given/3 (option)', true, 'UNBOUND_ELECTRON_USER_AGENT="Given/3 (option)"']);
  ({ state } = run(state, 'end', 'up', 'enter', { type: 'setting-text', id: 'userAgent', text: 'typed' }));
  assert.deepEqual([settingsOf(state).userAgent.typing, settingsOf(state).userAgent.text, state.message], [false, 'Given/3 (option)', "--user-agent gave the user agent: every run's until scalpel quits"]);
  assert.match(settingsOf(state).about, /Given by --user-agent/);
  assert.ok(!ui.view(state).keys.some(([k]) => k === '→'), 'nothing to type');
  assert.match(ui.renderText(ui.view(state), { cols: 110, height: 80 }).join('\n'), /› User agent +Given\/3 \(option\) +--user-agent$/m);
  assert.deepEqual(started(state).settings.env, { UNBOUND_ELECTRON_USER_AGENT: 'Given/3 (option)' });
  assert.equal(state.runSettings, saved, "the app's own kept as it was");
  state = offered({ userAgent: '', runSettings: saved });
  assert.deepEqual([settingsOf(state).userAgent.text, settingsOf(state).passes, started(state).settings], ['', '', undefined], '--user-agent empty: none passed');
});

test("a run's environment: the user agent its settings pass, and none of this process's when they pass none", () => {
  const settings = require('../tools/scalpel-run-settings.cjs');
  const base = { PATH: '/bin', UNBOUND_ELECTRON_USER_AGENT: 'Inherited/9' };
  assert.equal(unbound.runEnv(base, {}, settings.runOf({ userAgent: 'Example/1.0' })).UNBOUND_ELECTRON_USER_AGENT, 'Example/1.0');
  for (const given of [{ userAgent: '' }, { userAgent: '  ' }, {}, null]) {
    const env = unbound.runEnv(base, {}, settings.runOf(given));
    assert.ok(!('UNBOUND_ELECTRON_USER_AGENT' in env), JSON.stringify(given));
  }
  assert.ok(!('UNBOUND_ELECTRON_USER_AGENT' in unbound.runEnv(base, {})), 'no settings at all: none either');
  // (LilyFrame's own setting, which unbound-electron and the JS bridge read after it, is this process's too: not passed.)
  const lily = { PATH: '/bin', LILYFRAME_USER_AGENT: 'Inherited/8 (LilyFrame)' };
  for (const given of [{ userAgent: '' }, { userAgent: 'Example/1.0' }, null]) {
    assert.ok(!('LILYFRAME_USER_AGENT' in unbound.runEnv(lily, {}, settings.runOf(given))), JSON.stringify(given));
  }
  assert.ok(!('LILYFRAME_USER_AGENT' in unbound.runEnv(lily, {})), 'no settings at all: not LilyFrame’s either');
});

// ---- live, on FrogLight ----

const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
const missing = [process.platform !== 'darwin' && 'macOS (footprint)', !froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);
const LIVE = { skip: missing.length ? `${missing.join(', ')} not built` : false, timeout: 90000 };

/** examples/hello packed as an Electron app ships its code, in a fake bundle (`first`: code run before its main.js's). */
function helloBundle(dir, first = '') {
  const hello = path.join(ROOT, 'examples', 'hello');
  const tree = Object.fromEntries(fs.readdirSync(hello).map((f) => [f, fs.readFileSync(path.join(hello, f), 'utf8')]));
  tree['main.js'] = `${first}${tree['main.js']}`;
  return fakeBundle(dir, { name: 'Hello', asar: tree });
}

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};
/** A process group killed, if it is one of ours still there; never -0, which is this test's own group. */
const killGroup = (pid) => {
  if (!(pid > 1)) return;
  try {
    process.kill(-pid, 'SIGKILL');
  } catch {}
};
const until = async (what, ms = 20000) => {
  for (const end = Date.now() + ms; Date.now() < end; ) {
    const got = what();
    if (got) return got;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  return null;
};
/** The FrogLight processes below `pid` (ps). */
const froglightsBelow = (pid) => {
  const rows = execFileSync('/bin/ps', ['-axww', '-o', 'pid=,ppid=,command='], { encoding: 'utf8' })
    .split('\n')
    .map((l) => l.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/))
    .filter(Boolean)
    .map((m) => ({ pid: Number(m[1]), ppid: Number(m[2]), command: m[3] }));
  const below = new Set([pid]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const r of rows) if (below.has(r.ppid) && !below.has(r.pid)) grew = below.add(r.pid);
  }
  return rows.filter((r) => below.has(r.pid) && /(^|\/)froglight(\s|$)/.test(r.command)).map((r) => r.pid);
};

test("a run of VS Code: its main process given the portable folder and the three options, in the run's scratch folder, gone with it", async () => {
  const dir = tmp('vscode-run');
  const out = path.join(dir, 'seen.json');
  const events = [];
  try {
    // (A fake VS Code, its code a folder as VS Code ships it, whose main process says what it was given and ends.)
    const code = path.join(dir, 'code');
    fs.mkdirSync(code);
    fs.writeFileSync(path.join(code, 'package.json'), JSON.stringify({ name: 'code-oss-dev', main: 'main.js' }));
    fs.writeFileSync(path.join(code, 'main.js'), [
      "const fs = require('fs'); const path = require('path'); const os = require('os');",
      "const at = (flag) => process.argv[process.argv.indexOf(flag) + 1];",
      "const userData = at('--user-data-dir');",
      "fs.writeFileSync(process.env.SCALPEL_TEST_SEEN, JSON.stringify({ argv: process.argv.slice(1), portable: process.env.VSCODE_PORTABLE, home: os.homedir(),",
      "  settings: JSON.parse(fs.readFileSync(path.join(userData, 'User', 'settings.json'), 'utf8')), folders: ['--extensions-dir', '--shared-data-dir'].map((f) => fs.statSync(at(f)).isDirectory()).concat(fs.statSync(process.env.VSCODE_PORTABLE).isDirectory()) }));",
      'process.exit(0);',
    ].join('\n'));
    const bundle = fakeBundle(dir, { name: 'Visual Studio Code', folder: code });
    await unbound.start({ id: 7, bundle, vscode: true }, (e) => events.push(e), { env: { ...process.env, SCALPEL_TEST_SEEN: out } });
    const started = events.find((e) => e.type === 'unbound-started');
    assert.ok(started, JSON.stringify(events));
    assert.ok(await until(() => events.find((e) => e.type === 'unbound-exit'), 20000), `it ended: ${JSON.stringify(events)}`);
    const seen = JSON.parse(fs.readFileSync(out, 'utf8'));
    const root = path.join(started.dir, 'vscode');
    assert.equal(seen.portable, path.join(root, 'portable'));
    assert.deepEqual(seen.argv.slice(-6), ['--user-data-dir', path.join(root, 'user-data'), '--extensions-dir', path.join(root, 'extensions'), '--shared-data-dir', path.join(root, 'shared')]);
    // (Its home the run's own, as any app's: under /tmp on macOS and Linux, <scratch>/home a link to it.)
    assert.equal(seen.home, started.home, 'its home the scratch one too');
    assert.deepEqual(seen.settings, unbound.VSCODE_SETTINGS);
    assert.deepEqual(seen.folders, [true, true, true]);
    const log = events.filter((e) => e.type === 'unbound-log').flatMap((e) => e.lines).join('\n');
    assert.match(log, /VS Code isolated: portable, its own user data, extensions and shared data, in .*vscode; no updates, no telemetry/);
    assert.ok(await until(() => !fs.existsSync(started.dir) && !fs.existsSync(started.home), 5000), 'its scratch folder deleted, its VS Code folders and its home with it');
  } finally {
    unbound.stopAll();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a run's log kept once it stops: scalpel's lines and the app's output, timed, its windows' reports copied; the newest ten runs only", async () => {
  const dir = tmp('kept-log');
  const logs = path.join(dir, 'logs');
  const events = [];
  try {
    // (A fake app, its code a folder, that says a line on each stream, writes a window report where its windows write
    // theirs, and a file that is no report, then ends with code 3.)
    const code = path.join(dir, 'code');
    fs.mkdirSync(code);
    fs.writeFileSync(path.join(code, 'package.json'), JSON.stringify({ name: 'fake-app', main: 'main.js' }));
    fs.writeFileSync(path.join(code, 'main.js'), [
      "const fs = require('fs'); const path = require('path');",
      "fs.writeFileSync(path.join(process.env.FROGLIGHT_STATS, '4242-window.json'), JSON.stringify({ frames: 3 }));",
      "fs.writeFileSync(path.join(process.env.FROGLIGHT_STATS, 'note.txt'), 'not a report');",
      "console.log('out: the page said hello'); console.error('err: the frame threw');",
      'setTimeout(() => process.exit(3), 50);',
    ].join('\n'));
    const bundle = fakeBundle(dir, { name: 'Fake App', folder: code });
    // Eleven older runs' folders, the oldest first, and a folder of something else.
    fs.mkdirSync(logs);
    const now = Date.now() / 1000;
    for (let i = 0; i < 11; i++) {
      const old = path.join(logs, `Old-20261101-0000${String(i).padStart(2, '0')}-abcd${String(i).padStart(2, '0')}`);
      fs.mkdirSync(old);
      fs.utimesSync(old, now - 1000 + i, now - 1000 + i);
    }
    fs.mkdirSync(path.join(logs, 'something-else'));
    await unbound.start({ id: 9, bundle }, (e) => events.push(e), { env: { ...process.env, SCALPEL_LOGS: logs } });
    const started = events.find((e) => e.type === 'unbound-started');
    assert.ok(started, JSON.stringify(events));
    assert.ok(started.log.startsWith(path.join(logs, 'Fake-App-')), started.log);
    assert.ok(await until(() => events.find((e) => e.type === 'unbound-exit'), 20000), `it ended: ${JSON.stringify(events)}`);
    assert.ok(await until(() => !fs.existsSync(started.dir), 5000), 'its scratch folder deleted');
    const text = await until(() => {
      const t = fs.readFileSync(path.join(started.log, 'run.log'), 'utf8');
      return /err: the frame threw/.test(t) && /exited:/.test(t) && t;
    }, 5000);
    assert.ok(text, 'its output kept');
    assert.match(text, new RegExp(`^\\d\\d:\\d\\d:\\d\\d\\.\\d{3} its log, kept once it stops: ${started.log.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`, 'm'));
    assert.match(text, /^\d\d:\d\d:\d\d\.\d{3} started on unbound-electron: pid \d+/m);
    assert.match(text, /^\d\d:\d\d:\d\d\.\d{3} out: the page said hello$/m);
    assert.match(text, /^\d\d:\d\d:\d\d\.\d{3} err: the frame threw$/m);
    assert.match(text, /^\d\d:\d\d:\d\d\.\d{3} exited: code 3, signal null$/m);
    // (The window's report, and the V8 heaps its main process wrote itself, `<pid>-<isolate>.json`; not the other file.)
    const reports = fs.readdirSync(path.join(started.log, 'reports'));
    assert.ok(reports.includes('4242-window.json'), reports.join(' '));
    assert.ok(reports.every((n) => /^\d+-(window|\d+)\.json$/.test(n)), reports.join(' '));
    assert.deepEqual(JSON.parse(fs.readFileSync(path.join(started.log, 'reports', '4242-window.json'), 'utf8')), { frames: 3 });
    // The newest ten runs kept, this one among them; the folder of something else left as it was.
    const left = fs.readdirSync(logs).sort();
    assert.equal(left.filter((n) => n.startsWith('Old-')).length, 9);
    assert.ok(!left.includes('Old-20261101-000000-abcd00') && !left.includes('Old-20261101-000001-abcd01'), 'the two oldest gone');
    assert.ok(left.includes('something-else'));
    assert.ok(left.includes(path.basename(started.log)));
  } finally {
    unbound.stopAll();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('live: a fake Electron app started on unbound-electron, its window on the JS bridge, then stopped and its folder gone', LIVE, async () => {
  const dir = tmp('unbound-live');
  const events = [];
  const env = { ...process.env, UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden', UNBOUND_ELECTRON_BRIDGE_CHECK: '0' };
  let pid = 0;
  try {
    const bundle = helloBundle(dir);
    await unbound.start({ id: 1, bundle }, (e) => events.push(e), { env });
    const started = events.find((e) => e.type === 'unbound-started');
    assert.ok(started, JSON.stringify(events));
    pid = started.pid;
    // (Its code unpacked into a folder named as the archive, the bundle's other resources linked beside it.)
    const resources = path.join(started.dir, 'resources');
    assert.ok(fs.existsSync(path.join(resources, 'app.asar', 'main.js')));
    assert.equal(fs.readlinkSync(path.join(resources, 'icon.icns')), path.join(bundle, 'Contents', 'Resources', 'icon.icns'));
    // (Its window, a FrogLight of its group, the JS bridge mapped into it: what the list's tag reads.)
    const windows = await until(() => {
      const w = froglightsBelow(pid);
      return w.length ? w : null;
    });
    assert.ok(windows, `no FrogLight below ${pid}: ${events.map((e) => (e.lines || []).join('\n')).join('\n')}`);
    const mapped = await until(() => {
      const m = ui.bridgeMapped(execFileSync('/usr/sbin/lsof', ['-a', '-p', windows.join(','), '-d', 'txt', '-Fpn'], { encoding: 'utf8' }));
      return m.size ? m : null;
    }, 10000);
    assert.ok(mapped && windows.some((w) => mapped.has(w)), 'the JS bridge mapped into its window');
    // (What it writes in its home lands in the scratch one: FrogLight's caches, the app's profile when it has one.)
    const home = path.join(started.dir, 'home');
    assert.ok(await until(() => fs.readdirSync(home).length > 0, 10000), 'its files in the scratch home');
    // (A short one, of its own: what the app is told is HOME, gone with the run.)
    assert.ok(started.home && Buffer.byteLength(path.join(started.home, 'Library', 'Caches', 'com.bitwarden.desktop', 's.af')) < 104, started.home);
    assert.equal(fs.realpathSync(home), fs.realpathSync(started.home));
    assert.deepEqual(unbound.running().map((r) => r.pid), [pid]);
    assert.equal(unbound.stop(1), true);
    assert.ok(await until(() => events.find((e) => e.type === 'unbound-exit'), 10000), 'it ended');
    assert.ok(await until(() => !alive(pid) && windows.every((w) => !alive(w)), 5000), 'its main process and its windows gone');
    assert.equal(fs.existsSync(started.dir), false, 'its scratch folder deleted');
    assert.equal(fs.existsSync(started.home), false, 'its home deleted');
    assert.deepEqual(unbound.running(), []);
  } finally {
    unbound.stopAll();
    killGroup(pid);
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

/** A process's command line (ps), or '' when it is gone. */
const commandOf = (pid) => {
  try {
    return execFileSync('/bin/ps', ['-ww', '-o', 'command=', '-p', String(pid)], { encoding: 'utf8' }).trim();
  } catch {
    return '';
  }
};

test("live: a run's settings reach its windows' FrogLight and its main process; FrogLight refusing one is found in its log", LIVE, async () => {
  const runSettings = require('../tools/scalpel-run-settings.cjs');
  const dir = tmp('unbound-settings');
  const env = { ...process.env, UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden', UNBOUND_ELECTRON_BRIDGE_CHECK: '0' };
  const pids = [];
  try {
    // (Its main process says what app.getLocale() answers: the setting's variable reached it.)
    const bundle = helloBundle(dir, "require('electron').app.whenReady().then(() => console.log(`its locale: ${require('electron').app.getLocale()}; its user agent: ${require('electron').app.userAgentFallback}`));\n");
    const events = [];
    const settings = { args: ['--pinch-zoom', 'off', '--zoom', '125', '--net', 'site'], env: { UNBOUND_ELECTRON_LOCALE: 'fr-FR', UNBOUND_ELECTRON_USER_AGENT: 'Example/1.0 (the setting)' } };
    await unbound.start({ id: 1, bundle, settings }, (e) => events.push(e), { env });
    const started = events.find((e) => e.type === 'unbound-started');
    assert.ok(started, JSON.stringify(events));
    pids.push(started.pid);
    const log = () => events.filter((e) => e.type === 'unbound-log').flatMap((e) => e.lines);
    assert.ok(log().includes('its settings: --pinch-zoom off --zoom 125 --net site UNBOUND_ELECTRON_LOCALE=fr-FR UNBOUND_ELECTRON_USER_AGENT="Example/1.0 (the setting)"'), log().join('\n'));
    const windows = await until(() => {
      const w = froglightsBelow(started.pid);
      return w.length ? w : null;
    });
    assert.ok(windows, `no FrogLight below ${started.pid}: ${log().join('\n')}`);
    // (Its window's command line: the run's own arguments, then --hidden from the environment, then the settings'.)
    const command = commandOf(windows[0]);
    assert.match(command, /--hidden --pinch-zoom off --zoom 125 --net site$/, command);
    // (It stays up with them: FrogLight took them.)
    await new Promise((resolve) => setTimeout(resolve, 1500));
    assert.ok(alive(windows[0]) && !events.some((e) => e.type === 'unbound-exit'), `it went: ${log().join('\n')}`);
    assert.equal(runSettings.refusal(log()), null);
    assert.ok(await until(() => log().some((l) => /its locale: fr-FR; its user agent: Example\/1\.0 \(the setting\)$/.test(l)), 5000), log().join('\n'));
    assert.equal(unbound.stop(1), true);
    assert.ok(await until(() => events.find((e) => e.type === 'unbound-exit'), 10000), 'it ended');
    // (A value FrogLight refuses: its window says so and its usage, which the log carries and scalpel finds.)
    const second = [];
    // (And no user agent in its settings: one scalpel's own environment has is not passed on, LilyFrame's is the app's.)
    await unbound.start({ id: 2, bundle, settings: { args: ['--wheel', 'sideways'], env: {} } }, (e) => second.push(e), { env: { ...env, UNBOUND_ELECTRON_USER_AGENT: 'Inherited/9' } });
    const again = second.find((e) => e.type === 'unbound-started');
    assert.ok(again, JSON.stringify(second));
    pids.push(again.pid);
    const said = await until(() => runSettings.refusal(second.filter((e) => e.type === 'unbound-log').flatMap((e) => e.lines)), 15000);
    assert.match(said || '', /^--wheel chromium\|instant/, second.filter((e) => e.type === 'unbound-log').flatMap((e) => e.lines).join('\n'));
    const agent = await until(() => second.filter((e) => e.type === 'unbound-log').flatMap((e) => e.lines).find((l) => /its user agent: /.test(l)), 5000);
    assert.match(agent || '', /its user agent: Mozilla\/5\.0 .*LilyFrame\/\S+ Electron\//, second.filter((e) => e.type === 'unbound-log').flatMap((e) => e.lines).join('\n'));
  } finally {
    unbound.stopAll();
    for (const pid of pids) killGroup(pid);
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('live: the LilyFrame window offers the option on a running fake Electron app, starts it, compares both, stops it on quit', LIVE, async () => {
  const dir = tmp('unbound-window');
  const bundle = helloBundle(dir);
  // (A fake Electron app running: its main process and a helper of its own bundle, as ps shows Electron's.)
  const helper = path.join(bundle, 'Contents', 'Frameworks', 'Hello Helper.app', 'Contents', 'MacOS', 'Hello Helper');
  const idle = path.join(dir, 'idle.js');
  fs.writeFileSync(idle, 'setInterval(() => {}, 1000);\n');
  const main = path.join(dir, 'main.js');
  fs.writeFileSync(main, `require('node:child_process').spawn(process.execPath, [${JSON.stringify(idle)}, '--type=renderer'], { argv0: ${JSON.stringify(helper)}, stdio: 'ignore' }); setInterval(() => {}, 1000);\n`);
  // (Started by a process that ends at once, as launchd's are: one this test starts sits inside the tree of what runs
  // the tests, the terminal's, which the list does not split.)
  const exe = path.join(bundle, 'Contents', 'MacOS', 'Hello');
  const launch = `const c = require('node:child_process').spawn(process.execPath, [${JSON.stringify(main)}], { argv0: ${JSON.stringify(exe)}, detached: true, stdio: 'ignore' }); c.unref(); process.stdout.write(String(c.pid));`;
  const appPid = Number(execFileSync(process.execPath, ['-e', launch], { encoding: 'utf8' }));
  let runPid = 0;
  let child = null;
  try {
    const listed = await until(() => ui.findTrees(execFileSync('/bin/ps', ['-axww', '-o', 'pid=,ppid=,rss=,command='], { encoding: 'utf8' })).find((t) => t.pid === appPid && t.processes === 2), 10000);
    assert.equal(listed && listed.kind, 'electron', 'the fake app listed as Electron, its helper in its tree');
    // (Then its output: a line clicked, another shift-clicked, ⌘C; ⌘A; Copy all pressed, its card redrawn before the
    // release (a run writing lines redraws it many times a second), as the page's own handlers take them.)
    const steps = [
      { inputs: [{ type: 'unbound', pid: appPid }, { type: 'setting', id: 'zoom', value: '125' }], wait: 800 },
      { inputs: ['enter'], until: 'running' },
      { page: { logClick: { at: 0 } }, wait: 400 },
      { page: { logClick: { at: 2, shift: true } }, wait: 400 },
      { page: { logKey: 'c' }, wait: 400 },
      { page: { logKey: 'a' }, wait: 400 },
      { page: { pressRedrawn: '[data-logcopy="all"]' }, wait: 400 },
      { page: { mark: '.run .head b, [data-logcopy="all"], .log[data-log] .ln' }, wait: 2500 },
    ];
    child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(ROOT, 'tools', 'scalpel-window'), '--every', '1'], {
      env: { ...process.env, SCALPEL_WINDOW_TEST: JSON.stringify(steps), UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_BRIDGE_CHECK: '0', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden' },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (c) => (stdout += c));
    child.stderr.on('data', (c) => (stderr += c));
    const code = await new Promise((resolve) => child.on('exit', resolve));
    const line = stdout.split('\n').find((l) => l.startsWith('SCALPEL-WINDOW '));
    assert.ok(line, `no report; stdout:\n${stdout}\nstderr:\n${stderr}`);
    const [list, confirm, compared, clicked, ranged, copied, all, copiedAll, kept] = JSON.parse(line.slice('SCALPEL-WINDOW '.length));
    assert.ok(list.unboundButtons >= 1, JSON.stringify(list));
    assert.equal(confirm.screen, 'unbound', JSON.stringify(confirm));
    assert.match(confirm.caution, /not the best way to optimize an application/);
    assert.match(confirm.caution, /Froglet/);
    assert.equal(confirm.start, true, 'its bundle read: it can start');
    assert.deepEqual(confirm.settings, { rows: 17, changed: 1, passes: '--zoom 125' }, 'its settings drawn, the one chosen');
    assert.equal(compared.screen, 'compare', JSON.stringify(compared));
    assert.equal(compared.run.phase, 'running', JSON.stringify(compared));
    assert.equal(compared.run.settings, '--zoom 125');
    runPid = compared.run.pid;
    assert.ok(compared.compared && compared.compared[1] >= 2, `the run's tree, its window in it: ${JSON.stringify(compared.compared)}`);
    // (Its output drawn a line a row, numbered from 0 since the run started; picked by the page's clicks and keys;
    // copied, the window's clipboard left alone in a test: its copies written out.)
    assert.ok(compared.run.log >= 3 && clicked.run.drawn === clicked.run.log, JSON.stringify(clicked.run));
    assert.deepEqual([clicked.run.picked, ranged.run.picked], [[0], [0, 1, 2]]);
    assert.equal(all.run.picked.length, all.run.drawn);
    const copies = stdout.split('\n').filter((l) => l.startsWith('SCALPEL-WINDOW-COPY ')).map((l) => JSON.parse(l.slice('SCALPEL-WINDOW-COPY '.length)));
    assert.equal(copies.length, 2, stdout);
    assert.equal(copies[0].split('\n').length, 3);
    assert.ok(copies[1].startsWith(copies[0]) && copies[1].split('\n').length === all.run.log, copies[1]);
    // (Each copy said in the log's head, where the hint was, until other lines are picked; no banner above the page,
    // which would have pushed the button just clicked from under the pointer.)
    const said = (r) => [r.message, r.run.note, r.run.banner];
    assert.deepEqual([said(copied), said(all), said(copiedAll)], [['copied 3 lines', 'copied 3 lines', null], [null, null, null], [`copied ${copiedAll.run.log} lines`, `copied ${copiedAll.run.log} lines`, null]]);
    // (Its output drawn apart from the screen: the card around it drawn anew at each sample (one a second here), its
    // title with it, the box, its head's buttons and its lines kept, the same nodes.)
    assert.equal(kept.run.marked.includes('b'), false, `no sample redrew the card: the test proves nothing (${kept.run.marked})`);
    assert.ok(kept.run.marked.includes('copy-all') && kept.run.marked.filter((m) => m === 'line').length >= 3, String(kept.run.marked));
    assert.equal(code, 0, stderr);
    // (Quitting the window stopped the run: its processes and its folder gone.)
    assert.ok(await until(() => !alive(runPid), 5000), `the run ${runPid} still alive`);
    assert.equal(fs.existsSync(compared.run.dir), false, 'its scratch folder deleted');
  } finally {
    if (child && child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
    killGroup(appPid);
    killGroup(runPid);
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("the unbound effect: a start that throws is said as the effect's error", async () => {
  const start = unbound.start;
  unbound.start = async () => {
    throw new Error('no room for the run');
  };
  let timer;
  try {
    // (A timer keeps the loop alive: an error never said fails here rather than ending the run quietly.)
    const said = await new Promise((resolve, reject) => {
      timer = setTimeout(() => reject(new Error('nothing was said')), 2000);
      ui.perform({ kind: 'unbound', id: 9, pid: 1, bundle: '/nowhere/Fake.app' }, resolve);
    });
    assert.deepEqual(said, { type: 'error', effect: 'unbound', message: 'unbound: no room for the run' });
  } finally {
    clearTimeout(timer);
    unbound.start = start;
  }
});
