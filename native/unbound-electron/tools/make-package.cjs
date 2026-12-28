#!/usr/bin/env node
'use strict';
// node tools/make-package.cjs [--out <folder>] [--froglight <file>] [--engine <file>] [--bridge <file>]
//                             [--node <file> | --build-node <Node's source> | --no-node] [--icu en | lean | full]
//                             [--add <platform>=<folder>]…
//                             [--no-host] [--no-bundle] [--no-strip]
//
// Assembles unbound-electron as a Frog package, unbound_electron, which an Electron app's project installs with
// `frog add unbound_electron` (package/README.md). Then: `cd <out> && frog publish [--registry <url | folder>]`.
//
//   <out>/                              native/unbound-electron/target/unbound_electron by default
//     froglet.fletproj                  name, version (package.json's), and a `native` line per library and platform
//     unbound_electron.flet           the module `frog publish` compiles: the package's version
//     README.md  LICENSE  package.json
//     cli/unbound-electron                 the launcher (sh; unbound-electron.cmd on Windows): this machine's Node when it
//                                       is recent enough, else the package's own (a package leaves out folders named bin)
//     cli/unbound-electron.js              the runtime's entry point, for any Node 22.15 or later
//     lib/…                             the runtime
//     native/<platform>/                FrogLight, the engine and the JS bridge side by side, as FrogLight looks for them,
//                                       and a Node (node, node.exe) for machines without one; on macOS, Cocoa's addon
//                                       for the main process (unbound-cocoa.node, lib/cocoa.cjs), built here; on
//                                       Windows, the HandleScope addon (unbound-uv-scope.node, lib/uv-scope.cjs)
//
// This machine's builds are found as unbound-electron finds them (lib/froglight.cjs: UNBOUND_ELECTRON_FROGLIGHT, FROG_ENGINE and
// FROG_JSBRIDGE, else the checkout's release builds); --froglight, --engine and --bridge name them instead, --no-host
// leaves this platform out. --add <platform>=<folder> adds another platform's files, built there (`win-x64=C:/out`).
// The Node is the one running this script (--node names another, --no-node leaves it out): the launcher uses it only on
// a machine with no Node 22.15 or later of its own. --build-node builds one from Node's source (a folder or a tarball)
// with tools/build-node.sh's defaults (ICU's data in English, built in; that script says more), into node/ beside --out
// (target/node by default), where a later package finds it built. A Node linked to ICU's data library (Homebrew's) gets a smaller one
// (tools/slim-icu.cjs): --icu en (the default, 4 MB of 32: Intl in English only, as Node's small-icu), lean (25 MB:
// only what JavaScript can never reach is left out) or full (as it came).
// On macOS, the libraries they link outside the system (Homebrew's libpng and brotli for the engine, libnode and its
// libraries for Node) are copied beside them and pointed at @loader_path; then every Mach-O file is stripped of its
// debug and local symbols (strip -S -x: the exported ones stay, which N-API modules and FrogLight look up) and signed
// again (ad hoc). Linux builds strip unneeded ELF symbols from the host copies when strip is available.
// --no-bundle skips the libraries, --no-strip the stripping.

const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { froglightPath, enginePath, bridgePath, platform, filesFor } = require('../lib/froglight.cjs');
const { makeExecutable } = require('../lib/file-mode.cjs');
const { lilyframe } = require('../lib/lilyframe.cjs');
const slimIcu = require('./slim-icu.cjs');
const { bridgeProblem, bridgeStampCheck } = require('../lib/bridge-check.cjs');

const NAME = 'unbound_electron';
const ROOT = path.resolve(__dirname, '..');
const REPO = lilyframe(ROOT);
/** frog's limits on a package (Froglet.Packages FrogArchive): what it unpacks at most. */
const MAX_EXTRACTED = 200 * 1024 * 1024;
/** The launchers in cli/: the shell's and cmd's pick a Node, then start the runtime's entry point. */
const LAUNCHERS = ['unbound-electron', 'unbound-electron.cmd', 'unbound-electron.js'];
/** The package's own Node, in native/<platform>/. */
const nodeName = (rid) => (rid.startsWith('win-') ? 'node.exe' : 'node');

