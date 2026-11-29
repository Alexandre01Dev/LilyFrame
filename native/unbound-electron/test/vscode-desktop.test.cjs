'use strict';
// tools/vscode-desktop.sh: the app root it builds (links to VsCompiled's tree, node_modules a copy in a bundled one),
// and what it starts VS Code's desktop with. A transpiled app root runs in VS Code's development mode, a bundled (--min)
// one as VS Code's own builds run (packaged: UNBOUND_ELECTRON_PACKAGED); both keep everything in UNBOUND_VSCODE_DATA. UNBOUND_ELECTRON_CLI stands for
// unbound-electron here, and a fake VsCompiled's build/next/index.ts for VS Code's build: each prints what it was given.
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
  fs.writeFileSync(cli, 'echo "dev=${VSCODE_DEV-} env=${NODE_ENV-} packaged=${UNBOUND_ELECTRON_PACKAGED-} portable=${VSCODE_PORTABLE-}"; for a in "$@"; do echo "arg $a"; done\n');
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
    delete environment.UNBOUND_ELECTRON_PACKAGED;
    return spawnSync('bash', [SCRIPT, ...args], { encoding: 'utf8', env: environment });
  };
  return { dir, root, run };
}

test('a transpiled root runs in development mode, a bundled one packaged; the data stays in UNBOUND_VSCODE_DATA', { skip }, () => {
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
      assert.equal(lines[0], dev ? `dev=1 env=development packaged= portable=${dir}/data` : `dev= env= packaged=1 portable=${dir}/data`, name);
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
    assert.match(r.stdout, /^dev= env= packaged=1 /);
    assert.match(r.stdout, /arg .*\/unbound-electron\/vscode-desktop-min$/m);
    const usage = run([], {});
    assert.equal(usage.status, 2);
    assert.match(usage.stdout, /build --min/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("build: a transpiled root links VsCompiled's node_modules, a bundled one copies it (a link's real path leads out of the root)", { skip }, () => {
  const { dir, run } = setUp();
  try {
    const vsc = path.join(dir, 'VsCompiled');
    for (const f of ['package.json', 'product.json', 'extensions/e/package.json', 'resources/r.txt', 'node_modules/a/package.json', 'node_modules/b/index.js']) {
      fs.mkdirSync(path.dirname(path.join(vsc, f)), { recursive: true });
      fs.writeFileSync(path.join(vsc, f), '{}');
    }
    // (VS Code's build, called from its tree with --out relative to it: says what it was asked, writes out/main.js.)
    fs.mkdirSync(path.join(vsc, 'build', 'next'), { recursive: true });
    fs.writeFileSync(
      path.join(vsc, 'build', 'next', 'index.ts'),
      "const fs = require('fs'), path = require('path'); const out = path.resolve(process.argv[process.argv.indexOf('--out') + 1]);\n" +
        "fs.mkdirSync(out, { recursive: true }); fs.writeFileSync(path.join(out, 'main.js'), ''); console.log('asked: ' + process.argv.slice(2).join(' '));\n",
    );
    const env = (root) => ({ VSCOMPILED: vsc, UNBOUND_VSCODE_ROOT: root });

    const dev = path.join(dir, 'dev');
    const d = run(['build'], env(dev));
    assert.equal(d.status, 0, d.stderr);
    assert.match(d.stdout, /^asked: transpile --out \.\.\/dev\/out --exclude-tests$/m);
    for (const entry of ['package.json', 'product.json', 'node_modules', 'resources']) {
      assert.equal(fs.readlinkSync(path.join(dev, entry)), path.join(vsc, entry), entry);
    }
    // (The built-in extensions: a folder of the root's, each a link to VsCompiled's unless bundled: vscode-builtin-extensions.test.cjs.)
    assert.equal(fs.lstatSync(path.join(dev, 'extensions')).isDirectory(), true);
    assert.equal(fs.readlinkSync(path.join(dev, 'extensions', 'e')), path.join(vsc, 'extensions', 'e'));
    assert.match(d.stdout, /^built-in extensions: 0 bundled, 1 linked/m);
    assert.equal(fs.readFileSync(path.join(dev, 'unbound-build.txt'), 'utf8'), 'transpile\n');

    const min = path.join(dir, 'min');
    fs.mkdirSync(min);
    fs.symlinkSync(path.join(vsc, 'node_modules'), path.join(min, 'node_modules')); // (as an older build left it)
    const m = run(['build', '--min'], env(min));
    assert.equal(m.status, 0, m.stderr);
    assert.match(m.stdout, /^asked: bundle --minify --nls --target desktop --out \.\.\/min\/out$/m);
    assert.match(m.stdout, /built: .*\/min\/out \(bundle --minify --nls\)/);
    const modules = path.join(min, 'node_modules');
    assert.equal(fs.lstatSync(modules).isDirectory(), true);
    assert.equal(fs.realpathSync(path.join(modules, 'a', 'package.json')), path.join(min, 'node_modules', 'a', 'package.json'));
    assert.equal(fs.readlinkSync(path.join(min, 'extensions', 'e')), path.join(vsc, 'extensions', 'e'));
    // (A packaged VS Code's node_modules.asar and node_modules.asar.unpacked: links into the root's own copy.)
    for (const packed of ['node_modules.asar', 'node_modules.asar.unpacked']) {
      assert.equal(fs.readlinkSync(path.join(min, packed)), 'node_modules', packed);
      assert.equal(fs.realpathSync(path.join(min, packed, 'a', 'package.json')), path.join(min, 'node_modules', 'a', 'package.json'));
    }
    assert.equal(fs.existsSync(path.join(dev, 'node_modules.asar')), false, 'a transpiled root runs in development mode: none');

    // Built again: the copy is VsCompiled's as it is now, and nothing is left beside it.
    fs.rmSync(path.join(vsc, 'node_modules', 'b'), { recursive: true });
    fs.mkdirSync(path.join(vsc, 'node_modules', 'c'));
    fs.writeFileSync(path.join(vsc, 'node_modules', 'c', 'index.js'), '');
    const again = run(['build', '--min'], env(min));
    assert.equal(again.status, 0, again.stderr);
    assert.deepEqual(fs.readdirSync(modules).sort(), ['a', 'c']);
    assert.deepEqual(fs.readdirSync(min).filter((e) => e.startsWith('node_modules')).sort(), ['node_modules', 'node_modules.asar', 'node_modules.asar.unpacked']);

    // A transpiled build into that root keeps the copy (it works in development mode as well).
    const back = run(['build'], env(min));
    assert.equal(back.status, 0, back.stderr);
    assert.equal(fs.lstatSync(modules).isSymbolicLink(), false);
    assert.equal(fs.existsSync(path.join(modules, 'node_modules')), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
