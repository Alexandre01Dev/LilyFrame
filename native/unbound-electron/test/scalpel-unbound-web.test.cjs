'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { EventEmitter } = require('node:events');
const { spawnSync } = require('node:child_process');
const { build, configuration } = require('../tools/scalpel-unbound-web.cjs');
const cli = require('../tools/scalpel-cli.cjs');

const page = 'https://example.com/';
const macOS = { skip: process.platform !== 'darwin' && 'macOS only' };

function fixture(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'scalpel-web-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const bin = path.join(dir, '.frog', 'bin');
  fs.mkdirSync(bin, { recursive: true });
  const tool = path.join(bin, 'unbound-web');
  fs.writeFileSync(tool, '#!' + process.execPath + '\n' + [
    "const fs = require('node:fs');",
    "if (process.env.PRIVATE_TOKEN || process.cwd() !== '/') process.exit(1);",
    'const output = process.argv[5];',
    "fs.mkdirSync(output + '/Contents', { recursive: true });",
    "fs.writeFileSync(output + '/Contents/Info.plist', JSON.stringify(process.argv.slice(2)));",
    "console.error('Warning: private script URL was omitted');",
    "if (process.argv.includes('--watch')) {",
    "  process.on('SIGTERM', () => { fs.writeFileSync(output + '.stopped', 'done'); process.exit(0); });",
    "  console.log(output); console.log('Unchanged'); console.log('Updated: ' + output);",
    "  setInterval(() => {}, 500);",
    "}",
  ].join('\n'), { mode: 0o755 });
  return { dir, bin, tool, env: { HOME: dir, PATH: '', PRIVATE_TOKEN: 'private' } };
}

test('only public HTTP(S) pages reach the picker, with no secrets in errors', async () => {
  const choose = () => assert.fail('unexpected save panel');
  const opts = { platform: 'darwin', env: { PATH: '.:relative/path' } };
  for (const url of ['file:///private', 'http:bad', 'https://a:b@example.com', page + '?access_token=private', page + '\n--output']) {
    const result = await build(url, choose, opts);
    assert.equal(result.error, 'usage');
    assert.doesNotMatch(result.message, /example\.com|private/);
  }
  assert.match((await build(page, choose, opts)).message, /Install unbound-web/);
  assert.equal((await build(page, choose, { platform: 'linux' })).error, 'unsupported');
  assert.throws(() => cli.parseCommand(['unbound-web', page]), /needs --output/);
});

test('cancel, bad extension, existing directory and broken symlink leave no changes', macOS, async (t) => {
  const { dir, env } = fixture(t);
  const attempt = (output) => build(page, (name) => {
    assert.equal(name, 'example.com.app');
    return output;
  }, { env });
  assert.deepEqual(await attempt(null), { canceled: true });
  assert.equal((await attempt(path.join(dir, 'Demo'))).error, 'usage');
  assert.equal((await attempt(path.join(dir, 'Demo\nTest.app'))).error, 'usage');
  const app = path.join(dir, 'Demo.app');
  const link = path.join(dir, 'Link.app');
  fs.mkdirSync(app);
  fs.symlinkSync(path.join(dir, 'absent'), link);
  assert.equal((await attempt(app)).error, 'file');
  assert.equal((await attempt(link)).error, 'file');
  assert.deepEqual(fs.readdirSync(app), []);
  assert.ok(fs.lstatSync(link).isSymbolicLink());
});

