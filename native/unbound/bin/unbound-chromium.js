#!/usr/bin/env node
'use strict';
// unbound-chromium [Chrome's arguments…]: stands in for chrome.exe / msedge.exe for an app that starts the installed
// browser to show its pages (`--app=<url>`, a URL): the page opens in a FrogLight window instead, on unbound-electron,
// and no Chromium starts. Point the app at it as it lets one choose its browser (CHROME_PATH, PUPPETEER_EXECUTABLE_PATH,
// the browser's path), or run the app through `unbound`, which does that.
//
// Slice 1: the page, its window's size, position, full screen and headless. The DevTools protocol
// (--remote-debugging-port/pipe: Puppeteer, Playwright, Lorca, Carlo) is the next slice: asked for, it says so and
// ends with code 3, so that the caller does not wait for an endpoint that will not come.

const path = require('node:path');
const { spawn } = require('node:child_process');
const { parseChromeArgs } = require('../lib/chrome-args.cjs');

const VERSION = '0.1.0';
const ROOT = path.resolve(__dirname, '..', '..');

function main(argv) {
  const started = Date.now();
  const a = parseChromeArgs(argv);
  if (a.version) {
    process.stdout.write(`unbound-chromium ${VERSION} (LilyFrame FrogLight)\n`);
    return 0;
  }
  if (a.unsupported.length) {
    process.stderr.write(`unbound-chromium: not yet: ${a.unsupported.join(' ')} (the DevTools protocol is unbound-chromium's next slice)\n`);
    return 3;
  }
  if (a.unknown.length && process.env.UNBOUND_CHROMIUM_QUIET !== '1') process.stderr.write(`unbound-chromium: left aside: ${a.unknown.join(' ')}\n`);
  if (a.urls.length > 1) process.stderr.write(`unbound-chromium: one window: ${a.urls.slice(1).join(' ')} not opened\n`);
  const env = {
    ...process.env,
    UNBOUND_CHROMIUM: JSON.stringify({ url: a.url, width: a.width, height: a.height, x: a.x, y: a.y, headless: a.headless, fullscreen: a.fullscreen, maximized: a.maximized }),
    UNBOUND_CHROMIUM_STARTED: String(Number(process.env.UNBOUND_CHROMIUM_STARTED) || started),
  };
  if (a.headless) env.UNBOUND_ELECTRON_FROGLIGHT_ARGS = `${env.UNBOUND_ELECTRON_FROGLIGHT_ARGS || ''} --hidden`.trim();
  const child = spawn(process.execPath, [path.join(ROOT, 'unbound-electron', 'bin', 'unbound-electron.js'), path.join(__dirname, '..', 'chromium-app')], { stdio: 'inherit', env });
  child.on('exit', (code, signal) => process.exit(code == null ? (signal ? 1 : 0) : code));
  return null;
}

if (require.main === module) {
  const code = main(process.argv.slice(2));
  if (code != null) process.exitCode = code;
}

module.exports = { main };
