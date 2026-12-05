'use strict';
// macOS: the app bundle the main process runs from.
//
// Electron's main process is always an app bundle's executable (Electron.app's, or the packaged app's own
// <Name>.app/Contents/MacOS/<Name>): [NSBundle mainBundle] is that bundle, and the system frameworks that need one work.
// UNUserNotificationCenter, for one, aborts a process that has none ("bundleProxyForCurrentProcess is nil:
// mainBundle.bundleURL file:///…/bin/"): Claude's desktop app's Swift addon asks for it as it loads, and took the whole
// main process down with it. unbound-electron's main process is a Node, whose folder is no bundle; on macOS it starts
// again from one of its own (bin/unbound-electron.js, once and in place).
//
// The bundle is <folder>/<identifier>.app: Contents/MacOS/<Name> is a link to this Node and Contents/Info.plist names
// the app (its name, version, and a bundle identifier). The system takes the main bundle from the path the process was
// started by, the link's; Node, its libraries and `process.execPath` stay the link's target. Nothing is copied.
//
// The identifier is not the app's own: the app's own would share the real app's preferences, notification settings and
// keychain items with it (they are the system's, by identifier, whatever HOME is). It is `unbound-electron.<name>`
// unless UNBOUND_ELECTRON_BUNDLE_ID gives one (a port that is the app). The bundle is an agent (LSUIElement): the main
// process shows no Dock icon and no menu bar of its own, its windows' FrogLights do. UNBOUND_ELECTRON_APP_BUNDLE=0 runs
// the main process from its Node as it is. The folder is the system's temporary one (os.tmpdir(), which it clears of
// what goes unused), made again when it is gone.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

/** The folder the bundles are made in. */
function bundlesFolder() {
  return path.join(os.tmpdir(), 'unbound-electron', 'bundles');
}

/** Is `file` an executable in a bundle's Contents/MacOS already (a packaged Node)? */
function inBundle(file) {
  return /\.app\/Contents\/MacOS\/[^/]+$/.test(file);
}

/** The app's name (Electron's app.getName(): productName, else name) and version, from its package.json. */
function appIdentity(appPath) {
  let pkg = {};
  try {
    pkg = JSON.parse(fs.readFileSync(path.join(appPath, 'package.json'), 'utf8'));
  } catch {}
  const name = String(pkg.productName || pkg.name || path.basename(appPath) || 'App');
  return { name, version: String(pkg.version || '0.0.0') };
}

/** `name` as a file name (no slash, colon or control character, not empty, not starting with a dot). */
function fileName(name) {
  const clean = String(name).replace(/[/:\0-\x1f\x7f]/g, '-').replace(/^\.+/, '').trim();
  return clean.slice(0, 200) || 'App';
}

/** A bundle identifier from `name` (letters, digits, hyphens and dots: CFBundleIdentifier's alphabet). */
function bundleIdentifier(name, env = process.env) {
  if (env.UNBOUND_ELECTRON_BUNDLE_ID) return env.UNBOUND_ELECTRON_BUNDLE_ID;
  const part = String(name).normalize('NFKD').replace(/\p{M}/gu, '').replace(/[^A-Za-z0-9.-]+/g, '-').replace(/^[-.]+|(?<![-.])[-.]+$/g, '').toLowerCase();
  return `unbound-electron.${part || 'app'}`;
}

function xml(s) {
  return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/** The bundle's Info.plist. */
function infoPlist({ id, name, executable, version }) {
  const entries = [
    ['CFBundleIdentifier', id],
    ['CFBundleName', name],
    ['CFBundleDisplayName', name],
    ['CFBundleExecutable', executable],
    ['CFBundlePackageType', 'APPL'],
    ['CFBundleShortVersionString', version],
    ['CFBundleVersion', version],
    ['CFBundleInfoDictionaryVersion', '6.0'],
  ];
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    '<dict>',
    ...entries.map(([k, v]) => `\t<key>${k}</key>\n\t<string>${xml(v)}</string>`),
    '\t<key>LSUIElement</key>\n\t<true/>',
    '</dict>',
    '</plist>',
    '',
  ].join('\n');
}

/** `file` holds `content`, written through a file of its own and renamed (another run may be writing it too). */
function writeIfChanged(file, content) {
  try {
    if (fs.readFileSync(file, 'utf8') === content) return;
  } catch {}
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, content);
  fs.renameSync(tmp, file);
}

/** `link` is a link to `target`, made through a link of its own and renamed. */
function linkTo(link, target) {
  try {
    if (fs.readlinkSync(link) === target) return;
  } catch {}
  const tmp = `${link}.${process.pid}.tmp`;
  try {
    fs.unlinkSync(tmp);
  } catch {}
  fs.symlinkSync(target, tmp);
  fs.renameSync(tmp, link);
}

/**
 * The bundle for the app at `appPath`, made or brought up to date: { bundle, executable, id, name } (executable is the
 * path to start the main process by).
 */
function ensureBundle({ appPath, node = process.execPath, folder = bundlesFolder(), env = process.env }) {
  const { name, version } = appIdentity(appPath);
  const id = bundleIdentifier(name, env);
  const executable = fileName(name);
  const bundle = path.join(folder, `${fileName(id)}.app`);
  const macos = path.join(bundle, 'Contents', 'MacOS');
  fs.mkdirSync(macos, { recursive: true });
  writeIfChanged(path.join(bundle, 'Contents', 'Info.plist'), infoPlist({ id, name, executable, version }));
  writeIfChanged(path.join(bundle, 'Contents', 'PkgInfo'), 'APPL????');
  const exe = path.join(macos, executable);
  linkTo(exe, node);
  return { bundle, executable: exe, id, name };
}

/**
 * The executable the main process of the app at `appPath` starts again by, on macOS (its bundle's), or null: not on
 * macOS, UNBOUND_ELECTRON_APP_BUNDLE=0, a Node in a bundle already, or a bundle that could not be made (said once).
 */
function mainExecutable({ appPath, node = process.execPath, platform = process.platform, env = process.env, folder }) {
  if (platform !== 'darwin' || env.UNBOUND_ELECTRON_APP_BUNDLE === '0' || inBundle(node)) return null;
  try {
    return ensureBundle({ appPath, node, folder, env }).executable;
  } catch (e) {
    process.stderr.write(`unbound-electron: no app bundle for the main process (${e.message}): it runs from its Node, and what needs a bundle (notifications) does not work\n`);
    return null;
  }
}

/**
 * The bundle's executable this process was started by (macOS: the main process started again from its bundle, or a
 * process started from it in turn), or null. Electron's utility processes and the forks of its Node run from the app's
 * executable too (`process.execPath` is it there), so they have the main process's main bundle; here they are started
 * by this path rather than by Node's (lib/electron/utility.cjs, lib/js-flags.cjs's forkOptions).
 */
function startedFrom({ argv0 = process.argv0, platform = process.platform } = {}) {
  if (platform !== 'darwin' || typeof argv0 !== 'string' || !path.isAbsolute(argv0) || !inBundle(argv0)) return null;
  return fs.existsSync(argv0) ? argv0 : null;
}

module.exports = { bundlesFolder, inBundle, appIdentity, bundleIdentifier, infoPlist, ensureBundle, mainExecutable, startedFrom };
