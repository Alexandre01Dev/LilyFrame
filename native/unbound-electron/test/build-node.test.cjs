'use strict';
// tools/build-node.sh, the smaller Node a package can carry, and make-package's --build-node, which runs it. A real
// build takes gigabytes and tens of minutes: here a fake Node source tree stands for one (its configure records what
// it was given and answers --help; its Makefile writes a node, and a libnode as a shared build has), so what is checked
// is what the script asks of Node's build and what it does with the result.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { platform, filesFor } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');
const SCRIPT = path.join(ROOT, 'tools', 'build-node.sh');
const MAKE = path.join(ROOT, 'tools', 'make-package.cjs');
const RID = platform();
const skip = process.platform === 'win32' ? 'a POSIX shell script' : false;

const temp = (name) => fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), `unbound-build-node-${name}-`)));

/** A fake Node source tree in `dir`: configure takes `offered` options (and --help lists them), make writes out/Release/. */
function fakeSource(dir, offered = ['--without-amaro']) {
  fs.mkdirSync(dir, { recursive: true });
  const known = ['--with-intl', '--without-npm', '--without-corepack', '--without-inspector', '--shared', ...offered];
  fs.writeFileSync(
    path.join(dir, 'configure'),
    '#!/bin/sh\n' +
      `if [ "$1" = --help ]; then printf '  %s\\n' ${known.map((o) => `'${o}'`).join(' ')}; exit 0; fi\n` +
      'echo "$*" >> configure.log\n',
  );
  fs.writeFileSync(
    path.join(dir, 'Makefile'),
    'all:\n' +
      '\tmkdir -p out/Release\n' +
      "\tprintf '#!/bin/sh\\necho fake node \"$$*\"\\n' > out/Release/node\n" +
      '\tchmod 755 out/Release/node\n' +
      "\tprintf 'fake libnode' > out/Release/libnode.147.dylib\n" +
      '\tln -sf libnode.147.dylib out/Release/libnode.dylib\n' +
      '\techo built >> make.log\n',
  );
  return dir;
}

function build(args, cwd) {
  const r = spawnSync('/bin/sh', [SCRIPT, ...args], { encoding: 'utf8', cwd });
  return { status: r.status, out: r.stdout, err: r.stderr };
}

/** The configure line a dry run would run. */
function configureLine(args) {
  const r = build([...args, '--dry-run']);
  assert.equal(r.status, 0, r.err);
  const line = r.out.split('\n').find((l) => l.startsWith('+ (cd ') && l.includes('./configure '));
  assert.ok(line, r.out);
  return line.replace(/^.*\.\/configure /, '').replace(/\)$/, '').trim().split(/\s+/);
}

