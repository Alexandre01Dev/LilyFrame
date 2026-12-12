'use strict';
// A window's preload: one script, given to its FrogLight in INIT and run in the page before the page's own scripts.
//
// It is the codec's and the renderer runtime's source text, the window's renderer init, then each preload of the app
// (`webPreferences.preload`, and a session's `setPreloads`), its text wrapped in the function Electron wraps a sandboxed
// preload in (`require`, `process`, `module`, `exports`, `__filename`, `__dirname`, `global`, `setImmediate`,
// `clearImmediate`). A preload that is not there, or does not parse, is said on the console of the page and in the
// main process's output, and the others still run, as in Electron.

const fs = require('node:fs');
const vm = require('node:vm');
const { unboundCodec } = require('./codec.cjs');
const { unboundElectronRenderer } = require('./renderer/runtime.cjs');
const { unboundBridge } = require('./renderer/bridge.cjs');

const RUNTIME = `${unboundCodec.toString()}\n${unboundBridge.toString()}\n${unboundElectronRenderer.toString()}\n`;

/** Whether `text` parses as the body of a preload's function (the error if not). */
function preloadSyntaxError(text, filename) {
  try {
    new vm.Script(`(function (require, process, module, exports, __filename, __dirname, global, setImmediate, clearImmediate) {\n${text}\n})`, { filename }); // NOSONAR: compiled to find a syntax error in the app's preload, never run here
    return null;
  } catch (e) {
    return e;
  }
}

/**
 * The preload of a window: `init` its renderer init (JSON-able), `files` the app's preloads (absolute paths), run in the
 * page, `exposed` what the preloads run in the main process (node-preload.cjs) exposed so far, `[key, encoded]` pairs,
 * defined before the page's scripts. Returns `{ text, errors }`, `errors` those of the files that could not be used.
 */
function buildPreload(init, files = [], exposed = []) {
  const parts = [
    '(function () {',
    RUNTIME,
    `const unboundRuntime = unboundElectronRenderer(unboundCodec, ${JSON.stringify(init)}, unboundBridge);`,
    // (The preload's own `process` and `require`, as a sandboxed Electron preload sees them; the page's scripts see
    // neither, as with contextIsolation.)
  ];
  for (const [key, value] of exposed) parts.push(`unboundRuntime.exposeRemote(${JSON.stringify(key)}, ${JSON.stringify(value)});`);
  const errors = [];
  for (const file of files) {
    let text;
    try {
      text = fs.readFileSync(file, 'utf8');
    } catch (e) {
      errors.push({ file, error: e });
      parts.push(`console.error(${JSON.stringify(`Unable to load preload script: ${file}`)});`);
      continue;
    }
    if (text.startsWith('#!')) text = `//${text}`;
    const bad = preloadSyntaxError(text, file);
    if (bad) {
      errors.push({ file, error: bad });
      parts.push(`console.error(${JSON.stringify(`Unable to load preload script: ${file}\n${bad.message}`)});`);
      continue;
    }
    parts.push(
      `unboundRuntime.runPreload(${JSON.stringify(file)}, function (require, process, module, exports, __filename, __dirname, global, setImmediate, clearImmediate) {\n${text}\n});`,
    );
  }
  parts.push('unboundRuntime.done();', '})();', `//# sourceURL=unbound-electron-preload.js`);
  return { text: parts.join('\n'), errors };
}

module.exports = { buildPreload };
