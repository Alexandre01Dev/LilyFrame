'use strict';

const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');

// Froglet interpolates dollar signs even in an otherwise valid JSON string literal.
function source(report, tracy, preview) {
  const values = { exampleReport: JSON.stringify(report), tracyReport: JSON.stringify(tracy), previewBundle: preview };
  return Object.entries(values).map(([name, value]) => {
    const literal = JSON.stringify(value).replaceAll('$', '\\$');
    return `export fun ${name}(): String { return ${literal}; }\n`;
  }).join('');
}

async function generate(root) {
  const reader = require('../scalpel-report.cjs');
  const black = await reader.example();
  const tracy = await reader.exampleTracy();
  const preview = path.join(root, 'site-preview');
  const output = path.join(root, 'v4/src/native_example.flet');
  fs.writeFileSync(output, source(black.report, tracy.report, preview), { flag: 'wx' });
}

// The native library and the page must come from the same compiler invocation.
function verify(root) {
  // The host may execute only the reviewed first-party preview in its own
  // workspace. Refuse an altered preview, an archive override or extra modules.
  const bundle = path.join(root, 'site-preview');
  for (const [part, names] of [['', ['resources']], ['resources', ['app']], ['resources/app', ['main.cjs', 'package.json']]]) {
    const folder = path.join(bundle, part);
    assert.ok(fs.lstatSync(folder).isDirectory());
    assert.deepEqual(fs.readdirSync(folder).sort(), names);
  }
  for (const file of ['package.json', 'main.cjs']) {
    const relative = path.join('site-preview/resources/app', file);
    const staged = path.join(root, relative);
    assert.ok(fs.lstatSync(staged).isFile());
    assert.ok(fs.readFileSync(staged).equals(fs.readFileSync(path.join(__dirname, relative))), 'Rebuild the site preview');
  }
  const site = path.join(root, 'v4/dist');
  const text = file => fs.readFileSync(path.join(site, file), 'utf8');
  const api = JSON.parse(text('.lily/froglet/scalpel.api.json'));
  assert.equal(api.source, 'scalpel.native.fletx');
  assert.deepEqual(api.items.map(item => item.link), ['scalpel_start']);
  const page = text('scalpel.html');
  for (const tag of ['application/froglet', 'src="scalpel.fletx"', 'href="scalpel.css"', 'href="manifest.json"']) {
    assert.ok(page.includes(tag), `Missing ${tag} in scalpel.html`);
  }
  assert.ok(text('scalpel.css').length > 0);
  const manifest = JSON.parse(text('manifest.json'));
  assert.equal(manifest.name, 'Scalpel');
  assert.ok(manifest.icons.some(icon => icon.src === 'icons/scalpel-512.png'));
  for (const icon of manifest.icons) {
    assert.match(icon.src, /^icons\/scalpel-\d+\.png$/);
    assert.ok(fs.statSync(path.join(site, icon.src)).isFile());
  }
  const library = fs.readFileSync(path.join(site, '.lily/froglet/libscalpel.dylib'), 'latin1');
  const expected = new Set(library.match(/fx-[a-f0-9]{12}/g));
  const actual = [...page.matchAll(/<template id="(fx-[a-f0-9]{12})"/g)].map(match => match[1]);
  assert.ok(expected.size > 0);
  assert.equal(actual.length, expected.size);
  assert.deepEqual(new Set(actual), expected);
}

if (require.main === module) {
  const [, , mode, root] = process.argv;
  assert.ok(root && path.isAbsolute(root) && ['generate', 'verify'].includes(mode),
    'Usage: node generate-native-example.cjs generate|verify /absolute/workspace');
  if (mode === 'verify') verify(root);
  else generate(root).catch(error => { console.error(error); process.exitCode = 1; });
}

module.exports = { source, verify };
