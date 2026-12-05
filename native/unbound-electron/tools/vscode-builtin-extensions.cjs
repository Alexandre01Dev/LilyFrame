#!/usr/bin/env node
'use strict';
// Configuration (VsCompiled's build, not a runtime change): VS Code's built-in extensions packaged into an app root as
// VS Code's own product build packages them, from VsCompiled's sources unchanged.
//
//   node tools/vscode-builtin-extensions.cjs <VsCompiled> <app root>
//
// A built-in extension's package.json names its Node entry under out/ (`"main": "./out/extension.js"`), which a
// development tree compiles with tsc and a product build replaces: VS Code's build (build/lib/extensions.ts, fromLocal)
// runs the extension's own esbuild.mts, which bundles it into dist/, and rewrites that `main` from /out/ to /dist/
// (dropping scripts and dependencies). VsCompiled's tree has neither out/ nor the Node dist/ (only the web build's
// dist/browser), so the desktop failed to activate git-base, npm, emmet… with "Cannot find module …/out/…".
//
// This does the same into `<app root>/extensions`, never into VsCompiled's tree: each extension with an esbuild.mts and an
// out/ main is a copy-on-write clone (APFS clonefile, a reflink elsewhere: no space) with its node_modules linked, its
// esbuild.mts run there (as VS Code's build runs it, from the extension's folder) and its package.json rewritten. The
// others (grammars, themes, language configurations, web-only ones) are links to VsCompiled's. The extensions VS Code's
// product leaves out (its tests, copilot) are left out too. The previous `extensions` (a link to VsCompiled's, as older
// builds made it, or a folder this built) is replaced only once the new one is complete.

const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');

/** The extensions VS Code's product build leaves out (build/lib/extensions.ts, excludedExtensions). */
const EXCLUDED = new Set([
  'copilot',
  'vscode-api-tests',
  'vscode-colorize-tests',
  'vscode-colorize-perf-tests',
  'vscode-test-resolver',
  'ms-vscode.node-debug',
  'ms-vscode.node-debug2',
]);

function readJson(file) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
}

/**
 * What each entry of VsCompiled's `extensions` folder becomes: `bundle` (an extension whose Node entry a product build
 * bundles: esbuild.mts and a main under out/), `link` (anything else), `skip` (left out of the product).
 */
