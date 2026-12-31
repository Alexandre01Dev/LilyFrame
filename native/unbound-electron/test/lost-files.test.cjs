'use strict';
// A file of the web that a page names and does not get is said in the page's console, with its address and why, in Chromium's
// words: a module whose connection was cut took its page's whole script with it, and nothing said so. What Chromium does of
// such a request is what is done here: sent again once on a connection kept that the server had closed, never on a new one.
const test = require('node:test');
const assert = require('node:assert/strict');
const { probe } = require('./helpers.cjs');

test('a script, a module, a sheet or a font that does not come is told to the console, with its address and why', () => {
  const out = probe(`
    const http = require('node:http');
    const { BrowserWindow } = require('electron');
    const { protocol, ...lib } = require(${JSON.stringify(require.resolve('../lib/electron/protocol.cjs'))});
    const heard = {};
    const server = http.createServer((req, res) => {
      const path = req.url;
      heard[path] = (heard[path] || 0) + 1;
      if (path.startsWith('/cut') || (path === '/once.js' && heard[path] === 1)) return void req.socket.resetAndDestroy();
      if (path === '/gone.css') return void res.writeHead(404, { 'content-type': 'text/css' }).end('none');
      res.writeHead(200, { 'content-type': path === '/page.js' ? 'text/html' : 'text/javascript', connection: path === '/kept.js' ? 'keep-alive' : 'close' }).end('1');
    });
    await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
    server.unref();
    const at = 'http://127.0.0.1:' + server.address().port;
    const wc = new BrowserWindow({ show: false }).webContents;
    wc._url = at + '/';
    const said = [];
    wc.on('console-message', (e) => said.push([e.level, e.message, e.sourceId.replace(at, '')]));
    const got = {};
    const get = async (path, resourceType, more = {}) => { got[path] = !!(await lib.resolveToFile(at + path, { webContents: wc, resourceType, initiator: at + '/', ...more })); };
    await get('/there.js', 'script');
    await get('/cut.js', 'script');
    await get('/cut-module.js', 'script', { module: 'same-origin' });
    await get('/cut.css', 'stylesheet');
    await get('/cut.woff2', 'font');
    await get('/gone.css', 'stylesheet');
    await get('/page.js', 'script', { module: 'same-origin' });
    await get('/kept.js', 'script');
    await get('/once.js', 'script');
    server.closeAllConnections();
    return { got, said, heard };`);
  assert.equal(out.error, undefined, out.error);
  const reset = 'Failed to load resource: net::ERR_CONNECTION_RESET';
  assert.deepEqual(out.got, { '/there.js': true, '/cut.js': false, '/cut-module.js': false, '/cut.css': false, '/cut.woff2': false, '/gone.css': false, '/page.js': false, '/kept.js': true, '/once.js': true });
  assert.deepEqual(out.said, [
    ['error', reset, '/cut.js'],
    ['error', reset, '/cut-module.js'],
    ['error', reset, '/cut.css'],
    ['error', reset, '/cut.woff2'],
    ['error', 'Failed to load resource: the server responded with a status of 404 (Not Found)', '/gone.css'],
    ['error', 'Failed to load module script: Expected a JavaScript-or-Wasm module script but the server responded with a MIME type of "text/html". Strict MIME type checking is enforced for module scripts per HTML spec.', '/page.js'],
  ]);
  // (Chromium 152 asks as many times: a new connection cut is not tried again, one kept is.)
  assert.deepEqual([out.heard['/cut.js'], out.heard['/cut-module.js'], out.heard['/once.js']], [1, 1, 2]);
});