function parse(argv) {
  const options = { out: path.join(ROOT, 'target', NAME), add: [], host: true, bundle: true, strip: true, node: undefined, icu: 'en' };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const value = () => {
      if (i + 1 >= argv.length) throw new Error(`${a} needs a value`);
      return argv[++i];
    };
    if (a === '--out') options.out = path.resolve(value());
    else if (a === '--froglight') options.froglight = path.resolve(value());
    else if (a === '--engine') options.engine = path.resolve(value());
    else if (a === '--bridge') options.bridge = path.resolve(value());
    else if (a === '--node') options.node = path.resolve(value());
    else if (a === '--no-node') options.node = null;
    else if (a === '--build-node') options.buildNode = path.resolve(value());
    else if (a === '--icu') {
      options.icu = value();
      if (![...slimIcu.PROFILES, 'full'].includes(options.icu)) throw new Error(`--icu is one of ${[...slimIcu.PROFILES, 'full'].join(', ')}`);
    }
    else if (a === '--add') {
      const [rid, folder] = value().split(/=(.*)/s);
      if (!rid || !folder) throw new Error('--add takes <platform>=<folder>');
      options.add.push({ rid, folder: path.resolve(folder) });
    } else if (a === '--no-host') options.host = false;
    else if (a === '--no-bundle') options.bundle = false;
    else if (a === '--no-strip') options.strip = false;
    else if (a === '--help' || a === '-h') options.help = true;
    else throw new Error(`unknown argument ${a}`);
  }
  return options;
}

/** The folder is made anew; only an empty one or a package this script made is ever removed. */
function prepare(out) {
  if (fs.existsSync(out)) {
    const manifest = path.join(out, 'froglet.fletproj');
    const ours = fs.existsSync(manifest) && /^name\s+unbound_electron\s*$/m.test(fs.readFileSync(manifest, 'utf8'));
    if (!ours && fs.readdirSync(out).length > 0) throw new Error(`${out} is not empty and is no ${NAME} package: not replaced`);
    fs.rmSync(out, { recursive: true, force: true });
  }
  fs.mkdirSync(out, { recursive: true });
}

function copyRuntime(out, version) {
  fs.cpSync(path.join(ROOT, 'lib'), path.join(out, 'lib'), { recursive: true });
  fs.mkdirSync(path.join(out, 'cli'));
  for (const name of LAUNCHERS) {
    fs.copyFileSync(path.join(ROOT, 'bin', name), path.join(out, 'cli', name));
    makeExecutable(path.join(out, 'cli', name));
  }
  fs.copyFileSync(path.join(ROOT, 'package', 'README.md'), path.join(out, 'README.md'));
  // Unbound and the included LilyFrame runtime carry the same terms.
  fs.copyFileSync(path.join(REPO, 'LICENSE'), path.join(out, 'LICENSE'));
  fs.mkdirSync(path.join(out, 'LICENSES'), { recursive: true });
  for (const file of ['AGPL-3.0-only.txt', 'Community.md', 'Enterprise.md', 'EXCLUSIONS.md']) {
    fs.copyFileSync(path.join(REPO, 'LICENSES', file), path.join(out, 'LICENSES', file));
  }
  const coreTerms = path.join(out, 'LilyFrame');
  fs.mkdirSync(path.join(coreTerms, 'LICENSES'), { recursive: true });
  fs.copyFileSync(path.join(REPO, 'LICENSE'), path.join(coreTerms, 'LICENSE'));
  for (const file of ['AGPL-3.0-only.txt', 'Community.md', 'Enterprise.md', 'EXCLUSIONS.md']) {
    fs.copyFileSync(path.join(REPO, 'LICENSES', file), path.join(coreTerms, 'LICENSES', file));
  }
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
  const own = {
    name: pkg.name,
    version,
    private: true,
    description: pkg.description,
    bin: { 'unbound-electron': 'cli/unbound-electron.js' },
    main: pkg.main,
    engines: pkg.engines,
  };
  fs.writeFileSync(path.join(out, 'package.json'), `${JSON.stringify(own, null, 2)}\n`);
  fs.writeFileSync(
    path.join(out, `${NAME}.flet`),
    `// ${NAME}: unbound-electron, LilyFrame's Electron-compatible runtime, as a Frog package. An Electron app's project adds it\n` +
      `// (frog add ${NAME}) and starts the app with \`sh .frog/packages/${NAME}/cli/unbound-electron .\` (README.md).\n` +
      `// Nothing to import from Froglet: this module only says the package's version.\n\n` +
      `export fun version(): String {\n    return "${version}";\n}\n`,
  );
}

