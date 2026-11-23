// React 19 ships no UMD build: its production CommonJS files (react, react-dom, react-dom/client, scheduler), each
// wrapped in a function with a small require, as one classic script that sets window.React and window.ReactDOM (the
// client's createRoot merged in), as React 18's UMD files did. The files are read as text, never run here.
// usage: node react19-bundle.mjs <corpus npm folder> <out.js>
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const [npm, out] = process.argv.slice(2);
const modules = [
  ['scheduler', 'scheduler@0.26.0/cjs/scheduler.production.js'],
  ['react', 'react@19.1.10/cjs/react.production.js'],
  ['react-dom', 'react-dom@19.1.10/cjs/react-dom.production.js'],
  ['react-dom/client', 'react-dom@19.1.10/cjs/react-dom-client.production.js'],
];
let text = '/* React 19.1.10, ReactDOM 19.1.10 (client) and scheduler 0.26.0, their production CommonJS files (MIT, Meta\n'
  + ' Platforms, Inc. and affiliates) wrapped by react19-bundle.mjs. */\n(function () {\n  "use strict";\n'
  + '  var defined = {}, loaded = {};\n'
  + '  function require(name) {\n'
  + '    if (loaded[name]) return loaded[name].exports;\n'
  + '    if (!defined[name]) throw new Error("react19 bundle: no module " + name);\n'
  + '    var module = (loaded[name] = { exports: {} });\n'
  + '    defined[name].call(module.exports, module, module.exports, require);\n'
  + '    return module.exports;\n  }\n';
for (const [name, file] of modules) {
  const source = await readFile(join(npm, file), 'utf8');
  text += `  defined[${JSON.stringify(name)}] = function (module, exports, require) {\n${source}\n  };\n`;
}
text += '  window.React = require("react");\n'
  + '  window.ReactDOM = Object.assign({}, require("react-dom"), require("react-dom/client"));\n})();\n';
await writeFile(out, text);
console.log(out, (text.length / 1024).toFixed(0), 'KB');
