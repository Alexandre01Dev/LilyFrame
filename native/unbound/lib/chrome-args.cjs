'use strict';
// Chrome's command line, as unbound-chromium understands it: what to open and how, what it cannot do yet, what it
// leaves aside. Chrome's switches are `--name` or `--name=value` (never `--name value`); anything else is a URL or a
// path to open.

const path = require('node:path');
const { pathToFileURL } = require('node:url');

/** Switches that change nothing for a FrogLight window (Chrome's start-up, its profile, its updater…). */
const IGNORED = new Set([
  'no-first-run', 'no-default-browser-check', 'new-window', 'disable-extensions', 'disable-gpu', 'disable-sync',
  'disable-background-networking', 'disable-default-apps', 'disable-translate', 'disable-features', 'enable-features',
  'disable-popup-blocking', 'mute-audio', 'no-sandbox', 'disable-dev-shm-usage', 'hide-scrollbars', 'incognito',
  'profile-directory', 'disk-cache-dir', 'lang', 'force-device-scale-factor', 'disable-renderer-backgrounding',
  'disable-background-timer-throttling', 'disable-backgrounding-occluded-windows', 'disable-ipc-flooding-protection',
  'password-store', 'use-mock-keychain', 'metrics-recording-only', 'test-type', 'allow-pre-commit-input',
  'disable-hang-monitor', 'disable-prompt-on-repost', 'disable-client-side-phishing-detection', 'disable-component-update',
  'disable-breakpad', 'export-tagged-pdf', 'enable-automation', 'disable-infobars', 'autoplay-policy', 'user-data-dir',
]);

/** Switches it does not do yet: said, and refused when they are what the caller relies on. */
const NOT_YET = new Set(['remote-debugging-port', 'remote-debugging-pipe', 'remote-debugging-address', 'load-extension', 'print-to-pdf', 'screenshot', 'dump-dom']);

function toUrl(text, cwd = process.cwd()) {
  if (/^[a-z][a-z0-9+.-]*:/i.test(text) && !/^[a-z]:[\\/]/i.test(text)) return text;
  return pathToFileURL(path.resolve(cwd, text)).href;
}

/**
 * `{ url, width, height, x, y, headless, fullscreen, maximized, userDataDir, version, unsupported, ignored, unknown }`
 * from Chrome's arguments.
 */
function parseChromeArgs(argv, cwd = process.cwd()) {
  const out = { url: null, urls: [], headless: false, fullscreen: false, maximized: false, version: false, unsupported: [], ignored: [], unknown: [] };
  for (const arg of argv) {
    if (!arg.startsWith('--')) {
      if (arg.trim()) out.urls.push(toUrl(arg, cwd));
      continue;
    }
    const eq = arg.indexOf('=');
    const name = (eq < 0 ? arg.slice(2) : arg.slice(2, eq)).toLowerCase();
    const value = eq < 0 ? null : arg.slice(eq + 1);
    switch (name) {
      case 'app':
        if (value) out.url = toUrl(value, cwd);
        break;
      case 'window-size': {
        const m = /^(\d+)[,x](\d+)$/.exec(value || '');
        if (m) [out.width, out.height] = [Number(m[1]), Number(m[2])];
        break;
      }
      case 'window-position': {
        const m = /^(-?\d+),(-?\d+)$/.exec(value || '');
        if (m) [out.x, out.y] = [Number(m[1]), Number(m[2])];
        break;
      }
      case 'headless':
        out.headless = true;
        break;
      case 'kiosk':
      case 'start-fullscreen':
        out.fullscreen = true;
        break;
      case 'start-maximized':
        out.maximized = true;
        break;
      case 'version':
      case 'product-version':
        out.version = true;
        break;
      default:
        if (name === 'user-data-dir') out.userDataDir = value;
        if (NOT_YET.has(name)) out.unsupported.push(arg);
        else if (IGNORED.has(name)) out.ignored.push(arg);
        else out.unknown.push(arg);
    }
  }
  if (!out.url) out.url = out.urls[0] || null;
  return out;
}

module.exports = { parseChromeArgs, toUrl };
