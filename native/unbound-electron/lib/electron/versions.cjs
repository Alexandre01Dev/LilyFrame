'use strict';
// The versions unbound-electron says it is.
//
// `electron` is the Electron API version emulated (an app checks it for features; VS Code is built against 43.8.3),
// UNBOUND_ELECTRON_VERSION overrides it. There is no Chromium: `chrome` is '0.0.0.0' (an honest "none" that still parses),
// and `lilyframe` names the runtime. They are the renderer's `process.versions`, and register.cjs adds them to the main
// process's (UNBOUND_ELECTRON_MARK_VERSIONS=0 does not): an app reads `process.versions.electron` to know it runs in
// Electron.

const os = require('node:os');
const { execFileSync } = require('node:child_process');

const electron = process.env.UNBOUND_ELECTRON_VERSION || '43.8.3';
const lilyframe = '0.1.0';
const chrome = '0.0.0.0';

let system = null;
/** The system's version as Electron's `process.getSystemVersion()` says it (macOS: `sw_vers -productVersion`). */
function systemVersion() {
  if (system !== null) return system;
  system = os.release();
  if (process.platform === 'darwin') {
    try {
      system = execFileSync('/usr/bin/sw_vers', ['-productVersion'], { encoding: 'utf8', timeout: 2000 }).trim() || system;
    } catch {}
  } else if (process.platform === 'win32' && typeof os.version === 'function') {
    system = os.release();
  }
  return system;
}

/** The default user agent (app.userAgentFallback's until an app sets one; a session's and a page's until they do). */
function userAgent() {
  return `Mozilla/5.0 (${process.platform === 'darwin' ? 'Macintosh; Intel Mac OS X 10_15_7' : process.platform}) AppleWebKit/537.36 (KHTML, like Gecko) LilyFrame/${lilyframe} Electron/${electron} Safari/537.36`;
}

/** A renderer's `process.versions`. */
function renderer() {
  return { ...process.versions, electron, chrome, lilyframe };
}

module.exports = { electron, chrome, lilyframe, renderer, systemVersion, userAgent };
