'use strict';
// lib/bridge-check.cjs: a JS bridge older than unbound-electron is refused with the reason, before any window opens;
// one that lacks commits of the checkout it runs from (its build stamp) is a warning, and runs.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { BRIDGE_FEATURES, STAMP_MARKER, bridgeLacks, bridgeProblem, bridgeStamp, bridgeStampCheck, rebuildAdvice } = require('../lib/bridge-check.cjs');
const { bridgePath, REPO } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const DOM_JS = path.join(REPO, 'native', 'lilyframe-jsbridge', 'src', 'dom', 'js');
const temp = () => fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-bridge-check-')));

test("each feature's line is in the bridge's sources (a change to that line changes lib/bridge-check.cjs too)", { skip: !fs.existsSync(DOM_JS) && 'not in a LilyFrame checkout' }, () => {
  for (const f of BRIDGE_FEATURES) {
    const source = fs.readFileSync(path.join(DOM_JS, f.file), 'utf8');
    assert.ok(source.includes(f.text), `${f.file} no longer has the line of "${f.what}": ${f.text}`);
    // (In code: the bridge carries no comment.)
    const lines = source.split('\n').filter((l) => l.includes(f.text));
    assert.ok(lines.some((l) => !l.trimStart().startsWith('//')), `the line of "${f.what}" is in a comment, or on several`);
  }
});

// The checkout's history of the bridge's DOM sources (none in a shallow clone, or outside a checkout: those tests skip).
const DOM_JS_IN_GIT = 'native/lilyframe-jsbridge/src/dom/js';
const git = (...args) => spawnSync('git', ['-C', REPO, ...args], { encoding: 'utf8', maxBuffer: 1 << 26 });
const history = git('rev-parse', '--is-shallow-repository').stdout?.trim() === 'false' && fs.existsSync(DOM_JS);
/** A DOM source file as it was at `commit`, or null when it had none. */
const sourceAt = (commit, file) => {
  const r = git('show', `${commit}:${DOM_JS_IN_GIT}/${file}`);
  return r.status === 0 ? r.stdout : null;
};
/**
 * A stand-in for the bridge built at `commit`: every DOM source as it was then, each whole between bytes of no text, as
 * a build carries them (include_str!). A tar of them is that.
 */
const bridgeBuiltAt = (commit) => {
  const r = spawnSync('git', ['-C', REPO, 'archive', '--format=tar', commit, DOM_JS_IN_GIT], { maxBuffer: 1 << 26 });
  assert.equal(r.status, 0, `no DOM sources at ${commit}: ${r.stderr}`);
  return r.stdout;
};
/** What a bridge built at `commit` lacks: the features whose commit was not in its history. */
const lacked = new Map();
const lackedAt = (commit) => {
  if (!lacked.has(commit)) lacked.set(commit, BRIDGE_FEATURES.filter((f) => git('merge-base', '--is-ancestor', f.since, commit).status !== 0).map((f) => f.what));
  return lacked.get(commit);
};

test("each feature's line came with the commit it names: a bridge built just before it is refused", { skip: !history && 'not in a LilyFrame checkout with its history' }, () => {
  for (const f of BRIDGE_FEATURES) {
    const at = sourceAt(f.since, f.file);
    assert.ok(at !== null && at.includes(f.text), `"${f.what}": ${f.file} at ${f.since} has no line ${f.text}`);
    const before = sourceAt(`${f.since}^`, f.file);
    assert.ok(before === null || !before.includes(f.text), `"${f.what}": ${f.file} had its line before ${f.since} already, so a bridge without it would pass`);
  }
});