test("the options asked of Node's configure: English ICU and no npm by default, the rest when asked for", { skip }, () => {
  const dir = temp('flags');
  try {
    const src = fakeSource(path.join(dir, 'node-src'));
    assert.deepEqual(configureLine(['--source', src]), ['--with-intl=small-icu', '--without-npm', '--without-corepack']);
    // No inspector: and amaro and sqlite too, where this configure offers them (this one offers amaro only).
    assert.deepEqual(configureLine(['--source', src, '--no-inspector']), ['--with-intl=small-icu', '--without-npm', '--without-corepack', '--without-inspector', '--without-amaro']);
    assert.deepEqual(configureLine(['--source', src, '--intl', 'none', '--shared']), ['--with-intl=none', '--without-npm', '--without-corepack', '--shared']);
    assert.deepEqual(configureLine(['--source', src, '--intl', 'full-icu']).slice(0, 1), ['--with-intl=full-icu']);
    // Node 26's configure has no --without-corepack (corepack is left out unless asked): not passed to it.
    const node26 = fakeSource(path.join(dir, 'node-src-26'), ['--with-corepack']);
    fs.writeFileSync(path.join(node26, 'configure'), fs.readFileSync(path.join(node26, 'configure'), 'utf8').replace(" '--without-corepack'", ''));
    assert.deepEqual(configureLine(['--source', node26]), ['--with-intl=small-icu', '--without-npm']);
    // Pointer compression, where this configure offers it; asked of one that does not, the build stops.
    const compressing = fakeSource(path.join(dir, 'node-src-compressing'), ['--experimental-enable-pointer-compression']);
    assert.deepEqual(configureLine(['--source', compressing, '--pointer-compression']).slice(-1), ['--experimental-enable-pointer-compression']);
    assert.equal(configureLine(['--source', compressing]).includes('--experimental-enable-pointer-compression'), false, 'off unless asked');
    const refused = build(['--source', src, '--pointer-compression', '--dry-run']);
    assert.equal(refused.status, 2);
    assert.match(refused.err, /no --experimental-enable-pointer-compression/);
    // A download is fetched and checked before anything else (nothing is fetched on a dry run).
    const r = build(['--download', 'v26.5.0', '--out', path.join(dir, 'out'), '--dry-run']);
    assert.equal(r.status, 0, r.err);
    assert.match(r.out, /curl -fsSL -o \S+\/download\/node-v26\.5\.0\.tar\.xz https:\/\/nodejs\.org\/dist\/v26\.5\.0\/node-v26\.5\.0\.tar\.xz/);
    assert.match(r.out, /SHASUMS256\.txt https:\/\/nodejs\.org\/dist\/v26\.5\.0\/SHASUMS256\.txt/);
    assert.match(r.out, /check node-v26\.5\.0\.tar\.xz's sum/);
    assert.equal(fs.existsSync(path.join(dir, 'out')), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('what build-node refuses, and why', { skip }, () => {
  const cases = [
    [[], /which Node\? --source/],
    [['--source', '/nowhere/at/all'], /\/nowhere\/at\/all: no such folder or tarball/],
    [['--source', '.', '--download', '26.5.0'], /--source or --download, not both/],
    [['--download', 'latest'], /--download takes a version such as 26\.5\.0/],
    [['--source', '.', '--intl', 'fr'], /--intl is one of small-icu, full-icu, none/],
    [['--source'], /--source needs a value/],
    [['--fast'], /unknown argument --fast/],
  ];
  for (const [args, message] of cases) {
    const r = build(args);
    assert.equal(r.status, 2, `${args.join(' ')}: ${r.out}`);
    assert.match(r.err, message, args.join(' '));
  }
  // A folder that is not Node's source.
  const dir = temp('refuse');
  try {
    const r = build(['--source', dir, '--out', path.join(dir, 'out')]);
    assert.equal(r.status, 2);
    assert.match(r.err, /has no configure: not Node's source/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a build: node copied out of the source tree, what it is recorded, the same build not done twice', { skip }, () => {
  const dir = temp('build');
  try {
    const src = fakeSource(path.join(dir, 'node-src'));
    const out = path.join(dir, 'out');
    const r = build(['--source', src, '--out', out]);
    assert.equal(r.status, 0, r.err);
    assert.equal(fs.readFileSync(path.join(out, 'node'), 'utf8'), '#!/bin/sh\necho fake node "$*"\n');
    assert.equal(fs.statSync(path.join(out, 'node')).mode & 0o777, 0o755);
    assert.equal(fs.readdirSync(out).some((f) => f.startsWith('libnode')), false, 'no libnode without --shared');
    assert.equal(fs.readFileSync(path.join(src, 'configure.log'), 'utf8'), '--with-intl=small-icu --without-npm --without-corepack\n');
    const record = fs.readFileSync(path.join(out, 'build-node.txt'), 'utf8').split('\n');
    assert.equal(record[0], `source ${src}`);
    assert.equal(record[1], 'flags --with-intl=small-icu --without-npm --without-corepack');
    assert.match(record[2], /^built \d{4}-\d\d-\d\dT/);
    assert.match(record[3], /^size node \d+$/);
    // The new node is asked what it is (this fake one just says so).
    assert.match(r.out, /fake node -p/);

    // Again: already built. With other options, or --force: built again.
    const again = build(['--source', src, '--out', out]);
    assert.equal(again.status, 0, again.err);
    assert.match(again.out, /is already built from/);
    assert.equal(fs.readFileSync(path.join(src, 'make.log'), 'utf8'), 'built\n');
    assert.equal(build(['--source', src, '--out', out, '--force']).status, 0);
    assert.equal(fs.readFileSync(path.join(src, 'make.log'), 'utf8'), 'built\nbuilt\n');

    // --shared: libnode beside node, the file itself rather than its link.
    const shared = build(['--source', src, '--out', out, '--shared']);
    assert.equal(shared.status, 0, shared.err);
    assert.equal(fs.lstatSync(path.join(out, 'libnode.147.dylib')).isSymbolicLink(), false);
    assert.equal(fs.readFileSync(path.join(out, 'libnode.147.dylib'), 'utf8'), 'fake libnode');
    assert.match(fs.readFileSync(path.join(out, 'build-node.txt'), 'utf8'), /^size libnode\.147\.dylib \d+$/m);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a tarball, unpacked into the output's src/ and kept for the next build", { skip }, () => {
  const dir = temp('tarball');
  try {
    fakeSource(path.join(dir, 'node-v26.5.0'));
    const tarball = path.join(dir, 'node-v26.5.0.tar.gz');
    const tar = spawnSync('tar', ['-czf', tarball, '-C', dir, 'node-v26.5.0'], { encoding: 'utf8' });
    assert.equal(tar.status, 0, tar.stderr);
    const out = path.join(dir, 'out');
    const r = build(['--source', tarball, '--out', out]);
    assert.equal(r.status, 0, r.err);
    assert.ok(fs.existsSync(path.join(out, 'src', 'configure')));
    assert.ok(fs.existsSync(path.join(out, 'src', 'out', 'Release', 'node')));
    assert.ok(fs.existsSync(path.join(out, 'node')));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('make-package --build-node: the Node built beside the package, and carried in native/<platform>/', { skip }, () => {
  const dir = temp('package');
  try {
    const src = fakeSource(path.join(dir, 'node-src'));
    const files = {};
    for (const [kind, name] of Object.entries(filesFor(RID))) {
      files[kind] = path.join(dir, `${kind}-${name}`);
      fs.writeFileSync(files[kind], `fake ${kind}`);
    }
    const out = path.join(dir, 'unbound_electron');
    // (A shell of the same name first in PATH: it notes what it is given and runs the system's. build-node.sh itself
    // must be run by /bin/sh, never by it.)
    const fake = path.join(dir, 'fake-bin');
    fs.mkdirSync(fake);
    fs.writeFileSync(path.join(fake, 'sh'), `#!/bin/sh\necho "$1" >> "${dir}/sh-ran"\nexec /bin/sh "$@"\n`, { mode: 0o755 });
    const env = { ...process.env, PATH: `${fake}${path.delimiter}${process.env.PATH}` };
    for (const v of ['UNBOUND_ELECTRON_FROGLIGHT', 'FROG_ENGINE', 'FROG_JSBRIDGE']) delete env[v];
    const r = spawnSync(process.execPath, [MAKE, '--out', out, '--froglight', files.froglight, '--engine', files.engine, '--bridge', files.bridge, '--build-node', src, '--no-bundle'], { encoding: 'utf8', env });
    assert.equal(r.status, 0, r.stderr);
    const ran = fs.existsSync(path.join(dir, 'sh-ran')) ? fs.readFileSync(path.join(dir, 'sh-ran'), 'utf8') : '';
    assert.doesNotMatch(ran, /build-node\.sh/, 'build-node.sh run by the sh of PATH');
    assert.match(r.stderr, /build-node: .*\.\/configure --with-intl=small-icu/);
    assert.ok(fs.existsSync(path.join(dir, 'node', 'node')), 'built in node/ beside the package');
    assert.equal(fs.readFileSync(path.join(out, 'native', RID, 'node'), 'utf8'), fs.readFileSync(path.join(dir, 'node', 'node'), 'utf8'));
    assert.match(r.stdout, /its own Node/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
