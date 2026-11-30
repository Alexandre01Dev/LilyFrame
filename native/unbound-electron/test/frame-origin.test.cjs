'use strict';
// A frame's origin as Electron's WebFrameMain gives it: Chromium's url::Origin serialized (url/origin.cc, Serialize), not
// the WHATWG URL's. A file: page's origin is "file://" there, and a page of a scheme registered as standard has a tuple
// origin of its own; Node's URL gives "null" for both. Claude desktop refuses any IPC from a frame whose origin is
// "null" (an opaque origin), so its own file: window page could not read its locale ("getInitialLocale failed ... (origin
// null) did not pass origin validation").
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const REGISTER = path.join(__dirname, '..', 'lib', 'register.cjs');

/** `body` run in a main process of its own (no window is loaded, so no FrogLight starts). */
function probe(body) {
  const script = `require(${JSON.stringify(REGISTER)}).register({ kind: 'main' });
process.emitWarning = () => {};
(async () => { ${body} })().then((out) => { process.stdout.write(JSON.stringify(out)); process.exit(0); }, (e) => { process.stdout.write(JSON.stringify({ error: String(e && e.stack || e) })); process.exit(0); });`;
  return JSON.parse(execFileSync(process.execPath, ['--input-type=commonjs', '-e', script], { encoding: 'utf8', timeout: 20000 }));
}

test('a frame’s origin is serialized as Chromium serializes it: file://, a standard scheme’s own, null when opaque', () => {
  const out = probe(`
    const { protocol, WebContentsView } = require('electron');
    protocol.registerSchemesAsPrivileged([{ scheme: 'app-std', privileges: { standard: true, secure: true } }]);
    const wc = new WebContentsView().webContents;
    const at = (url) => { wc._url = url; return wc.mainFrame.origin; };
    return {
      file: at('file:///Applications/Some.app/Contents/Resources/app.asar/index.html'),
      https: at('https://claude.ai/new?x=1'),
      port: at('http://127.0.0.1:8080/a'),
      standard: at('app-std://bundle/index.html'),
      standardPort: at('app-std://bundle:81/index.html'),
      other: at('app-plain://bundle/index.html'),
      data: at('data:text/html,<p>'),
      blank: at('about:blank'),
      none: at(''),
    };`);
  assert.equal(out.error, undefined, out.error);
  assert.equal(out.file, 'file://', 'a file: page’s origin is file://, as Chromium’s url::Origin serializes it');
  assert.equal(out.https, 'https://claude.ai');
  assert.equal(out.port, 'http://127.0.0.1:8080');
  assert.equal(out.standard, 'app-std://bundle', 'a scheme registered as standard has a tuple origin');
  assert.equal(out.standardPort, 'app-std://bundle:81');
  assert.equal(out.other, 'null', 'a scheme not registered as standard has an opaque origin');
  assert.equal(out.data, 'null');
  assert.equal(out.blank, 'null');
  assert.equal(out.none, 'null');
});
