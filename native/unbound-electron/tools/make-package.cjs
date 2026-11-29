#!/usr/bin/env node
'use strict';
// node tools/make-package.cjs [--out <folder>] [--froglight <file>] [--engine <file>] [--bridge <file>]
//                             [--add <platform>=<folder>]… [--no-host] [--no-bundle]
//
// Assembles unbound-electron as a Frog package, unbound_electron, which an Electron app's project installs with
// `frog add unbound_electron` (package/README.md). Then: `cd <out> && frog publish [--registry <url | folder>]`.
//
//   <out>/                              native/unbound-electron/target/unbound_electron by default
//     froglet.fletproj                  name, version (package.json's), and a `native` line per library and platform
//     unbound_electron.flet           the module `frog publish` compiles: the package's version
//     README.md  LICENSE  package.json
//     cli/unbound-electron.js              the launcher (a package leaves out every folder named bin)
//     lib/…                             the runtime
//     native/<platform>/                FrogLight, the engine and the JS bridge side by side, as FrogLight looks for them
//
// This machine's builds are found as unbound-electron finds them (lib/froglight.cjs: UNBOUND_ELECTRON_FROGLIGHT, FROG_ENGINE and
// FROG_JSBRIDGE, else the checkout's release builds); --froglight, --engine and --bridge name them instead, --no-host
// leaves this platform out. --add <platform>=<folder> adds another platform's files, built there (`win-x64=C:/out`).
// On macOS, the libraries they link outside the system (Homebrew's libpng and brotli for the engine) are copied
// beside them and pointed at @loader_path, then signed again (ad hoc); --no-bundle skips that.

const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { froglightPath, enginePath, bridgePath, platform, filesFor } = require('../lib/froglight.cjs');

const NAME = 'unbound_electron';
const ROOT = path.resolve(__dirname, '..');
const REPO = path.resolve(ROOT, '..', '..');
/** frog's limits on a package (Froglet.Packages FrogArchive): what it unpacks at most. */
const MAX_EXTRACTED = 200 * 1024 * 1024;

function parse(argv) {
  const options = { out: path.join(ROOT, 'target', NAME), add: [], host: true, bundle: true };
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
    else if (a === '--add') {
      const [rid, folder] = value().split(/=(.*)/s);
      if (!rid || !folder) throw new Error('--add takes <platform>=<folder>');
      options.add.push({ rid, folder: path.resolve(folder) });
    } else if (a === '--no-host') options.host = false;
    else if (a === '--no-bundle') options.bundle = false;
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
  fs.copyFileSync(path.join(ROOT, 'bin', 'unbound-electron.js'), path.join(out, 'cli', 'unbound-electron.js'));
  fs.chmodSync(path.join(out, 'cli', 'unbound-electron.js'), 0o755);
  fs.copyFileSync(path.join(ROOT, 'package', 'README.md'), path.join(out, 'README.md'));
  if (fs.existsSync(path.join(REPO, 'LICENSE'))) fs.copyFileSync(path.join(REPO, 'LICENSE'), path.join(out, 'LICENSE'));
  fs.mkdirSync(path.join(out, 'LICENSES'), { recursive: true });
  for (const file of ['AGPL-3.0-only.txt', 'Community.md', 'Enterprise.md', 'EXCLUSIONS.md']) {
    fs.copyFileSync(path.join(REPO, 'LICENSES', file), path.join(out, 'LICENSES', file));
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
      `// (frog add ${NAME}) and starts the app with \`node .frog/packages/${NAME}/cli/unbound-electron.js .\` (README.md).\n` +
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
        fs.chmodSync(target, 0o755);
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

function addPlatform(out, rid, given, bundle) {
  const names = filesFor(rid);
  const folder = path.join(out, 'native', rid);
  fs.mkdirSync(folder, { recursive: true });
  const sources = new Map();
  for (const [kind, from] of Object.entries(given)) {
    if (!from) continue;
    if (!fs.existsSync(from)) throw new Error(`${rid}: ${kind} ${from} does not exist`);
    const to = path.join(folder, names[kind] || path.basename(from));
    fs.copyFileSync(from, to);
    fs.chmodSync(to, 0o755);
    sources.set(to, fs.realpathSync(from));
  }
  if (!fs.existsSync(path.join(folder, names.froglight))) throw new Error(`${rid}: no FrogLight (${names.froglight})`);
  if (!fs.existsSync(path.join(folder, names.bridge))) throw new Error(`${rid}: no JS bridge (${names.bridge})`);
  const copied = bundle && rid.startsWith('osx-') && process.platform === 'darwin' ? bundleMacLibraries(folder, sources) : [];
  return copied;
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
    '# Made by native/unbound-electron/tools/make-package.cjs in the LillyFrame repository.',
    `name        ${NAME}`,
    `version     ${version}`,
    'froglet     0.1',
    `description ${description}`,
    'license     AGPL-3.0-only',
    'keywords    electron lilyframe froglight desktop',
    '',
    "# Each platform's native files: the JS bridge and the engine, FrogLight the executable beside them",
    '# (native/<platform>/froglight), and on macOS the libraries they link outside the system.',
    ...lines,
    '',
  ].join('\n');
  fs.writeFileSync(path.join(out, 'froglet.fletproj'), text);
  return lines;
}

function size(folder) {
  let total = 0;
  for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
    const p = path.join(folder, entry.name);
    total += entry.isDirectory() ? size(p) : fs.statSync(p).size;
  }
  return total;
}

function main() {
  const options = parse(process.argv.slice(2));
  if (options.help) {
    process.stdout.write(fs.readFileSync(__filename, 'utf8').split('\n').slice(1, 6).map((l) => l.replace(/^\/\/ ?/, '')).join('\n') + '\n');
    return;
  }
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
    };
    for (const kind of ['froglight', 'bridge']) {
      if (!given[kind]) throw new Error(`no ${kind} built for ${rid}: build it, or name it with --${kind}`);
    }
    const copied = addPlatform(options.out, rid, given, options.bundle);
    platforms.push(`${rid}${copied.length ? ` (with ${copied.join(', ')})` : ''}`);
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
    addPlatform(options.out, rid, given, false);
    platforms.push(rid);
  }
  if (platforms.length === 0) throw new Error('no platform: leave out --no-host, or add one with --add');
  const lines = writeManifest(options.out, version, 'Run an Electron app on LilyFrame: its main process in Node, each BrowserWindow a FrogLight window');
  const bytes = size(options.out);
  process.stdout.write(
    `${NAME} ${version}: ${options.out}\n` +
      `  platforms: ${platforms.join('; ')}\n` +
      lines.map((l) => `  ${l}\n`).join('') +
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
