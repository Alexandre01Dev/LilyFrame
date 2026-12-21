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
    // The existing addon can answer synchronously without another process.
    // Keep sw_vers for compatibility overrides and older or absent addons.
    if (process.env.SYSTEM_VERSION_COMPAT === undefined) {
      try {
        const current = require('../cocoa.cjs').systemVersion();
        if (typeof current === 'string' && /^\d+\.\d+(?:\.\d+)?$/.test(current)) return (system = current);
      } catch {}
    }
    try {
      system = execFileSync('/usr/bin/sw_vers', ['-productVersion'], { encoding: 'utf8', timeout: 2000 }).trim() || system;
    } catch {}
  } else if (process.platform === 'win32' && typeof os.version === 'function') {
    system = os.release();
  }
  return system;
}

/**
 * The user's own user agent, when they gave one: UNBOUND_ELECTRON_USER_AGENT, else Chromium's `--user-agent=` switch on
 * the command line (content/public/common/content_switches.cc, kUserAgent), else LILYFRAME_USER_AGENT (LilyFrame's own
 * setting). It stands in for the default below, as the switch does for Chromium's, and an app still builds on it as it
 * would on the default (Claude desktop's Windows MSIX build appends " MSIX" to app.userAgentFallback; its macOS build
 * leaves the fallback as it is). It is the user's setting (scalpel's "User agent" field and its `--user-agent` option
 * set the variable): unbound-electron never supplies a value for it.
 */
function userAgentOverride() {
  const env = process.env.UNBOUND_ELECTRON_USER_AGENT;
  if (env && env.trim()) return env.trim();
  const arg = process.argv.find((a) => a.startsWith('--user-agent='));
  const value = arg ? arg.slice('--user-agent='.length).trim() : '';
  if (value) return value;
  const lilyframeOwn = process.env.LILYFRAME_USER_AGENT;
  return (lilyframeOwn && lilyframeOwn.trim()) || null;
}

/**
 * The default user agent (app.userAgentFallback's until an app sets one; a session's and a page's until they do), built
 * as Electron's BuildApplicationUserAgent (shell/common/application_info.cc): the app's name, its spaces removed, and its
 * version come first (`Claude/1.2.3`), unless the name is Electron's own; then the engine's product and Electron's.
 * LilyFrame stands where Electron has `Chrome/<version>`: the engine is LilyFrame, not Chromium. `app` is the app object
 * (getName, getVersion), read on each call as Electron rebuilds its string when the name or version changes.
 */
function userAgent(app) {
  const own = userAgentOverride();
  if (own) return own;
  const name = app ? String(app.getName() || '').replace(/ /g, '') : '';
  const product = name && name !== 'Electron' ? `${name}/${app.getVersion()} ` : '';
  return `Mozilla/5.0 (${process.platform === 'darwin' ? 'Macintosh; Intel Mac OS X 10_15_7' : process.platform}) AppleWebKit/537.36 (KHTML, like Gecko) ${product}LilyFrame/${lilyframe} Electron/${electron} Safari/537.36`;
}

/** A renderer's `process.versions`. */
function renderer() {
  return { ...process.versions, electron, chrome, lilyframe };
}

module.exports = { electron, chrome, lilyframe, renderer, systemVersion, userAgent, userAgentOverride };
