#!/usr/bin/env node
// Writes src/node/js/vendor.js (and VENDOR-LICENSES): the npm modules the node runtime's own are made of, each a
// CommonJS function in one table, from a node_modules folder that has them at these versions:
//
//   node tools/make-node-vendor.mjs [node_modules]   (VsCompiled's by default)
//
// They are Node-compatible re-implementations written for browsers (events, buffer, readable-stream...); the runtime
// (src/node/js) adds what the host's natives do better (UTF-8, base64) and what they lack.
import fs from 'node:fs';
import path from 'node:path';
import url from 'node:url';

const here = path.dirname(url.fileURLToPath(import.meta.url));
const modules = process.argv[2] || path.join(process.env.HOME, 'RiderProjects/VsCompiled/node_modules');
const out = path.join(here, '../src/node/js');

const packages = {
  'events': '3.3.0',
  'buffer': '5.7.1',
  'base64-js': '1.5.1',
  'ieee754': '1.2.1',
  'path-browserify': '1.0.1',
  'readable-stream': '3.6.0',
  'inherits': '2.0.4',
  'string_decoder': '1.1.1',
  'safe-buffer': '5.1.2',
  'util-deprecate': '1.0.2',
};
// The files each package is used by, relative to it (the browser entries where Node's would require Node itself).
const files = {
  'events': ['events.js'],
  'buffer': ['index.js'],
  'base64-js': ['index.js'],
  'ieee754': ['index.js'],
  'path-browserify': ['index.js'],
  'readable-stream': [
    'readable-browser.js', 'errors-browser.js', 'lib/_stream_readable.js', 'lib/_stream_writable.js', 'lib/_stream_duplex.js',
    'lib/_stream_transform.js', 'lib/_stream_passthrough.js', 'lib/internal/streams/async_iterator.js',
    'lib/internal/streams/buffer_list.js', 'lib/internal/streams/destroy.js', 'lib/internal/streams/end-of-stream.js',
    'lib/internal/streams/from.js', 'lib/internal/streams/pipeline.js', 'lib/internal/streams/state.js',
    'lib/internal/streams/stream-browser.js',
  ],
  'inherits': ['inherits_browser.js'],
  'string_decoder': ['lib/string_decoder.js'],
  'safe-buffer': ['index.js'],
  'util-deprecate': ['browser.js'],
};
// What a bare or relative require names, where it is not the file itself.
const alias = {
  'events': 'events/events.js',
  'buffer': 'buffer/index.js',
  'base64-js': 'base64-js/index.js',
  'ieee754': 'ieee754/index.js',
  'path-browserify': 'path-browserify/index.js',
  'readable-stream': 'readable-stream/readable-browser.js',
  'readable-stream/errors.js': 'readable-stream/errors-browser.js',
  'readable-stream/lib/internal/streams/stream.js': 'readable-stream/lib/internal/streams/stream-browser.js',
  'inherits': 'inherits/inherits_browser.js',
  'string_decoder': 'string_decoder/lib/string_decoder.js',
  'string_decoder/': 'string_decoder/lib/string_decoder.js',
  'safe-buffer': 'safe-buffer/index.js',
  'util-deprecate': 'util-deprecate/browser.js',
  'util': null,
};

let js = `  // ---- The vendored npm modules (tools/make-node-vendor.mjs writes this part; their licenses: VENDOR-LICENSES). ----

  const VENDOR_ALIAS = ${JSON.stringify(alias)};
  const VENDOR = {
`;
let licenses = 'The node runtime (src/node/js/vendor.js) includes these npm packages, unchanged:\n\n';
for (const [name, version] of Object.entries(packages)) {
  const dir = path.join(modules, name);
  const pkg = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
  if (pkg.version !== version) throw new Error(`${name} is ${pkg.version} in ${modules}, not ${version}`);
  const license = ['LICENSE', 'LICENSE.md', 'license', 'LICENSE.txt'].map((f) => path.join(dir, f)).find((f) => fs.existsSync(f));
  licenses += `==== ${name} ${version} (${pkg.license}) ====\n\n${license ? fs.readFileSync(license, 'utf8').trim() : '(no license file)'}\n\n`;
  for (const f of files[name]) {
    const source = fs.readFileSync(path.join(dir, f), 'utf8');
    js += `    ${JSON.stringify(name + '/' + f)}: function (exports, require, module, __filename, __dirname) {\n${source}\n    },\n`;
  }
}
js += '  };\n\n';
if (!/^[\x00-\x7f]*$/.test(js)) console.warn('vendor.js is not ASCII (the runtime escapes it to Latin-1)');
fs.writeFileSync(path.join(out, 'vendor.js'), js);
fs.writeFileSync(path.join(out, 'VENDOR-LICENSES'), licenses);
console.log(`wrote ${path.join(out, 'vendor.js')} (${js.length} bytes)`);