function plan(extensionsDir) {
  return fs
    .readdirSync(extensionsDir, { withFileTypes: true })
    .map((entry) => {
      const name = entry.name;
      if (EXCLUDED.has(name)) return { name, action: 'skip' };
      const dir = path.join(extensionsDir, name);
      if (entry.isDirectory() && name !== 'node_modules') {
        const pkg = readJson(path.join(dir, 'package.json'));
        if (pkg && typeof pkg.main === 'string' && pkg.main.includes('/out/') && fs.existsSync(path.join(dir, 'esbuild.mts'))) {
          return { name, action: 'bundle', main: pkg.main };
        }
      }
      return { name, action: 'link' };
    })
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** A bundled extension's package.json as VS Code's product build writes it. */
function packagedManifest(pkg) {
  const out = { ...pkg };
  delete out.scripts;
  delete out.dependencies;
  delete out.devDependencies;
  if (typeof out.main === 'string') out.main = out.main.replace('/out/', '/dist/');
  return out;
}

/** A folder cloned file by file (copy-on-write where the disk can), its node_modules folders linked, never copied. */
function cloneTree(from, to) {
  fs.mkdirSync(to);
  for (const entry of fs.readdirSync(from, { withFileTypes: true })) {
    const source = path.join(from, entry.name);
    const target = path.join(to, entry.name);
    if (entry.isSymbolicLink()) fs.symlinkSync(fs.readlinkSync(source), target);
    else if (entry.isDirectory() && entry.name === 'node_modules') fs.symlinkSync(source, target);
    else if (entry.isDirectory()) cloneTree(source, target);
    else fs.copyFileSync(source, target, fs.constants.COPYFILE_FICLONE);
  }
}

/** The file a `main` names, as Node resolves it (as is, or with .js). */
function mainFile(dir, main) {
  const file = path.resolve(dir, main);
  return [file, `${file}.js`].find((f) => fs.existsSync(f) && fs.statSync(f).isFile()) || null;
}

function runScript(node, dir, log) {
  return new Promise((resolve) => {
    const child = spawn(node, ['esbuild.mts'], { cwd: dir, stdio: ['ignore', 'ignore', 'pipe'] });
    let stderr = '';
    child.stderr.on('data', (d) => {
      stderr += d;
    });
    child.on('error', (e) => resolve({ ok: false, error: e.message }));
    child.on('close', (code) => {
      if (code !== 0) log(stderr.trim());
      resolve({ ok: code === 0, error: code === 0 ? null : `esbuild.mts exited with ${code}` });
    });
  });
}

/**
 * Packages VsCompiled's built-in extensions into `<root>/extensions`. Returns { bundled, linked, skipped, failed }
 * ({name, error} each failure: its extension is left as a link, as before).
 */
async function build(vsc, root, { node = process.execPath, jobs = 4, log = () => {} } = {}) {
  const source = path.join(vsc, 'extensions');
  const target = path.join(root, 'extensions');
  const fresh = `${target}.new`;
  fs.rmSync(fresh, { recursive: true, force: true });
  fs.mkdirSync(fresh, { recursive: true });
  const entries = plan(source);
  const result = { bundled: [], linked: [], skipped: [], failed: [] };
  const queue = [];
  for (const e of entries) {
    if (e.action === 'skip') {
      result.skipped.push(e.name);
      continue;
    }
    if (e.action === 'link') {
      fs.symlinkSync(path.join(source, e.name), path.join(fresh, e.name));
      result.linked.push(e.name);
      continue;
    }
    queue.push(e);
  }
  const bundleOne = async (e) => {
    const dir = path.join(fresh, e.name);
    cloneTree(path.join(source, e.name), dir);
    const ran = await runScript(node, dir, (text) => text && log(`${e.name}: ${text}`));
    const manifest = packagedManifest(readJson(path.join(dir, 'package.json')));
    const entry = ran.ok ? mainFile(dir, manifest.main) : null;
    if (!entry) {
      // (Left as it was: a link to VsCompiled's, so a failure here changes nothing the desktop had.)
      fs.rmSync(dir, { recursive: true, force: true });
      fs.symlinkSync(path.join(source, e.name), dir);
      result.failed.push({ name: e.name, error: ran.error || `no ${manifest.main} after esbuild.mts` });
      return;
    }
    fs.writeFileSync(path.join(dir, 'package.json'), `${JSON.stringify(manifest, null, '\t')}\n`);
    result.bundled.push(e.name);
    log(`bundled ${e.name} (${path.relative(dir, entry)})`);
  };
  const workers = Array.from({ length: Math.max(1, jobs) }, async () => {
    while (queue.length) await bundleOne(queue.shift());
  });
  await Promise.all(workers);
  // The new folder in place of the old one (a link, as older builds made it, or a folder this built).
  const old = `${target}.old`;
  fs.rmSync(old, { recursive: true, force: true });
  const stat = fs.lstatSync(target, { throwIfNoEntry: false });
  if (stat && stat.isSymbolicLink()) fs.unlinkSync(target);
  else if (stat) fs.renameSync(target, old);
  fs.renameSync(fresh, target);
  fs.rmSync(old, { recursive: true, force: true });
  for (const list of [result.bundled, result.linked, result.skipped]) list.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  return result;
}

module.exports = { EXCLUDED, plan, packagedManifest, cloneTree, build };

if (require.main === module) {
  const [vsc, root] = process.argv.slice(2);
  if (!vsc || !root) {
    console.error('usage: node tools/vscode-builtin-extensions.cjs <VsCompiled> <app root>');
    process.exit(2);
  }
  const started = Date.now();
  build(path.resolve(vsc), path.resolve(root), { log: (line) => console.log(line) }).then(
    (r) => {
      console.log(
        `built-in extensions: ${r.bundled.length} bundled, ${r.linked.length} linked, ${r.skipped.length} left out (${r.skipped.join(', ')}), ` +
          `${r.failed.length} failed, in ${((Date.now() - started) / 1000).toFixed(1)} s`,
      );
      for (const f of r.failed) console.error(`failed: ${f.name}: ${f.error}`);
      process.exit(r.failed.length ? 1 : 0);
    },
    (e) => {
      console.error(e.stack || String(e));
      process.exit(1);
    },
  );
}