test('CLI resolves the installed tool, preserves separate arguments and returns only the new path as data', macOS, async (t) => {
  const { dir, env, bin, tool } = fixture(t);
  const output = path.join(dir, 'A & B; $(false).app');
  const url = page + '?lang=fr&sort=desc';
  const run = spawnSync(process.execPath, [path.join(__dirname, '../tools/scalpel.cjs'), 'unbound-web', url + '#private', '--output', output, '--format=json'], { env, encoding: 'utf8' });
  assert.equal(run.status, 0, run.stderr);
  assert.equal(JSON.parse(run.stdout).output, output);
  assert.doesNotMatch(run.stdout + run.stderr, /example\.com|#private|private script URL/);
  assert.equal(JSON.parse(run.stdout).omitted, true);
  assert.match(run.stderr, /Warning/);
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(output, 'Contents', 'Info.plist'))), ['clone', url, '--output', output, '--width', '1200', '--height', '800', '--js', 'none']);
  // Fallback through PATH. A zero exit without a bundle is still a failure.
  fs.writeFileSync(tool, '#!' + process.execPath + '\nconsole.error("private")\n');
  const result = await build(page, () => path.join(dir, 'Missing.app'), { env: { PATH: bin } });
  assert.equal(result.error, 'failed');
  assert.doesNotMatch(result.message, /private|Install unbound-web/);
});

test('settings default to no scripts or polling, with strict dimensions, names and engines', () => {
  const { name, width, height, js, watch, interval } = configuration({ url: page });
  assert.deepEqual({ name, width, height, js, watch, interval }, { name: '', width: 1200, height: 800, js: 'none', watch: false, interval: 60 });
  for (const settings of [
    { name: 'title\nbad' }, { name: '--watch' }, { name: 'a'.repeat(121) }, { name: {} },
    { width: null }, { width: '0' }, { height: '8193' }, { width: '1e2' }, { height: '20%' },
    { js: 'auto' }, { js: ['v8'] }, { js: 'V8' }, { output: '/tmp/other.app' }, { watch: 'true' },
    { watch: true, interval: 9 }, { watch: true, interval: 86401 }, { watch: true, interval: '1.5' },
  ]) assert.equal(configuration({ url: page, ...settings }).error, 'usage', JSON.stringify(settings));
  assert.throws(() => cli.parseCommand(['unbound-web', page, '--output', 'X.app', '--interval', '15']), /requires --watch/);
  for (const engine of ['none', 'quickjs', 'v8']) {
    const config = configuration({ url: page, js: engine, width: '1', height: 8192, watch: true, interval: '86400' });
    assert.deepEqual([config.js, config.width, config.height, config.interval], [engine, 1, 8192, 86400]);
  }
});

test('watch mode publishes changes, handles a stop and preserves the app', macOS, async (t) => {
  const { dir, env } = fixture(t);
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 5000);
  t.after(() => clearTimeout(timer));
  const output = path.join(dir, 'Site.app');
  const phases = [];
  const settings = { url: page, name: 'Demo / Version 2', width: '1000', height: 620, js: 'quickjs', watch: true, interval: 10 };
  let proposed;
  const result = await build(settings, (name) => { proposed = name; return output; }, {
    env, signal: controller.signal, notify(event) {
      phases.push(event.phase);
      if (event.phase === 'updated') controller.abort();
    },
  });
  assert.equal(proposed, 'Demo - Version 2.app');
  assert.deepEqual(phases.filter((phase) => phase !== 'warning'), ['created', 'unchanged', 'updated']);
  assert.deepEqual(result, { stopped: true, output, omitted: true });
  assert.ok(fs.existsSync(output + '.stopped'));
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(output, 'Contents', 'Info.plist'))),
    ['clone', page, '--output', output, '--name', settings.name, '--width', '1000', '--height', '620', '--js', 'quickjs', '--watch', '--interval', '10']);
});

const windowTest = {
  skip: process.platform !== 'darwin' || require('../tools/scalpel-ui.cjs').windowMissing().length > 0,
};

