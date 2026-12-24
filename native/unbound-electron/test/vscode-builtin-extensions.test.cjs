'use strict';
// tools/vscode-builtin-extensions.cjs: VS Code's built-in extensions packaged into an app root as VS Code's product build
// packages them (its esbuild.mts run, `main` from /out/ to /dist/), from a source tree it never writes into. A fake
// VsCompiled stands for the real one: its esbuild.mts scripts write what VS Code's would (dist/…) beside themselves.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { plan, packagedManifest, build, EXCLUDED } = require('../tools/vscode-builtin-extensions.cjs');
const { noLinks } = require('./helpers.cjs');

function write(file, text) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
}

/** Every file and link under a folder with its content or target: what a build must leave unchanged in the sources. */
function snapshot(dir) {
  const out = {};
  const walk = (d) => {
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, e.name);
      const key = path.relative(dir, p);
      if (e.isSymbolicLink()) out[key] = `-> ${fs.readlinkSync(p)}`;
      else if (e.isDirectory()) walk(p);
      else out[key] = fs.readFileSync(p, 'utf8');
    }
  };
  walk(dir);
  return out;
}

function setUp() {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'unbound-builtin-extensions-')));
  const vsc = path.join(dir, 'VsCompiled');
  const ext = (name, file, text) => write(path.join(vsc, 'extensions', name, file), text);
  // (An esbuild.mts as VS Code's: its output beside it, from import.meta.dirname, a client and server folder each.)
  const script = (outputs) =>
    "import fs from 'node:fs'; import path from 'node:path';\n" +
    outputs.map((o) => `fs.mkdirSync(path.join(import.meta.dirname, ${JSON.stringify(path.dirname(o))}), { recursive: true }); fs.writeFileSync(path.join(import.meta.dirname, ${JSON.stringify(o)}), 'built');\n`).join('');
  ext('git-base', 'package.json', JSON.stringify({ name: 'git-base', main: './out/extension.js', browser: './dist/browser/extension.js', scripts: { compile: 'x' }, dependencies: { a: '1' }, devDependencies: { b: '1' } }));
  ext('git-base', 'esbuild.mts', script(['dist/extension.js']));
  ext('git-base', 'src/extension.ts', 'export {}');
  ext('git-base', 'dist/browser/extension.js', 'web');
  ext('git-base', 'node_modules/dep/index.js', 'dep');
  ext('json-language-features', 'package.json', JSON.stringify({ name: 'json-language-features', main: './client/out/node/jsonClientMain' }));
  ext('json-language-features', 'esbuild.mts', script(['client/dist/node/jsonClientMain.js', 'server/dist/node/jsonServerMain.js']));
  ext('json-language-features', 'client/node_modules/c/index.js', 'c');
  ext('json-language-features', 'server/src/main.ts', 'export {}');
  ext('broken', 'package.json', JSON.stringify({ name: 'broken', main: './out/main' }));
  ext('broken', 'esbuild.mts', "process.stderr.write('X [ERROR] nope'); process.exit(1);\n");
  ext('theme-red', 'package.json', JSON.stringify({ name: 'theme-red', contributes: { themes: [] } }));
  ext('web-only', 'package.json', JSON.stringify({ name: 'web-only', browser: './dist/browser/x.js' }));
  ext('web-only', 'esbuild.browser.mts', '');
  ext('vscode-api-tests', 'package.json', JSON.stringify({ name: 'vscode-api-tests', main: './out/extension' }));
  ext('copilot', 'package.json', JSON.stringify({ name: 'copilot', main: './dist/extension' }));
  write(path.join(vsc, 'extensions', 'esbuild-extension-common.mts'), '');
  write(path.join(vsc, 'extensions', 'node_modules', 'esbuild', 'package.json'), '{}');
  const root = path.join(dir, 'root');
  fs.mkdirSync(root);
  return { dir, vsc, root };
}