const run = (tool, args) => execFileSync(tool, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
const SYSTEM = (p) => p.startsWith('/System/') || p.startsWith('/usr/lib/');

/** The install names a Mach-O file links (its own id left out). */
function linked(file) {
  const id = (run('otool', ['-D', file]).trim().split('\n')[1] || '').trim();
  return run('otool', ['-L', file])
    .split('\n')
    .filter((l) => l.startsWith('\t'))
    .map((l) => l.trim().replace(/ \(compatibility version.*$/, ''))
    .filter((dep) => dep && dep !== id);
}

/** Where `dep`, as `source` (the file as it was built) names it, is on this machine. */
function resolveDep(dep, source) {
  const exists = (p) => (fs.existsSync(p) ? fs.realpathSync(p) : null);
  const dir = path.dirname(source);
  const loader = (p) => p.replace(/^@(loader|executable)_path/, dir);
  if (dep.startsWith('@rpath/')) {
    const rest = dep.slice('@rpath/'.length);
    const lines = run('otool', ['-l', source]).split('\n');
    for (let i = 0; i < lines.length; i++) {
      if (lines[i].trim() !== 'cmd LC_RPATH') continue;
      const m = /^\s*path (.*) \(offset \d+\)/.exec(lines[i + 2] || '');
      const found = m && exists(path.join(loader(m[1]), rest));
      if (found) return found;
    }
    return null;
  }
  if (dep.startsWith('@')) return exists(loader(dep));
  return exists(dep);
}

/**
 * Copies into `folder` every library the files of `sources` (copied file → the file as built) link outside the system,
 * and theirs, each named `@loader_path/<name>`; signs again what changed. Returns the names copied.
 */
function bundleMacLibraries(folder, sources) {
  const queue = [...sources.keys()];
  const changed = new Set();
  const copied = [];
  // The given libraries too are named by where they are (their build folder otherwise, which means nothing elsewhere).
  for (const file of queue) {
    if (!file.endsWith('.dylib')) continue;
    run('install_name_tool', ['-id', `@loader_path/${path.basename(file)}`, file]);
    changed.add(file);
  }
  while (queue.length > 0) {
    const file = queue.shift();
    for (const dep of linked(file)) {
      if (SYSTEM(dep)) continue;
      const name = path.basename(dep);
      const target = path.join(folder, name);
      const wanted = `@loader_path/${name}`;
      if (!fs.existsSync(target)) {
        const from = resolveDep(dep, sources.get(file));
        if (!from) throw new Error(`${path.basename(file)} links ${dep}, which is not on this machine`);
        fs.copyFileSync(from, target);
        makeExecutable(target);
        sources.set(target, from);
        run('install_name_tool', ['-id', wanted, target]);
        changed.add(target);
        copied.push(name);
        queue.push(target);
      }
      if (dep !== wanted) {
        run('install_name_tool', ['-change', dep, wanted, file]);
        changed.add(file);
      }
    }
  }
  for (const f of changed) run('codesign', ['--force', '--sign', '-', f]);
  return copied;
}

function isMachO(id) {
  return [0xcffaedfe, 0xcefaedfe, 0xfeedfacf, 0xfeedface, 0xcafebabe].includes(id);
}

/** Whether `file` is a library or an executable of some platform: Mach-O, ELF, or PE. */
function isLibrary(file) {
  const id = magic(file);
  return isMachO(id) || id === 0x7f454c46 || (id >>> 16) === 0x4d5a;
}

function magic(file) {
  const head = Buffer.alloc(4);
  const fd = fs.openSync(file, 'r');
  try {
    fs.readSync(fd, head, 0, 4, 0);
  } finally {
    fs.closeSync(fd);
  }
  return head.readUInt32BE(0);
}

/** Strips the Mach-O files of `folder` of their debug and local symbols, and signs them again. Returns the bytes saved. */
function stripMac(folder) {
  let saved = 0;
  for (const entry of fs.readdirSync(folder)) {
    const file = path.join(folder, entry);
    if (!fs.statSync(file).isFile() || !isMachO(magic(file))) continue;
    const before = fs.statSync(file).size;
    run('strip', ['-S', '-x', file]);
    run('codesign', ['--force', '--sign', '-', file]);
    saved += before - fs.statSync(file).size;
  }
  return saved;
}

/** Only this Linux host's own files. Keep the original copy when strip is absent or saves nothing. */
function stripLinux(folder) {
  let saved = 0;
  for (const entry of fs.readdirSync(folder)) {
    const file = path.join(folder, entry);
    if (!fs.statSync(file).isFile() || magic(file) !== 0x7f454c46) continue;
    const tmp = fs.mkdtempSync(path.join(folder, '.strip-'));
    const out = path.join(tmp, entry);
    try {
      run('strip', ['--strip-unneeded', '-o', out, file]);
      const before = fs.statSync(file);
      const gain = before.size - fs.statSync(out).size;
      if (gain > 0) {
        fs.chmodSync(out, before.mode & 0o777);
        fs.renameSync(out, file);
        saved += gain;
      }
    } catch (error) {
      if (error.code === 'ENOENT' && error.path === 'strip') return saved;
      throw error;
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  }
  return saved;
}

/** ICU's data library among `folder`'s (libicudata.NN.dylib), made smaller from the file it was copied from. */
function slimMacIcu(folder, sources, profile) {
  const name = fs.readdirSync(folder).find((f) => /^libicudata\.\d+\.dylib$/.test(f));
  if (!name) return null;
  const file = path.join(folder, name);
  const r = slimIcu.slim({ in: sources.get(file), out: file, profile });
  run('install_name_tool', ['-id', `@loader_path/${name}`, file]);
  run('codesign', ['--force', '--sign', '-', file]);
  return { name, before: r.before, after: fs.statSync(file).size };
}

/** lib/uv-scope.cjs's addon, built with this machine's clang (null without one). */
function builtUvScope() {
  try {
    return require('../lib/uv-scope.cjs').ensureBuilt({ env: {} });
  } catch {
    return null;
  }
}

function addPlatform(out, rid, given, { bundle = false, strip = false, icu = 'full' } = {}) {
  const names = { ...filesFor(rid), node: nodeName(rid) };
  const folder = path.join(out, 'native', rid);
  fs.mkdirSync(folder, { recursive: true });
  const sources = new Map();
  for (const [kind, from] of Object.entries(given)) {
    if (!from) continue;
    if (!fs.existsSync(from)) throw new Error(`${rid}: ${kind} ${from} does not exist`);
    const to = path.join(folder, names[kind] || path.basename(from));
    fs.copyFileSync(from, to);
    makeExecutable(to);
    sources.set(to, fs.realpathSync(from));
  }
  if (!fs.existsSync(path.join(folder, names.froglight))) throw new Error(`${rid}: no FrogLight (${names.froglight})`);
  if (!fs.existsSync(path.join(folder, names.bridge))) throw new Error(`${rid}: no JS bridge (${names.bridge})`);
  const mac = rid.startsWith('osx-') && process.platform === 'darwin';
  const copied = bundle && mac ? bundleMacLibraries(folder, sources) : [];
  const slimmed = icu !== 'full' && bundle && mac ? slimMacIcu(folder, sources, icu) : null;
  const linux = rid.startsWith('linux-') && process.platform === 'linux';
  const saved = strip && mac ? stripMac(folder) : strip && linux ? stripLinux(folder) : 0;
  return { copied, saved, slimmed };
}

/** The platforms' `native` lines: the bridge's and the engine's (FrogLight is the executable beside them). */
function nativeLines(out) {
  const root = path.join(out, 'native');
  const lines = [];
  for (const rid of fs.existsSync(root) ? fs.readdirSync(root).sort() : []) {
    const names = filesFor(rid);
    for (const [library, file] of [['lilyframe_jsbridge', names.bridge], ['Engine', names.engine]]) {
      if (fs.existsSync(path.join(root, rid, file))) lines.push(`native ${library.padEnd(18)} ${rid.padEnd(11)} native/${rid}/${file}`);
    }
  }
  return lines;
}

function writeManifest(out, version, description) {
  const lines = nativeLines(out);
  const text = [
    `# froglet.fletproj: unbound-electron, LilyFrame's Electron-compatible runtime, as a Frog package (frog add ${NAME}).`,
    '# Made by native/unbound-electron/tools/make-package.cjs in the LilyFrame repository.',
    `name        ${NAME}`,
    `version     ${version}`,
    'froglet     0.1',
    `description ${description}`,
    'license     AGPL-3.0-only',
    'keywords    electron lilyframe froglight desktop',
    '',
    "# Each platform's native files: the JS bridge and the engine; beside them FrogLight (native/<platform>/froglight),",
    "# a Node for machines without one (native/<platform>/node), and on macOS the libraries they link outside the system.",
    ...lines,
    '',
  ].join('\n');
  fs.writeFileSync(path.join(out, 'froglet.fletproj'), text);
  return lines;
}

/** The package's files of a megabyte or more, biggest first, as `<MB>  <path>` lines. */
function biggest(out, folder = out, found = []) {
  for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
    const p = path.join(folder, entry.name);
    if (entry.isDirectory()) biggest(out, p, found);
    else if (fs.statSync(p).size >= 1048576) found.push([fs.statSync(p).size, path.relative(out, p)]);
  }
  return folder === out ? found.sort((a, b) => b[0] - a[0]).map(([b, p]) => `${(b / 1048576).toFixed(1).padStart(6)} MB  ${p}`) : found;
}

function size(folder) {
  let total = 0;
  for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
    const p = path.join(folder, entry.name);
    total += entry.isDirectory() ? size(p) : fs.statSync(p).size;
  }
  return total;
}

/** A Node built from `source` by tools/build-node.sh into `out` (not again when it already was there): its path. */
function buildNode(source, out) {
  execFileSync('/bin/sh', [path.join(__dirname, 'build-node.sh'), '--source', source, '--out', out], { stdio: ['ignore', 2, 2] });
  const node = path.join(out, 'node');
  if (!fs.existsSync(node)) throw new Error(`tools/build-node.sh made no ${node}`);
  return node;
}

function main() {
  const options = parse(process.argv.slice(2));
  if (options.help) {
    // The usage, as the header says it: its lines up to the first empty comment line.
    const header = fs.readFileSync(__filename, 'utf8').split('\n').slice(2);
    process.stdout.write(header.slice(0, header.indexOf('//')).map((l) => l.replace(/^\/\/ ?/, '')).join('\n') + '\n');
    return;
  }
  if (options.buildNode) options.node = buildNode(options.buildNode, path.join(path.dirname(options.out), 'node'));
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
  const version = pkg.version;
  prepare(options.out);
  copyRuntime(options.out, version);
  const platforms = [];
  if (options.host) {
    const rid = platform();
    const given = {
      froglight: options.froglight || froglightPath(),
      engine: options.engine || enginePath(),
      bridge: options.bridge || bridgePath(),
      // The Node running this script, as installed (Homebrew's bin/node is a link into its Cellar).
      node: options.node === undefined ? fs.realpathSync(process.execPath) : options.node,
      // macOS: Cocoa's addon for the main process (lib/cocoa.cjs), built here: a machine without a compiler has it so.
      cocoa: rid.startsWith('osx-') ? require('../lib/cocoa.cjs').build() : null,
      // Windows: the HandleScope addon for libuv's callbacks (lib/uv-scope.cjs), built here when LLVM is.
      uvScope: rid === 'win-x64' ? builtUvScope() : null,
    };
    for (const kind of ['froglight', 'bridge']) {
      if (!given[kind]) throw new Error(`no ${kind} built for ${rid}: build it, or name it with --${kind}`);
    }
    // A bridge older than this runtime would make a package whose windows fail (a library only: not a test's stand-in).
    if (isLibrary(given.bridge) && process.env.UNBOUND_ELECTRON_BRIDGE_CHECK !== '0') {
      const problem = bridgeProblem(given.bridge, { instead: 'name another with --bridge' });
      if (problem) throw new Error(problem);
      // (One that lacks commits of this checkout is packaged, with a warning: what the windows need is the features'.)
      const age = bridgeStampCheck(given.bridge, { repo: REPO });
      if (age && age.level === 'warn') process.stderr.write(`make-package: warning: ${age.text}\n`);
    }
    const { copied, saved, slimmed } = addPlatform(options.out, rid, given, { bundle: options.bundle, strip: options.strip, icu: options.icu });
    const notes = [given.node ? 'its own Node' : 'no Node of its own'];
    if (rid.startsWith('osx-')) notes.push(given.cocoa ? "Cocoa's addon" : "no Cocoa addon (no compiler: getNativeWindowHandle() is a null handle)");
    if (rid === 'win-x64') notes.push(given.uvScope ? 'the HandleScope addon' : 'no HandleScope addon (no clang: built on the machine that runs it, if it has one)');
    if (copied.length) notes.push(`${copied.length} libraries linked outside the system`);
    if (slimmed) notes.push(`ICU's data ${options.icu}, ${(slimmed.before / 1048576).toFixed(1)} → ${(slimmed.after / 1048576).toFixed(1)} MB`);
    if (saved) notes.push(`${(saved / 1048576).toFixed(1)} MB of symbols stripped`);
    platforms.push(`${rid} (${notes.join(', ')})`);
  }
  for (const { rid, folder } of options.add) {
    const names = filesFor(rid);
    const given = {};
    for (const entry of fs.readdirSync(folder)) {
      const p = path.join(folder, entry);
      if (!fs.statSync(p).isFile()) continue;
      const kind = Object.keys(names).find((k) => names[k] === entry);
      given[kind || entry] = p;
    }
    addPlatform(options.out, rid, given);
    platforms.push(`${rid} (${given.node ? 'its own Node' : 'no Node of its own'})`);
  }
  if (platforms.length === 0) throw new Error('no platform: leave out --no-host, or add one with --add');
  const lines = writeManifest(options.out, version, 'Run an Electron app on LilyFrame: its main process in Node, each BrowserWindow a FrogLight window');
  const bytes = size(options.out);
  process.stdout.write(
    `${NAME} ${version}: ${options.out}\n` +
      `  platforms: ${platforms.join('; ')}\n` +
      lines.map((l) => `  ${l}\n`).join('') +
      biggest(options.out).map((l) => `  ${l}\n`).join('') +
      `  ${(bytes / 1024 / 1024).toFixed(1)} MB unpacked\n` +
      `next: cd ${options.out} && frog publish [--registry <url | folder>]\n`,
  );
  if (bytes > MAX_EXTRACTED) process.stderr.write(`warning: frog unpacks ${MAX_EXTRACTED / 1024 / 1024} MB at most\n`);
}

try {
  main();
} catch (e) {
  process.stderr.write(`make-package: ${e.message}\n`);
  process.exit(1);
}
