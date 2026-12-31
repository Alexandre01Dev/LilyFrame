'use strict';
// `app.requestSingleInstanceLock()`: of the starts of an app on one profile one is alone, the others are told no and what they
// were started with is heard (`second-instance`); one that was killed leaves the profile to the next. In real processes.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..');
const APP = path.join(__dirname, 'fixtures', 'single-instance');
const LIB = path.join(ROOT, 'lib', 'electron', 'single-instance.cjs');
const { LOCK } = require(LIB);

const within = async (run) => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'single-instance-'));
  try {
    return await run(profile);
  } finally {
    fs.rmSync(profile, { recursive: true, force: true });
  }
};
/** The app started on `profile`: `line(what)`, its next line that starts so; `ended`, its end. */
function start(profile, name, args = [], env = {}) {
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), APP, ...args], { env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', SINGLE_PROFILE: profile, SINGLE_NAME: name, ...env }, stdio: ['ignore', 'pipe', 'pipe'], cwd: ROOT });
  const lines = [], waiting = [];
  let rest = '', err = '';
  child.stderr.on('data', (d) => (err += d));
  child.stdout.on('data', (d) => {
    const parts = (rest + d).split('\n');
    rest = parts.pop();
    lines.push(...parts);
    for (const look of waiting.splice(0)) look();
  });
  const ended = new Promise((resolve) => child.on('exit', (code, signal) => resolve(signal || code)));
  const line = (what) => new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`no ${what} from ${name}: ${lines.join(' / ')} ${err}`)), 15000);
    const look = () => {
      const i = lines.findIndex((l) => l.startsWith(what));
      if (i < 0) return waiting.push(look);
      clearTimeout(timer);
      resolve(lines.splice(i, 1)[0]);
    };
    look();
  });
  return { child, line, ended };
}

test('the first has the lock; another is told no at once, and what it was started with is heard', () => within(async (profile) => {
  const first = start(profile, 'first', ['first']);
  assert.match(await first.line('LOCK'), /^LOCK true true /);
  for (const name of ['second', 'third']) {
    const other = start(profile, name, ['--open', `a file ${name}`]);
    assert.match(await other.line('LOCK'), /^LOCK false false /);
    assert.equal(await other.ended, 0);
    assert.deepEqual(JSON.parse((await first.line('SECOND')).slice(7)), { argv: ['--open', `a file ${name}`], cwd: ROOT, data: { from: name, when: [1, { two: 'é' }] }, ready: true });
  }
  start(profile, 'last', ['quit']);
  assert.equal(await first.ended, 0);
  assert.deepEqual(fs.readdirSync(profile).filter((n) => n.startsWith(LOCK)), [], 'nothing of it left');
}));

test('an app that was killed leaves its profile to the next one', () => within(async (profile) => {
  const first = start(profile, 'first');
  await first.line('LOCK true');
  first.child.kill('SIGKILL');
  assert.equal(await first.ended, 'SIGKILL');
  // (The launcher is the app's own process or its parent: the app itself is ended too.)
  const next = start(profile, 'next');
  await next.line('LOCK true');
  start(profile, 'last', ['quit']);
  assert.equal(await next.ended, 0);
}));

test('an app that relaunches itself is alone again', () => within(async (profile) => {
  const log = path.join(profile, 'log');
  const first = start(profile, 'first', ['first'], { SINGLE_LOG: log });
  await first.line('LOCK true');
  start(profile, 'asks', ['relaunch'], { SINGLE_LOG: log });
  assert.equal(await first.ended, 0);
  const said = () => fs.readFileSync(log, 'utf8').trim().split('\n');
  for (let i = 0; i < 200 && said().length < 3; i++) await new Promise((ok) => setTimeout(ok, 50));
  assert.deepEqual(said(), ['first true', 'asks false', 'again true']);
  for (let i = 0; i < 200 && fs.existsSync(path.join(profile, LOCK)); i++) await new Promise((ok) => setTimeout(ok, 50));
}));

test('of several starts at once one alone has the lock, whatever an app that was killed left', () => within(async (root) => {
  const ROUNDS = 45, STARTS = 5;
  for (let r = 0; r < ROUNDS; r++) {
    fs.mkdirSync(path.join(root, `${r}`));
    // (Nobody's number; one that was killed as it wrote it.)
    if (r % 3) fs.writeFileSync(path.join(root, `${r}`, LOCK), r % 3 === 1 ? JSON.stringify({ pid: 9999999, since: 1 }) : '');
  }
  const at = Date.now() + 1500;
  const script = `const { SingleInstance } = require(${JSON.stringify(LIB)}); const out = [];
    for (let r = 0; r < ${ROUNDS}; r++) { while (Date.now() < ${at} + r * 40); out.push(new SingleInstance(${JSON.stringify(root)} + '/' + r, () => {}).request({ argv: [], cwd: '' }) ? 1 : 0); }
    process.stdout.write(JSON.stringify(out) + '\\n'); process.stdin.resume();`;
  const all = await Promise.all(Array.from({ length: STARTS }, () => new Promise((resolve) => {
    const child = spawn(process.execPath, ['-e', script], { stdio: ['pipe', 'pipe', 'inherit'] });
    let text = '';
    child.stdout.on('data', (d) => { text += d; if (text.endsWith('\n')) resolve({ child, out: JSON.parse(text) }); });
  })));
  for (const { child } of all) child.kill();
  for (let r = 0; r < ROUNDS; r++) assert.equal(all.filter(({ out }) => out[r] === 1).length, 1, `round ${r}`);
}));

test('a live app is known from any time zone', { skip: process.platform !== 'darwin' }, () => within(async (profile) => {
  const first = start(profile, 'first');
  await first.line('LOCK true');
  const script = `const { SingleInstance } = require(${JSON.stringify(LIB)}); process.stdout.write(String(new SingleInstance(${JSON.stringify(profile)}, () => {}).request({ argv: ['quit'], cwd: '' })))`;
  assert.equal(spawnSync(process.execPath, ['-e', script], { encoding: 'utf8', env: { ...process.env, TZ: 'America/New_York' } }).stdout, 'false');
  assert.equal(await first.ended, 0);
}));
