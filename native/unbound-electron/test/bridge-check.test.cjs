'use strict';
// lib/bridge-check.cjs: a JS bridge older than unbound-electron is refused with the reason, before any window opens.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { BRIDGE_FEATURES, bridgeLacks, bridgeProblem, rebuildAdvice } = require('../lib/bridge-check.cjs');
const { bridgePath, REPO } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const DOM_JS = path.join(REPO, 'native', 'lilyframe-jsbridge', 'src', 'dom', 'js');
const temp = () => fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-bridge-check-')));

test("each feature's line is in the bridge's sources (a change to that line changes lib/bridge-check.cjs too)", { skip: !fs.existsSync(DOM_JS) && 'not in a LilyFrame checkout' }, () => {
  for (const f of BRIDGE_FEATURES) {
    const source = fs.readFileSync(path.join(DOM_JS, f.file), 'utf8');
    assert.ok(source.includes(f.text), `${f.file} no longer has the line of "${f.what}": ${f.text}`);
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
    assert.match(problem, /lacks an import map a script inserts; MessagePorts transferred by window\.postMessage; blob: and data: modules; /);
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