test('CLI forwards watch options, stops on Ctrl-C and prints one JSON document', macOS, async (t) => {
  const { dir, env } = fixture(t);
  const output = path.join(dir, 'CLI.app');
  const signals = new EventEmitter();
  const timer = setTimeout(() => signals.emit('SIGTERM'), 4000);
  t.after(() => clearTimeout(timer));
  let out = '', err = '';
  const status = await cli.main(['unbound-web', page, '--output', output, '--name', 'App title',
    '--js', 'v8', '--watch', '--interval=12', '--width=915', '--height', '645', '--format=json'], {
    m: { buildWeb: (settings, file, options) => build(settings, () => file, { ...options, env }) },
    signals,
    stdout: { write: (s) => { out += s; } },
    stderr: { write: (s) => { err += s; if (s.startsWith('updated ')) signals.emit('SIGINT'); } },
  });
  assert.equal(status, 0, err);
  assert.match(err, /updated /);
  assert.doesNotMatch(err + out, /example\.com|private script URL/);
  assert.deepEqual([JSON.parse(out).output, JSON.parse(out).stopped], [output, true]);
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(output, 'Contents', 'Info.plist'))),
    ['clone', page, '--output', output, '--name', 'App title', '--width', '915', '--height', '645', '--js', 'v8', '--watch', '--interval', '12']);
  assert.deepEqual(signals.eventNames(), []);
});
function windowReports(steps, env = {}) {
  const root = path.join(__dirname, '..');
  const run = spawnSync(process.execPath, [path.join(root, 'bin/unbound-electron.js'), path.join(root, 'tools/scalpel-window'), '--lang', 'fr'], {
    env: { ...process.env, SCALPEL_WINDOW_V3: '0', SCALPEL_WINDOW_TEST: JSON.stringify(steps),
      UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_BRIDGE_CHECK: '0', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '--hidden', UNBOUND_ELECTRON_TEST_DIALOG: 'cancel', ...env },
    encoding: 'utf8', timeout: 30000,
  });
  assert.equal(run.status, 0, run.stderr);
  const line = run.stdout.split('\n').find((l) => l.startsWith('SCALPEL-WINDOW '));
  assert.ok(line, run.stderr);
  return JSON.parse(line.slice('SCALPEL-WINDOW '.length));
}

test('the French panel shows safe defaults and errors, and closing resets script opt-in', windowTest, () => {
  const [before, after, configured, closed] = windowReports([
    { page: { webUrl: 'file:///private' }, wait: 500 },
    { page: { web: { js: 'v8', name: 'Example', width: 750, height: 600, watch: true } } },
    { page: { web: { close: true } } },
  ]);
  assert.ok(before.web.visible && !before.web.open);
  assert.ok(after.web.open && after.web.error && !after.web.busy);
  assert.match(after.web.status, /Saisis une URL/);
  assert.equal(after.web.settings, '1200 × 800 px · Sans scripts');
  assert.equal(configured.web.settings, '750 × 600 px · V8 · 60 s');
  assert.match(configured.web.summary, /site de confiance/);
  assert.deepEqual([closed.web.open, closed.web.engine, closed.web.watch], [false, 'none', false]);
});

test('the window stops its watcher on request and on quit, keeping both bundles', windowTest, (t) => {
  const { dir } = fixture(t);
  const output = path.join(dir, 'Watcher.app');
  const steps = [{ page: { web: { url: page, name: 'Watcher', js: 'v8', watch: true, submit: true } }, wait: 1100 }];
  const env = { HOME: dir, UNBOUND_ELECTRON_TEST_DIALOG: output };
  const [, active, stopped] = windowReports([...steps, { page: 'stop-web', wait: 500 }], env);
  assert.ok(active.web.busy, active.web.status);
  assert.match(stopped.web.status, /Surveillance arrêtée/);
  assert.ok(fs.existsSync(output + '.stopped'));
  const other = path.join(dir, 'On Quit.app');
  windowReports(steps, { ...env, UNBOUND_ELECTRON_TEST_DIALOG: other });
  assert.ok(fs.existsSync(other + '.stopped'));
  for (const app of [output, other]) assert.ok(fs.existsSync(path.join(app, 'Contents', 'Info.plist')));
});