test('a bridge built on main just before round 5 (5835066b) is refused for what round 5 brought, one built with it is not', { skip: !history && 'not in a LilyFrame checkout with its history' }, () => {
  const dir = temp();
  try {
    // (Where a checkout builds it, for the advice: build it again there.)
    const crate = path.join(dir, 'LilyFrame', 'native', 'lilyframe-jsbridge');
    const release = path.join(crate, 'target', 'v8', 'release');
    fs.mkdirSync(release, { recursive: true });
    const before = path.join(release, 'liblilyframe_jsbridge.dylib');
    fs.writeFileSync(before, bridgeBuiltAt('5835066b^1'));
    const round5 = BRIDGE_FEATURES.filter((f) => ['22b960e2', 'd85e4870', '850b85bc', '6a05598c', '6b062b5c'].includes(f.since));
    assert.equal(round5.length, 5);
    const lacks = bridgeLacks(before).map((f) => f.what);
    assert.deepEqual(lacks, lackedAt('5835066b^1'));
    for (const f of round5) assert.ok(lacks.includes(f.what), `a bridge from before round 5 passes for "${f.what}"`);
    assert.ok(!lacks.includes('an import map a script inserts'), 'c3bcea4e was in it');
    const problem = bridgeProblem(before);
    assert.ok(problem.includes(`it lacks ${lacks.join('; ')} (LilyFrame 22b960e2, d85e4870, 850b85bc, 6a05598c, 6b062b5c`), problem);
    assert.ok(problem.includes(`Build it again from a current LilyFrame (cd ${crate} && `), problem);

    const merged = path.join(dir, 'merged.dylib');
    fs.writeFileSync(merged, bridgeBuiltAt('5835066b'));
    assert.deepEqual(bridgeLacks(merged).map((f) => f.what), lackedAt('5835066b'));
    for (const f of round5) assert.ok(!lackedAt('5835066b').includes(f.what), `"${f.what}" was in 5835066b`);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('compact DOM: the same lines are required, even across a header split, and malformed streams fail closed', () => {
  const dir = temp();
  try {
    const stamp = '4'.repeat(40);
    const pack = (text) => {
      const body = Buffer.from(text);
      const data = require('node:zlib').deflateRawSync(body);
      const header = Buffer.alloc(20);
      header.write('LFJS_DOM_v1\0');
      header.writeUInt32LE(data.length, 12);
      header.writeUInt32LE(body.length, 16);
      return Buffer.concat([header, data]);
    };
    const put = (name, block) => {
      const file = path.join(dir, name);
      fs.writeFileSync(file, Buffer.concat([Buffer.alloc(29), block, Buffer.from(STAMP_MARKER + stamp + '\0')]));
      return file;
    };
    const lines = BRIDGE_FEATURES.map((f) => f.text);
    const all = pack(lines.join('\n') + '\0');
    const bridge = put('all', all);
    assert.deepEqual(bridgeLacks(bridge, BRIDGE_FEATURES, 31), []);
    assert.equal(bridgeStamp(bridge, 31), stamp);
    assert.equal(bridgeProblem(bridge), null);
    const some = put('some', pack(lines.slice(1).join('\n') + '\0'));
    assert.deepEqual(bridgeLacks(some), [BRIDGE_FEATURES[0]]);
    assert.ok(bridgeProblem(some).includes(BRIDGE_FEATURES[0].what));
    const broken = [all.subarray(0, 16), all.subarray(0, -2), pack(lines.join('\n'))];
    for (const [at, value] of [[12, 0xffffffff], [16, 0xffffffff], [16, 16], [12, all.length - 19]]) {
      const bad = Buffer.from(all);
      bad.writeUInt32LE(value, at);
      broken.push(bad);
    }
    broken.forEach((block, i) => assert.deepEqual(bridgeLacks(put('bad' + i, block)), BRIDGE_FEATURES));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a bridge with every line, one without, one without some, and a line that straddles two chunks', () => {
  const dir = temp();
  try {
    const all = path.join(dir, 'new.dylib');
    const none = path.join(dir, 'old.dylib');
    const some = path.join(dir, 'some.dylib');
    const noise = Buffer.alloc(3000, 0xcf);
    fs.writeFileSync(all, Buffer.concat([noise, ...BRIDGE_FEATURES.flatMap((f) => [Buffer.from(f.text), noise])]));
    fs.writeFileSync(none, Buffer.concat([noise, Buffer.from('else addImportMap(N.string(id, 3));'), noise]));
    fs.writeFileSync(some, Buffer.concat([noise, Buffer.from(BRIDGE_FEATURES[1].text), noise]));
    assert.deepEqual(bridgeLacks(all), []);
    assert.deepEqual(bridgeLacks(none), BRIDGE_FEATURES);
    assert.deepEqual(bridgeLacks(some).map((f) => f.what), BRIDGE_FEATURES.filter((_, i) => i !== 1).map((f) => f.what));
    assert.equal(bridgeProblem(all), null);

    // Chunks of 1000 bytes: the first line starts at 3000 - 10, in one chunk, and ends in the next.
    const straddle = path.join(dir, 'straddle.dylib');
    const text = BRIDGE_FEATURES[0].text;
    fs.writeFileSync(straddle, Buffer.concat([Buffer.alloc(2990, 0), Buffer.from(text), Buffer.alloc(2000, 0)]));
    assert.deepEqual(bridgeLacks(straddle, [BRIDGE_FEATURES[0]], 1000), []);
    assert.deepEqual(bridgeLacks(straddle, [BRIDGE_FEATURES[1]], 1000), [BRIDGE_FEATURES[1]]);

    // What is said: the file, when it was built, what it lacks, since when, and what to do.
    const problem = bridgeProblem(none);
    assert.match(problem, new RegExp(`the JS bridge ${none.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} \\(built \\d{4}-\\d\\d-\\d\\d \\d\\d:\\d\\d UTC\\)`));
    assert.ok(problem.includes(`lacks ${BRIDGE_FEATURES.map((f) => f.what).join('; ')} (LilyFrame ${[...new Set(BRIDGE_FEATURES.map((f) => f.since))].join(', ')})`), problem);
    assert.match(problem, /lacks an import map a script inserts; MessagePorts transferred by window\.postMessage; blob: and data: modules; relList\.supports\(\) answering Chromium's rel keywords; /);
    assert.match(problem, /\(LilyFrame c3bcea4e, 22b960e2, d85e4870, 850b85bc, 6a05598c, 6b062b5c/);
    assert.match(problem, /Make this unbound_electron package again/);
    assert.match(problem, /FROG_JSBRIDGE/);

    // A checkout's bridge: build it again there.
    const checkout = path.join(dir, 'LilyFrame', 'native', 'lilyframe-jsbridge', 'target', 'release');
    fs.mkdirSync(checkout, { recursive: true });
    fs.copyFileSync(none, path.join(checkout, 'liblilyframe_jsbridge_v8.dylib'));
    assert.match(
      bridgeProblem(path.join(checkout, 'liblilyframe_jsbridge_v8.dylib')),
      new RegExp(`Build it again from a current LilyFrame \\(cd ${path.join(dir, 'LilyFrame', 'native', 'lilyframe-jsbridge').replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} && cargo build --release --lib --features v8 --target-dir target/v8`),
    );
    assert.equal(bridgeProblem(path.join(dir, 'nowhere.dylib')), null);
    assert.equal(bridgeProblem(null), null);

    // With a V8 library already there: the one this platform's build takes. On macOS on ARM64 the pointer-compression
    // library and its binding, never the full-pointer one rusty_v8 built in gn_out (a bridge without its cage).
    const crate = path.join(dir, 'LilyFrame', 'native', 'lilyframe-jsbridge');
    const bridge = path.join(checkout, 'liblilyframe_jsbridge_v8.dylib');
    const gn = path.join(crate, 'target', 'release', 'gn_out', 'obj');
    fs.mkdirSync(gn, { recursive: true });
    fs.writeFileSync(path.join(gn, 'librusty_v8.a'), '');
    assert.match(rebuildAdvice(bridge, 'linux', 'x64'), new RegExp(`&& RUSTY_V8_ARCHIVE=${path.join(gn, 'librusty_v8.a').replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} cargo build`));
    assert.match(rebuildAdvice(bridge, 'darwin', 'arm64'), /&& cargo build/, 'no gn_out library on macOS on ARM64');
    const ptrcomp = path.join(crate, 'target', 'rusty_v8_ptrcomp');
    fs.mkdirSync(ptrcomp, { recursive: true });
    fs.writeFileSync(path.join(ptrcomp, 'librusty_v8_ptrcomp_release_aarch64-apple-darwin.a.gz'), '');
    assert.match(rebuildAdvice(bridge, 'darwin', 'arm64'), /&& cargo build/, 'a library without its binding is not taken');
    fs.writeFileSync(path.join(ptrcomp, 'src_binding_ptrcomp_release_aarch64-apple-darwin.rs'), '');
    const advice = rebuildAdvice(bridge, 'darwin', 'arm64');
    assert.ok(advice.includes(`RUSTY_V8_ARCHIVE=${path.join(ptrcomp, 'librusty_v8_ptrcomp_release_aarch64-apple-darwin.a.gz')} RUSTY_V8_SRC_BINDING_PATH=${path.join(ptrcomp, 'src_binding_ptrcomp_release_aarch64-apple-darwin.rs')} cargo build`), advice);
    assert.ok(!advice.includes('gn_out'), advice);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('unbound-electron refuses an old bridge before the app starts, and UNBOUND_ELECTRON_BRIDGE_CHECK=0 runs on it anyway', () => {
  const dir = temp();
  try {
    const old = path.join(dir, 'old.dylib');
    fs.writeFileSync(old, 'a bridge from before c3bcea4e');
    const main = path.join(dir, 'main.js');
    fs.writeFileSync(main, "console.log('the app ran'); process.exit(0);\n");
    const run = (extra) =>
      spawnSync(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), main], {
        encoding: 'utf8',
        // (No app bundle: this app is named after its scratch folder, and a bundle for it would outlive the folder.)
        env: { ...process.env, FROG_JSBRIDGE: old, UNBOUND_ELECTRON_APP_BUNDLE: '0', ...extra },
        timeout: 30000,
      });
    const refused = run({});
    assert.equal(refused.status, 1, refused.stdout + refused.stderr);
    assert.match(refused.stderr, /^unbound-electron: the JS bridge .*old\.dylib .* is older than this unbound-electron/m);
    assert.doesNotMatch(refused.stdout, /the app ran/);
    const anyway = run({ UNBOUND_ELECTRON_BRIDGE_CHECK: '0' });
    assert.equal(anyway.status, 0, anyway.stderr);
    assert.match(anyway.stdout, /the app ran/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('make-package refuses to carry an old bridge', () => {
  const dir = temp();
  try {
    const { filesFor, platform } = require('../lib/froglight.cjs');
    const files = {};
    for (const [kind, name] of Object.entries(filesFor(platform()))) {
      files[kind] = path.join(dir, `${kind}-${name}`);
      fs.writeFileSync(files[kind], `fake ${kind}`);
    }
    // (A Mach-O header: a library, not a test's stand-in, but one without the lines.)
    fs.writeFileSync(files.bridge, Buffer.concat([Buffer.from([0xcf, 0xfa, 0xed, 0xfe]), Buffer.alloc(4096)]));
    const out = path.join(dir, 'unbound_electron');
    const r = spawnSync(process.execPath, [path.join(ROOT, 'tools', 'make-package.cjs'), '--out', out, '--froglight', files.froglight, '--engine', files.engine, '--bridge', files.bridge, '--no-node', '--no-bundle'], { encoding: 'utf8' });
    assert.notEqual(r.status, 0, r.stdout);
    assert.match(r.stderr, /make-package: the JS bridge .* is older than this unbound-electron: .* or name another with --bridge\.$/m);
    assert.equal(fs.existsSync(path.join(out, 'native')), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('the bridge unbound-electron would use here has what its windows need', { skip: !bridgePath() && 'no JS bridge built' }, () => {
  assert.equal(bridgeProblem(bridgePath()), null);
});

// The build stamp (bridgeStamp, bridgeStampCheck): stand-in bridges carrying the marker and a stamp, and a checkout of
// the tests' own, made here, whose commits their stamps name.
const hasGit = spawnSync('git', ['--version']).status === 0;
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const FAR = '0123456789abcdef0123456789abcdef01234567';

/** A stand-in bridge with every feature's line (so that only its stamp is in question) and `stamp` (none when null). */
const stampedBridge = (file, stamp, raw) => {
  const noise = Buffer.alloc(3000, 0xcf);
  const parts = [noise, ...BRIDGE_FEATURES.flatMap((f) => [Buffer.from(f.text), noise])];
  if (stamp !== null) parts.push(Buffer.from(raw ?? `${STAMP_MARKER}${stamp}\0`, 'latin1'), noise);
  fs.writeFileSync(file, Buffer.concat(parts));
  return file;
};

/**
 * A checkout of the tests' own: a change of native/lilyframe-jsbridge, one of another folder, then seven of
 * native/lilyframe-jsbridge (the last with a long subject). Its commits oldest first ({ hash, short, subject }).
 */
function fakeCheckout(dir) {
  const repo = path.join(dir, 'checkout');
  fs.mkdirSync(path.join(repo, 'native', 'lilyframe-jsbridge', 'src'), { recursive: true });
  fs.mkdirSync(path.join(repo, 'other'));
  // (Nothing of the user's git configuration: no hooks, no signing, an identity of the tests'. An empty file of the
  // tests' own, not the null device, which Git for Windows cannot open as a configuration.)
  const empty = path.join(dir, 'empty.gitconfig');
  fs.writeFileSync(empty, '');
  const env = { ...process.env, GIT_CONFIG_GLOBAL: empty, GIT_CONFIG_NOSYSTEM: '1' };
  for (const name of ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE']) delete env[name];
  const g = (...args) => {
    const r = spawnSync('git', ['-C', repo, '-c', 'user.name=bridge-check test', '-c', 'user.email=test@example.invalid', '-c', 'commit.gpgsign=false', ...args], { encoding: 'utf8', env });
    assert.equal(r.status, 0, `git ${args.join(' ')}: ${r.stderr}`);
    return r.stdout.trim();
  };
  g('init', '-q');
  const commits = [];
  const commit = (file, subject) => {
    fs.appendFileSync(path.join(repo, file), `${subject}\n`);
    g('add', '--', file);
    g('commit', '-q', '-m', subject);
    commits.push({ hash: g('rev-parse', 'HEAD'), short: g('rev-parse', '--short', 'HEAD'), subject });
  };
  commit('native/lilyframe-jsbridge/src/a.rs', 'jsbridge: the first change');
  commit('other/b.txt', 'other: not a change of the bridge');
  for (let i = 2; i <= 8; i++) {
    commit('native/lilyframe-jsbridge/src/a.rs', `jsbridge: change ${i}${i === 8 ? ', whose subject is long enough to be cut short in the warning' : ''}`);
  }
  return { repo, commits };
}

/** The tests' checkout, made once for them all (and removed after them). */
let made;
const checkout = () => (made ??= fakeCheckout(temp()));
test.after(() => made && fs.rmSync(path.dirname(made.repo), { recursive: true, force: true }));

test('the build stamp is read from the bridge in the same pass as its lines: each form, none, a malformed one, across chunks', () => {
  const dir = temp();
  try {
    const at = (name, stamp, raw) => stampedBridge(path.join(dir, `${name}.dylib`), stamp, raw);
    assert.equal(bridgeStamp(at('commit', FAR)), FAR);
    assert.deepEqual(bridgeLacks(path.join(dir, 'commit.dylib')), [], 'its lines are found with it');
    assert.equal(bridgeStamp(at('dirty', `${FAR}-dirty`)), `${FAR}-dirty`);
    assert.equal(bridgeStamp(at('unknown', 'unknown')), 'unknown');
    assert.equal(bridgeStamp(at('none', null)), null);
    // A stamp of neither form, or without its NUL, is unknown.
    assert.equal(bridgeStamp(at('neither', 'not-a-commit')), 'unknown');
    assert.equal(bridgeStamp(at('upper', FAR.toUpperCase())), 'unknown');
    assert.equal(bridgeStamp(at('endless', '', `${STAMP_MARKER}${'a'.repeat(200)}`)), 'unknown');

    // Chunks of 1000 bytes: a marker that starts 10 bytes before a chunk's end; a marker whole in the chunk whose stamp
    // ends in the next one; and one at the file's very end.
    const straddle = path.join(dir, 'straddle.dylib');
    fs.writeFileSync(straddle, Buffer.concat([Buffer.alloc(990, 0), Buffer.from(`${STAMP_MARKER}${FAR}\0`), Buffer.alloc(2000, 0)]));
    assert.equal(bridgeStamp(straddle, 1000), FAR);
    const split = path.join(dir, 'split.dylib');
    fs.writeFileSync(split, Buffer.concat([Buffer.alloc(1000 - STAMP_MARKER.length - 20, 0), Buffer.from(`${STAMP_MARKER}${FAR}\0`), Buffer.alloc(2000, 0)]));
    assert.equal(bridgeStamp(split, 1000), FAR);
    const last = path.join(dir, 'last.dylib');
    fs.writeFileSync(last, Buffer.concat([Buffer.alloc(1990, 0), Buffer.from(`${STAMP_MARKER}${FAR}-dirty\0`)]));
    assert.equal(bridgeStamp(last, 1000), `${FAR}-dirty`);
    const cut = path.join(dir, 'cut.dylib');
    fs.writeFileSync(cut, Buffer.concat([Buffer.alloc(1990, 0), Buffer.from(`${STAMP_MARKER}${FAR.slice(0, 20)}`)]));
    assert.equal(bridgeStamp(cut, 1000), 'unknown');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a bridge stamped with the checkout's last change of the bridge passes; one behind warns with how many and their subjects; a dirty one warns", { skip: !hasGit && 'no git' }, () => {
  const dir = temp();
  try {
    const { repo, commits } = checkout();
    const check = (name, stamp) => bridgeStampCheck(stampedBridge(path.join(dir, `${name}.dylib`), stamp), { repo });
    const advice = `It runs. To build one from this checkout: cd ${path.join(repo, 'native', 'lilyframe-jsbridge')} && `;

    assert.equal(check('current', commits[8].hash), null);

    const one = check('one', commits[7].hash);
    assert.equal(one.level, 'warn');
    assert.ok(one.text.includes(`lacks 1 commit of this checkout that touched native/lilyframe-jsbridge (${commits[8].short} jsbridge: change 8, whose subject`), one.text);
    assert.match(one.text, /…\)\. It runs\./, 'a long subject is cut short');
    assert.ok(!one.text.includes(commits[8].subject), one.text);
    assert.ok(one.text.includes(advice), one.text);

    // Newest first; the change of another folder is not counted.
    const two = check('two', commits[6].hash).text;
    assert.ok(two.includes(`lacks 2 commits of this checkout that touched native/lilyframe-jsbridge (${commits[8].short} jsbridge: change 8,`), two);
    assert.ok(two.includes(`; ${commits[7].short} jsbridge: change 7)`), two);
    const seven = check('seven', commits[0].hash).text;
    assert.ok(seven.includes('lacks 7 commits of this checkout'), seven);
    assert.ok(!seven.includes('other: not a change'), seven);
    assert.ok(seven.includes(`; ${commits[4].short} jsbridge: change 4; and 2 more)`), 'five subjects at most');

    const dirty = check('dirty', `${commits[8].hash}-dirty`);
    assert.equal(dirty.level, 'warn');
    assert.ok(dirty.text.includes(`was built from changes to native/lilyframe-jsbridge that were not committed, over ${commits[8].hash.slice(0, 8)}. It runs.`), dirty.text);
    assert.ok(!dirty.text.includes('lacks'), dirty.text);
    const both = check('both', `${commits[7].hash}-dirty`).text;
    assert.match(both, /lacks 1 commit of this checkout .*\), and was built from changes to native\/lilyframe-jsbridge that were not committed/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('what is not known is a note: no stamp, an unknown one, a commit the checkout does not have, no git; a package compares nothing', { skip: !hasGit && 'no git' }, () => {
  const dir = temp();
  try {
    const { repo, commits } = checkout();
    const bridge = (name, stamp) => stampedBridge(path.join(dir, `${name}.dylib`), stamp);
    const note = (r, why) => {
      assert.equal(r?.level, 'note', JSON.stringify(r));
      assert.match(r.text, new RegExp(`^whether the JS bridge ${escape(dir + path.sep)}\\S+ lacks commits of this checkout is not known: ${why}`));
    };
    note(bridgeStampCheck(bridge('none', null), { repo }), 'it carries no build stamp \\(it was built before bridges had one\\)$');
    note(bridgeStampCheck(bridge('unknown', 'unknown'), { repo }), 'its build stamp is unknown \\(it was built without git\\)$');
    note(bridgeStampCheck(bridge('far', FAR), { repo }), 'it was built from 01234567, a commit this checkout does not have$');
    // Dirty still warns, saying why the commits are not known.
    const farDirty = bridgeStampCheck(bridge('far-dirty', `${FAR}-dirty`), { repo });
    assert.equal(farDirty.level, 'warn');
    assert.ok(farDirty.text.includes('that were not committed, over 01234567 (it was built from 01234567, a commit this checkout does not have). It runs.'), farDirty.text);
    note(bridgeStampCheck(bridge('nogit', commits[0].hash), { repo, git: path.join(dir, 'no-such-git') }), `git is not found \\(${escape(path.join(dir, 'no-such-git'))}\\)$`);

    // A package (no checkout: no .git, or no native/lilyframe-jsbridge) and no bridge: nothing to say.
    const pkg = path.join(dir, 'package');
    fs.mkdirSync(path.join(pkg, 'native', 'lilyframe-jsbridge'), { recursive: true });
    assert.equal(bridgeStampCheck(path.join(dir, 'none.dylib'), { repo: pkg }), null);
    assert.equal(bridgeStampCheck(path.join(dir, 'none.dylib'), { repo: path.join(repo, 'other') }), null);
    assert.equal(bridgeStampCheck(path.join(dir, 'nowhere.dylib'), { repo }), null);
    assert.equal(bridgeStampCheck(null, { repo }), null);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('the git call is made once per checkout and commit', { skip: (!hasGit || process.platform === 'win32') && 'no git, or no shell script for one' }, () => {
  const dir = temp();
  try {
    const { repo, commits } = checkout();
    // (A git that counts its calls, then is git.)
    const calls = path.join(dir, 'calls');
    const counting = path.join(dir, 'counting-git');
    fs.writeFileSync(counting, `#!/bin/sh\necho call >> '${calls}'\nexec git "$@"\n`, { mode: 0o755 });
    const first = bridgeStampCheck(stampedBridge(path.join(dir, 'a.dylib'), commits[6].hash), { repo, git: counting });
    const again = bridgeStampCheck(stampedBridge(path.join(dir, 'b.dylib'), commits[6].hash), { repo, git: counting });
    assert.match(first.text, /lacks 2 commits/);
    assert.equal(again.text, first.text.replace('a.dylib', 'b.dylib'));
    assert.equal(fs.readFileSync(calls, 'utf8'), 'call\n');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('what a launch found is kept for the next: the same bridge is not read again, nor git asked again until HEAD moves', { skip: !hasGit && 'no git' }, () => {
  const dir = temp();
  try {
    // (A checkout of this test's own: it gets a commit.)
    const { repo, commits } = fakeCheckout(dir);
    const bridge = stampedBridge(path.join(dir, 'kept.dylib'), commits[6].hash);
    const when = 1.7e9;
    fs.utimesSync(bridge, when, when);
    const file = path.join(dir, 'cache', 'bridge-check.json');
    // (Each launch a process of its own, as unbound-electron's are.)
    const script = [
      `const c = require(${JSON.stringify(path.join(ROOT, 'lib', 'bridge-check.cjs'))});`,
      'const [file, bridge, repo, git] = process.argv.slice(1);',
      'const keep = c.rememberIn(file);',
      'const facts = { lacks: c.bridgeLacks(bridge).length, check: c.bridgeStampCheck(bridge, { repo, git }) };',
      'keep();',
      'console.log(JSON.stringify(facts));',
    ].join('\n');
    const launch = (git) => {
      const r = spawnSync(process.execPath, ['-e', script, file, bridge, repo, git], { encoding: 'utf8' });
      assert.equal(r.status, 0, r.stderr);
      return JSON.parse(r.stdout);
    };
    const first = launch('git');
    assert.equal(first.lacks, 0);
    assert.match(first.check.text, /lacks 2 commits/);
    // The same file, size and time with none of the lines, and no git: the next launch says what the first one found.
    fs.writeFileSync(bridge, Buffer.alloc(fs.statSync(bridge).size, 0xcf));
    fs.utimesSync(bridge, when, when);
    const nowhere = path.join(dir, 'no-such-git');
    assert.deepEqual(launch(nowhere), first);
    // HEAD moved: git is asked again (and is not there).
    const r = spawnSync('git', ['-C', repo, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'commit.gpgsign=false', 'commit', '-q', '--allow-empty', '-m', 'moved'], {
      encoding: 'utf8',
      env: { ...process.env, GIT_CONFIG_GLOBAL: path.join(dir, 'empty.gitconfig'), GIT_CONFIG_NOSYSTEM: '1' },
    });
    assert.equal(r.status, 0, r.stderr);
    assert.match(launch(nowhere).check.text, /git is not found/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('unbound-electron warns of a bridge that lacks commits of this checkout and runs the app; its note goes with UNBOUND_ELECTRON_QUIET=1', { skip: !history && 'not in a LilyFrame checkout with its history' }, () => {
  const dir = temp();
  try {
    // c3bcea4e touched the bridge, and the commits after it on the bridge's lines did too.
    const stale = stampedBridge(path.join(dir, 'stale.dylib'), git('rev-parse', 'c3bcea4e^{commit}').stdout.trim());
    const unstamped = stampedBridge(path.join(dir, 'unstamped.dylib'), null);
    const main = path.join(dir, 'main.js');
    fs.writeFileSync(main, "console.log('the app ran'); process.exit(0);\n");
    const run = (bridge, extra) =>
      spawnSync(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), main], {
        encoding: 'utf8',
        env: { ...process.env, FROG_JSBRIDGE: bridge, UNBOUND_ELECTRON_APP_BUNDLE: '0', UNBOUND_ELECTRON_QUIET: '', UNBOUND_ELECTRON_BRIDGE_CHECK: '', ...extra },
        timeout: 30000,
      });
    const warned = run(stale, {});
    assert.equal(warned.status, 0, warned.stderr);
    assert.match(warned.stdout, /the app ran/);
    assert.match(warned.stderr, /^unbound-electron: warning: the JS bridge \S*stale\.dylib lacks \d+ commits? of this checkout that touched native\/lilyframe-jsbridge \(/m);
    assert.match(run(stale, { UNBOUND_ELECTRON_QUIET: '1' }).stderr, /^unbound-electron: warning: /m, 'a warning is said when quiet too');
    assert.doesNotMatch(run(stale, { UNBOUND_ELECTRON_BRIDGE_CHECK: '0' }).stderr, /unbound-electron: warning/);

    const noted = run(unstamped, {});
    assert.equal(noted.status, 0, noted.stderr);
    assert.match(noted.stderr, /^unbound-electron: note: whether the JS bridge \S*unstamped\.dylib lacks commits of this checkout is not known: it carries no build stamp/m);
    const quiet = run(unstamped, { UNBOUND_ELECTRON_QUIET: '1' });
    assert.equal(quiet.status, 0, quiet.stderr);
    assert.doesNotMatch(quiet.stderr, /note:/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('make-package warns of a bridge that lacks commits of this checkout', { skip: !history && 'not in a LilyFrame checkout with its history' }, () => {
  const dir = temp();
  try {
    const { filesFor, platform } = require('../lib/froglight.cjs');
    const files = {};
    for (const [kind, name] of Object.entries(filesFor(platform()))) {
      files[kind] = path.join(dir, `${kind}-${name}`);
      fs.writeFileSync(files[kind], `fake ${kind}`);
    }
    // (A Mach-O header: a library, with every line, stamped with an old commit of the bridge's.)
    const body = stampedBridge(path.join(dir, 'body'), git('rev-parse', 'c3bcea4e^{commit}').stdout.trim());
    fs.writeFileSync(files.bridge, Buffer.concat([Buffer.from([0xcf, 0xfa, 0xed, 0xfe]), fs.readFileSync(body)]));
    const out = path.join(dir, 'unbound_electron');
    const r = spawnSync(process.execPath, [path.join(ROOT, 'tools', 'make-package.cjs'), '--out', out, '--froglight', files.froglight, '--engine', files.engine, '--bridge', files.bridge, '--no-node', '--no-bundle'], {
      encoding: 'utf8',
      env: { ...process.env, UNBOUND_ELECTRON_BRIDGE_CHECK: '' },
    });
    // (What follows, a package of fake files, is not this test's: only the warning before it.)
    assert.match(r.stderr, /^make-package: warning: the JS bridge \S+ lacks \d+ commits? of this checkout that touched native\/lilyframe-jsbridge /m);
    assert.doesNotMatch(r.stderr, /is older than this unbound-electron/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

// The bridges built in this checkout since bridges have a stamp (src/stamp.rs's first commit; every one when it has none).
const LIBRARY = process.platform === 'win32' ? 'lilyframe_jsbridge.dll' : process.platform === 'darwin' ? 'liblilyframe_jsbridge.dylib' : 'liblilyframe_jsbridge.so';
const stampsSince = (() => {
  const r = git('log', '--diff-filter=A', '--format=%ct', '-1', '--', 'native/lilyframe-jsbridge/src/stamp.rs');
  return r.status === 0 && r.stdout.trim() ? Number(r.stdout.trim()) * 1000 : 0;
})();
const builtHere = ['v8', 'release', 'bellard']
  .map((dir) => path.join(REPO, 'native', 'lilyframe-jsbridge', 'target', ...(dir === 'release' ? ['release'] : [dir, 'release']), LIBRARY))
  .filter((file) => fs.existsSync(file) && fs.statSync(file).mtimeMs > stampsSince);

test('a bridge built here since bridges have a stamp carries one, naming a commit of this checkout', { skip: builtHere.length === 0 && 'no JS bridge built here since then' }, () => {
  for (const bridge of builtHere) {
    const stamp = bridgeStamp(bridge);
    assert.ok(stamp !== null, `${bridge} carries no build stamp`);
    assert.match(stamp, /^(?:[0-9a-f]{40}(?:-dirty)?|unknown)$/, bridge);
    if (stamp !== 'unknown' && hasGit) assert.equal(git('cat-file', '-e', `${stamp.slice(0, 40)}^{commit}`).status, 0, `${bridge}: ${stamp} is no commit of this checkout`);
  }
});