test('what each entry becomes: bundled with esbuild.mts and an out/ main, left out as the product does, else a link', () => {
  const { dir, vsc } = setUp();
  try {
    assert.deepEqual(
      plan(path.join(vsc, 'extensions')).map((e) => `${e.name} ${e.action}`),
      [
        'broken bundle',
        'copilot skip',
        'esbuild-extension-common.mts link',
        'git-base bundle',
        'json-language-features bundle',
        'node_modules link',
        'theme-red link',
        'vscode-api-tests skip',
        'web-only link',
      ],
    );
    assert.ok(EXCLUDED.has('vscode-colorize-tests') && EXCLUDED.has('vscode-test-resolver'));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a product's package.json: main from /out/ to /dist/, no scripts or dependencies, the rest kept", () => {
  const pkg = { name: 'n', main: './client/out/node/main', browser: './dist/browser/main', scripts: {}, dependencies: {}, devDependencies: {}, contributes: { a: 1 } };
  assert.deepEqual(packagedManifest(pkg), { name: 'n', main: './client/dist/node/main', browser: './dist/browser/main', contributes: { a: 1 } });
  assert.deepEqual(packagedManifest({ name: 'n' }), { name: 'n' });
  assert.equal(pkg.main, './client/out/node/main', 'the original untouched');
});

test("build: bundled into the app root (clones, node_modules linked), the sources untouched, a failure left a link", { skip: noLinks }, async () => {
  const { dir, vsc, root } = setUp();
  try {
    const before = snapshot(vsc);
    // (An older build's layout: extensions a link to VsCompiled's.)
    fs.symlinkSync(path.join(vsc, 'extensions'), path.join(root, 'extensions'));
    const r = await build(vsc, root, { jobs: 2 });
    assert.deepEqual(r.bundled, ['git-base', 'json-language-features']);
    assert.deepEqual(r.skipped, ['copilot', 'vscode-api-tests']);
    assert.deepEqual(r.linked, ['esbuild-extension-common.mts', 'node_modules', 'theme-red', 'web-only']);
    assert.deepEqual(r.failed.map((f) => f.name), ['broken']);
    assert.match(r.failed[0].error, /esbuild\.mts exited with 1/);

    const out = path.join(root, 'extensions');
    assert.equal(fs.lstatSync(out).isDirectory(), true, 'a folder now, not a link');
    const git = path.join(out, 'git-base');
    assert.equal(fs.lstatSync(git).isDirectory(), true);
    assert.equal(fs.readFileSync(path.join(git, 'dist', 'extension.js'), 'utf8'), 'built');
    assert.equal(fs.readFileSync(path.join(git, 'dist', 'browser', 'extension.js'), 'utf8'), 'web', 'the web build kept');
    assert.deepEqual(JSON.parse(fs.readFileSync(path.join(git, 'package.json'), 'utf8')), {
      name: 'git-base',
      main: './dist/extension.js',
      browser: './dist/browser/extension.js',
    });
    assert.equal(fs.readlinkSync(path.join(git, 'node_modules')), path.join(vsc, 'extensions', 'git-base', 'node_modules'));
    assert.equal(fs.lstatSync(path.join(git, 'src', 'extension.ts')).isSymbolicLink(), false, 'a clone, not a link');
    const json = path.join(out, 'json-language-features');
    assert.equal(fs.readFileSync(path.join(json, 'client', 'dist', 'node', 'jsonClientMain.js'), 'utf8'), 'built');
    assert.equal(fs.readFileSync(path.join(json, 'server', 'dist', 'node', 'jsonServerMain.js'), 'utf8'), 'built');
    assert.equal(fs.lstatSync(path.join(json, 'client', 'node_modules')).isSymbolicLink(), true);
    assert.equal(JSON.parse(fs.readFileSync(path.join(json, 'package.json'), 'utf8')).main, './client/dist/node/jsonClientMain');
    assert.equal(fs.readlinkSync(path.join(out, 'broken')), path.join(vsc, 'extensions', 'broken'));
    assert.equal(fs.readlinkSync(path.join(out, 'theme-red')), path.join(vsc, 'extensions', 'theme-red'));
    assert.equal(fs.existsSync(path.join(out, 'copilot')), false);

    assert.deepEqual(snapshot(vsc), before, "VsCompiled's tree unchanged");

    // Built again: the new folder replaces the old, nothing left beside it.
    fs.writeFileSync(path.join(git, 'stale.txt'), '');
    const again = await build(vsc, root, { jobs: 1 });
    assert.deepEqual(again.bundled, ['git-base', 'json-language-features']);
    assert.equal(fs.existsSync(path.join(git, 'stale.txt')), false);
    assert.deepEqual(fs.readdirSync(root).sort(), ['extensions']);
    assert.deepEqual(snapshot(vsc), before);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
