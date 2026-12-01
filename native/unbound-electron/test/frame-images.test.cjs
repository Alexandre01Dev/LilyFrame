'use strict';
// Images of a third origin in an iframe of another origin, in a page from the web, drawn into canvases as a sign-in
// challenge's frame draws its pictures (Claude desktop's challenge drew blank pictures: each of its images loaded at
// 0 x 0, as the frame's realm has no 'net' and its img never asked the host). The page is served from
// http://127.0.0.1:P, the frame from http://localhost:P, the images from http://127.0.0.1:Q, with a CORS header under
// /cors/ and none under /plain/ (test/fixtures/frame-images). Checked, in the frame as Chromium runs it:
// - an img with a crossorigin attribute, CORS letting it through, loads, and a canvas it is drawn into stays readable;
// - an img without one loads, sized, and taints the canvas (its pixels are not the page's to read);
// - an img with a crossorigin attribute that CORS refuses fires its error event;
// - decode() and an img in the document load too;
// - a page's own no-cors fetch of the same image still reads nothing of it (opaque, no bytes): only an img's request
//   brings another origin's bytes, and only to the decoder.
// The page's realm, granted 'net', reads other origins through the system's HTTP stack without CORS (076-net.js): its
// refused img and its no-cors fetch are not checked here (docs/electron-compat.md says so). It runs in a window and in
// a WebContentsView. It is skipped when FrogLight, the engine or the JS bridge is not built. Only local servers are used.
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');

const ROOT = path.join(__dirname, '..');

const built = (() => {
  try {
    return !!(froglightPath() && enginePath() && bridgePath());
  } catch {
    return false;
  }
})();

/** The fixture app's `IMAGES` report; `env` added to its environment. */
async function imagesReport(env) {
  const app = path.join(__dirname, 'fixtures', 'frame-images');
  const child = spawn(process.execPath, [path.join(ROOT, 'bin', 'unbound-electron.js'), app], {
    env: { ...process.env, UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_FROGLIGHT_ARGS: '["--hidden"]', ...env },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let out = '';
  let err = '';
  child.stdout.on('data', (d) => (out += d));
  child.stderr.on('data', (d) => (err += d));
  const code = await new Promise((resolve) => {
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      resolve('timeout');
    }, 80000);
    child.on('exit', (c) => {
      clearTimeout(timer);
      resolve(c);
    });
  });
  const line = out.split('\n').find((l) => l.startsWith('IMAGES '));
  assert.ok(line, `no report (exit ${code})\n${out}\n${err.slice(-4000)}`);
  return JSON.parse(line.slice('IMAGES '.length));
}

// The 120 x 80 yellow PNG's middle pixel, read back from a canvas it was drawn into.
const YELLOW = '255,255,0,255';

function assertImages(report) {
  assert.equal(report.error, undefined, report.error);
  assert.equal(report.timedOut, undefined, JSON.stringify(report));
  assert.equal(report.frameOrigin, 'OTHER');
  assert.deepEqual(report.frame, {
    imgCors: `load 120x80 ${YELLOW}`,
    imgPlain: 'load 120x80 read: SecurityError',
    imgCorsRefused: 'error',
    imgDecode: `decoded 120x80 ${YELLOW}`,
    domImg: 'natural 120x80 complete true',
    fetchNoCors: 'opaque 0 0',
    fetchBlobUrl: `status 200 load 120x80 ${YELLOW}`,
  });
  const { imgCors, imgPlain, imgDecode, domImg, fetchBlobUrl } = report.page;
  assert.deepEqual({ imgCors, imgPlain, imgDecode, domImg, fetchBlobUrl }, {
    imgCors: `load 120x80 ${YELLOW}`,
    imgPlain: 'load 120x80 read: SecurityError',
    imgDecode: `decoded 120x80 ${YELLOW}`,
    domImg: 'natural 120x80 complete true',
    fetchBlobUrl: `status 200 load 120x80 ${YELLOW}`,
  });
}

const skip = !built && 'FrogLight, the engine or the JS bridge is not built';

test("an iframe of another origin in a window's page from the web draws a third origin's images as Chromium does", { skip, timeout: 90000 }, async () => {
  assertImages(await imagesReport({}));
});

test("an iframe of another origin in a WebContentsView's page from the web draws a third origin's images as Chromium does", { skip, timeout: 90000 }, async () => {
  assertImages(await imagesReport({ REMOTE_PAGE_VIEW: '1' }));
});
