'use strict';
// tools/vscode-desktop.sh run: what it starts VS Code's desktop with. A transpiled app root runs in VS Code's
// development mode, a bundled (--min) one as VS Code's own builds run; both keep everything in UNBOUND_VSCODE_DATA.
// UNBOUND_ELECTRON_CLI stands for unbound-electron here: it prints what it was given.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const SCRIPT = path.join(__dirname, '..', 'tools', 'vscode-desktop.sh');
const skip = process.platform === 'win32' ? 'a bash script' : false;

function setUp() {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-vscode-desktop-')));
  const cli = path.join(dir, 'cli');
  fs.writeFileSync(cli, 'echo "dev=${VSCODE_DEV-} env=${NODE_ENV-} portable=${VSCODE_PORTABLE-}"; for a in "$@"; do echo "arg $a"; done\n');
  const root = (name, build) => {
    const r = path.join(dir, name);
    fs.mkdirSync(path.join(r, 'out'), { recursive: true });
    fs.writeFileSync(path.join(r, 'out', 'main.js'), '');
    if (build) fs.writeFileSync(path.join(r, 'unbound-build.txt'), `${build}\n`);
    return r;
  };
  const run = (args, env) => {
    const environment = { ...process.env, UNBOUND_ELECTRON_CLI: cli, UNBOUND_VSCODE_DATA: path.join(dir, 'data'), ...env };
    delete environment.VSCODE_DEV;
    delete environment.NODE_ENV;
    return spawnSync('bash', [SCRIPT, ...args], { encoding: 'utf8', env: environment });
  };
  return { dir, root, run };
}

test('a transpiled root runs in development mode, a bundled one not; the data stays in UNBOUND_VSCODE_DATA', { skip }, () => {
  const { dir, root, run } = setUp();
  try {
    for (const [name, build, dev] of [
      ['transpiled', 'transpile', true],
      ['older', null, true], // (built before unbound-build.txt: transpiled)
      ['bundled', 'bundle --minify --nls', false],
    ]) {
      const r = run(['run', '--disable-telemetry', '/some/folder'], { UNBOUND_VSCODE_ROOT: root(name, build) });
      assert.equal(r.status, 0, r.stderr);
      const lines = r.stdout.trim().split('\n');
      assert.equal(lines[0], dev ? `dev=1 env=development portable=${dir}/data` : `dev= env= portable=${dir}/data`, name);
      assert.deepEqual(lines.slice(1), [
        `arg ${dir}/${name}`,
        'arg --user-data-dir', `arg ${dir}/data/user-data`,
        'arg --extensions-dir', `arg ${dir}/data/extensions`,
        'arg --shared-data-dir', `arg ${dir}/data/shared-data`,
        'arg --disable-telemetry', 'arg /some/folder',
      ]);
    }
    // No output: build it first.
    const none = run(['run'], { UNBOUND_VSCODE_ROOT: path.join(dir, 'nothing') });
    assert.equal(none.status, 2);
    assert.match(none.stderr, /no desktop output in .*nothing: run '.*vscode-desktop\.sh build' first/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('run --min uses the bundled app root beside the transpiled one; no command prints the usage', { skip }, () => {
  const { dir, root, run } = setUp();
  try {
    const home = path.join(dir, 'home');
    root(path.join('home', 'Library', 'Caches', 'unbound-electron', 'vscode-desktop-min'), 'bundle --minify --nls');
    root(path.join('home', '.cache', 'unbound-electron', 'vscode-desktop-min'), 'bundle --minify --nls');
    const r = run(['run', '--min'], { HOME: home, XDG_CACHE_HOME: path.join(home, '.cache') });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /^dev= /);
    assert.match(r.stdout, /arg .*\/unbound-electron\/vscode-desktop-min$/m);
    const usage = run([], {});
    assert.equal(usage.status, 2);
    assert.match(usage.stdout, /build --min/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
