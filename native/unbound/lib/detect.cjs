'use strict';
// unbound-detect: which web engine an unknown app embeds, and whether LilyFrame can run it unbound (and with which
// backend), or why not. It reads file names, the PE headers of the app's executables and libraries (imports, exports,
// version resources, lib/pe.cjs), the frameworks of a macOS bundle, and searches a few markers in the main executable.
// It runs nothing of the app.
//
// The `unbound` entry point (bin/unbound.js) asks it first, before attempting anything; bin/unbound-detect.js is the
// same as a command. docs/unbound.md lists the backends and the rules.

const fs = require('node:fs');
const path = require('node:path');
const { readPe } = require('./pe.cjs');

/**
 * The backends, by what they need of the app. `ready` is whether this checkout can run an app on it today; `then` what
 * running one takes.
 */
const BACKENDS = Object.freeze({
  'unbound-electron': { ready: true, then: 'its main process runs in Node with LilyFrame\'s electron module, each window in FrogLight (native/unbound-electron)' },
  'unbound-tauri': { ready: true, then: 'rebuilt with tauri-runtime-froglight as its Tauri runtime (one line: tauri::Builder::<FrogRuntime<_>>); its binary as it is runs on WebView2 (native/unbound-tauri)' },
  'unbound-chromium': { ready: true, then: 'the browser it starts is unbound-chromium (CHROME_PATH or the browser\'s path pointed at it), which opens the page in FrogLight (native/unbound/bin/unbound-chromium.js)' },
  'webview2-shim': { ready: false, then: 'WEBVIEW2_BROWSER_EXECUTABLE_FOLDER pointed at LilyFrame\'s WebView2 runtime, whose EmbeddedBrowserWebView.dll answers over FrogLight (planned)' },
  'cef-shim': { ready: false, then: 'its libcef replaced by LilyFrame\'s, the CEF C API over FrogLight, windowed mode (planned)' },
  'unbound-nwjs': { ready: false, then: 'its package run as unbound-electron runs an app, Node in its windows\' pages excepted (planned)' },
});

const MAX_SCAN = 96 * 1024 * 1024;

/** Whether `file` holds any of `needles` (ASCII), read in chunks, at most MAX_SCAN bytes. The needles found. */
function scan(file, needles) {
  const found = new Set();
  let fd;
  try {
    fd = fs.openSync(file, 'r');
  } catch {
    return found;
  }
  try {
    const bufs = needles.map((n) => [n, Buffer.from(n, 'latin1'), Buffer.from(n, 'utf16le')]);
    const longest = Math.max(...bufs.map(([, a, w]) => Math.max(a.length, w.length)));
    const chunk = Buffer.alloc(4 * 1024 * 1024);
    let carry = Buffer.alloc(0);
    let pos = 0;
    while (pos < MAX_SCAN && found.size < needles.length) {
      const n = fs.readSync(fd, chunk, 0, chunk.length, pos);
      if (n <= 0) break;
      const hay = Buffer.concat([carry, chunk.subarray(0, n)]);
      for (const [name, a, w] of bufs) if (!found.has(name) && (hay.indexOf(a) >= 0 || hay.indexOf(w) >= 0)) found.add(name);
      carry = hay.subarray(Math.max(0, hay.length - longest));
      pos += n;
    }
  } finally {
    fs.closeSync(fd);
  }
  return found;
}

function exists(p) {
  try {
    fs.accessSync(p);
    return true;
  } catch {
    return false;
  }
}

function list(dir) {
  try {
    return fs.readdirSync(dir);
  } catch {
    return [];
  }
}

/** The files of `dir` and of its subfolders, at most `depth` deep and `limit` entries, as relative paths. */
function walk(dir, depth = 3, limit = 20000) {
  const out = [];
  const go = (rel, d) => {
    if (out.length >= limit) return;
    for (const name of list(path.join(dir, rel))) {
      const r = rel ? path.join(rel, name) : name;
      let st;
      try {
        st = fs.lstatSync(path.join(dir, r));
      } catch {
        continue;
      }
      if (st.isDirectory()) {
        out.push(r + path.sep);
        // (node_modules can be huge and holds no engine the app runs: an app's own folders only.)
        if (d < depth && name !== 'node_modules' && !name.startsWith('.')) go(r, d + 1);
      } else out.push(r);
      if (out.length >= limit) return;
    }
  };
  go('', 0);
  return out;
}

/**
 * The app's folder and main executable from what was given: a folder, an executable, a macOS .app bundle or its
 * Contents, or a script.
 */
function locate(target) {
  const abs = path.resolve(target);
  let st;
  try {
    st = fs.statSync(abs);
  } catch {
    return { error: `${target}: not found` };
  }
  if (st.isDirectory()) {
    if (/\.app$/i.test(abs) || exists(path.join(abs, 'Contents', 'Info.plist'))) {
      const contents = exists(path.join(abs, 'Contents')) ? path.join(abs, 'Contents') : abs;
      const macos = path.join(contents, 'MacOS');
      const main = list(macos).map((n) => path.join(macos, n)).find((p) => fs.statSync(p).isFile()) || null;
      return { dir: contents, main, bundle: true };
    }
    // The biggest executable at the top is the app's (installers and helpers are smaller); a folder with none is
    // still searched (an Electron app's folder, an NW.js package).
    const exes = list(abs)
      .filter((n) => /\.exe$/i.test(n) && !/^(unins|uninstall|update|squirrel|crashpad|notification_helper|elevation_service)/i.test(n))
      .map((n) => ({ p: path.join(abs, n), size: fs.statSync(path.join(abs, n)).size }))
      .sort((a, b) => b.size - a.size);
    const posix = list(abs).filter((n) => !n.includes('.') && fs.statSync(path.join(abs, n)).isFile()).map((n) => path.join(abs, n));
    return { dir: abs, main: exes.length ? exes[0].p : posix[0] || null, bundle: false };
  }
  // (An executable in a folder it shares with many others, System32 or a bin folder: only its own files say what it is.)
  const dir = path.dirname(abs);
  const windir = (process.env.WINDIR || process.env.SystemRoot || '').toLowerCase();
  const shared = list(dir).length > 300 || (windir && dir.toLowerCase().startsWith(windir));
  return { dir, main: abs, bundle: false, shared };
}

/**
 * The verdict on `target` (a folder, an executable or a .app): `{ target, dir, main, engine, flavor, version, backend,
 * can, ready, why, evidence, then }`.
 *
 * - `engine`: electron, tauri, webview2, chrome-launcher, cef, nwjs, qtwebengine, chromium, none.
 * - `can`: LilyFrame can run it unbound (now or once its backend is built); `ready`: the launcher has a usable entry point for this target.
 */
function detect(target) {
  const where = locate(target);
  if (where.error) return { target, engine: 'none', can: false, ready: false, why: where.error, evidence: [] };
  const { dir, main } = where;
  const files = where.shared ? [] : walk(dir, where.bundle ? 4 : 3);
  const lower = files.map((f) => f.toLowerCase().replaceAll('\\', '/'));
  const has = (re) => lower.find((f) => re.test(f));
  const evidence = [];
  const note = (what) => evidence.push(what);
  const verdict = (engine, extra) => {
    const backend = extra.backend || null;
    const b = backend ? BACKENDS[backend] : null;
    return {
      target,
      dir,
      main,
      engine,
      flavor: extra.flavor || null,
      version: extra.version || null,
      backend,
      ...(extra.appDir ? { appDir: extra.appDir } : {}),
      can: !!backend,
      ready: !!(b && b.ready && extra.ready !== false),
      why: extra.why,
      then: b ? b.then : null,
      evidence,
    };
  };
  const pe = (rel) => readPe(path.join(dir, rel));
  const mainPe = main ? readPe(main) : null;
  const mainImports = mainPe ? mainPe.imports.map((i) => i.toLowerCase()) : [];

  // ---- Electron: the app's code beside an Electron build. ----
  const asar = has(/(^|\/)resources\/(app\.asar|app\/package\.json|default_app\.asar)$/);
  const electronFw = has(/electron framework\.framework\/$/);
  if (asar || electronFw) {
    note(asar ? `resources: ${asar}` : `framework: ${electronFw}`);
    let version = null;
    const v = path.join(dir, 'version');
    if (exists(v)) version = fs.readFileSync(v, 'utf8').trim().slice(0, 40);
    if (!version && main) {
      const m = scan(main, ['Electron/']);
      if (m.size) note('marker: Electron/ in the main executable');
    }
    const appDir = [path.join(dir, 'resources', 'app'), path.join(dir, 'Resources', 'app'), dir].find((folder) => {
      try {
        const pkg = JSON.parse(fs.readFileSync(path.join(folder, 'package.json'), 'utf8'));
        const entry = path.resolve(folder, pkg.main || 'index.js');
        return [entry, entry + '.js'].some((p) => exists(p) && fs.statSync(p).isFile());
      } catch { return false; }
    });
    return verdict('electron', { backend: 'unbound-electron', version, appDir, ready: !!appDir,
      why: appDir ? 'an unpacked Electron app with a main script' : 'prepare an unpacked resources/app with package.json and its main script first' });
  }

  // ---- NW.js. ----
  const nw = has(/(^|\/)(nw\.dll|nw_elf\.dll|package\.nw|nwjs framework\.framework\/)$/);
  if (nw) {
    note(`file: ${nw}`);
    return verdict('nwjs', { backend: 'unbound-nwjs', why: 'an NW.js app: Node and the DOM share its pages, which FrogLight\'s JS world does not have yet' });
  }

  // ---- CEF (and what is built on it: CefSharp, JCEF, CEF Python). ----
  const cef = has(/(^|\/)(libcef\.dll|libcef\.so|chromium embedded framework\.framework\/)$/);
  if (cef) {
    note(`library: ${cef}`);
    const flavor = has(/cefsharp\.core(\.runtime)?\.dll$/) ? 'CefSharp (.NET)' : has(/(^|\/)jcef\.(dll|so)$/) ? 'JCEF (Java)' : has(/cefpython/) ? 'CEF Python' : null;
    if (flavor) note(`flavor: ${flavor}`);
    let version = null;
    if (cef.endsWith('.dll')) {
      const lib = pe(files[lower.indexOf(cef)]);
      if (lib) {
        version = lib.version.FileVersion || lib.version.ProductVersion || null;
        const api = lib.exports.filter((e) => /^cef_(api_hash|api_version|version_info)$/.test(e));
        if (api.length) note(`exports: ${api.join(', ')}`);
      }
    }
    const osr = main ? scan(main, ['windowless_rendering_enabled', 'OnPaint', 'cef_render_handler']).size > 0 : false;
    return verdict('cef', {
      backend: 'cef-shim',
      flavor,
      version,
      why: `a CEF app${osr ? ' (it may render off screen: that mode comes after the windowed one)' : ''}: its libcef would be LilyFrame's, the CEF C API of its version over FrogLight`,
    });
  }

  // ---- Qt WebEngine: Chromium behind Qt's C++ ABI. ----
  const qt = has(/qt[56]?webenginecore(\.dll|\.so[.\d]*)$|qtwebengineprocess(\.exe)?$|qtwebenginecore\.framework\//);
  if (qt) {
    note(`library: ${qt}`);
    return verdict('qtwebengine', { why: 'Qt WebEngine: Chromium behind Qt\'s C++ classes, whose ABI (mangled names, Qt\'s object model) no shim can stand in for' });
  }

  // ---- A whole Chromium (a browser, a fork, content_shell). ----
  const chromium = has(/(^|\/)(chrome\.dll|msedge\.dll|chrome_elf\.dll|msedge_elf\.dll|google chrome framework\.framework\/|microsoft edge framework\.framework\/)$/);
  if (chromium) {
    note(`library: ${chromium}`);
    return verdict('chromium', { why: 'a whole Chromium (a browser or a fork of one): the browser is the app, and chrome.dll\'s inner ABI is no API to stand in for' });
  }

  // ---- WebView2 (Tauri on Windows, WinUI, WPF, WinForms…): the system's Edge, not bundled. ----
  const loader = has(/(^|\/)webview2loader\.dll$/);
  const coreDll = has(/microsoft\.web\.webview2\.core\.dll$/);
  const imported = mainImports.find((i) => i === 'webview2loader.dll');
  let tauri = false;
  let staticLoader = false;
  if (main && mainPe) {
    const marks = scan(main, ['CreateCoreWebView2EnvironmentWithOptions', 'EmbeddedBrowserWebView.dll', '__TAURI_INTERNALS__', 'tauri.localhost', 'tauri://localhost', 'WEBVIEW2_BROWSER_EXECUTABLE_FOLDER']);
    staticLoader = marks.has('EmbeddedBrowserWebView.dll') || marks.has('WEBVIEW2_BROWSER_EXECUTABLE_FOLDER');
    tauri = marks.has('__TAURI_INTERNALS__') || marks.has('tauri.localhost') || marks.has('tauri://localhost');
    if (tauri) note('marker: Tauri\'s scripts in the main executable');
    if (staticLoader) note('marker: the WebView2 loader linked in (statically)');
  } else if (main) {
    // (A macOS or Linux executable: Tauri there is WKWebView or WebKitGTK.)
    const marks = scan(main, ['__TAURI_INTERNALS__', 'tauri://localhost']);
    tauri = marks.size > 0;
    if (tauri) note('marker: Tauri\'s scripts in the main executable');
  }
  if (tauri) {
    return verdict('tauri', {
      backend: 'unbound-tauri', ready: false,
      flavor: mainPe ? 'WebView2' : 'WKWebView / WebKitGTK',
      why: 'a Tauri app: tauri-runtime-froglight runs it once it is rebuilt with it' + (mainPe ? '; as it is, it would need the WebView2 shim' : ''),
    });
  }
  if (loader || coreDll || imported || staticLoader) {
    if (loader) note(`library: ${loader}`);
    if (coreDll) note(`library: ${coreDll} (.NET)`);
    if (imported) note('imports: WebView2Loader.dll');
    return verdict('webview2', { backend: 'webview2-shim', flavor: coreDll ? '.NET (Microsoft.Web.WebView2)' : 'native', why: 'a WebView2 app: it finds its runtime through WEBVIEW2_BROWSER_EXECUTABLE_FOLDER, which a LilyFrame runtime can answer' });
  }

  // ---- Apps that start the installed Chrome or Edge (--app, CDP): Lorca, Carlo, eel, chrome --app launchers. ----
  const scripts = files.filter((f) => /\.(js|cjs|mjs|py|go|json|bat|cmd|sh|ps1)$/i.test(f) && !/node_modules/i.test(f)).slice(0, 400);
  const launcherMarks = new Set();
  for (const s of [main, ...scripts.map((f) => path.join(dir, f))].filter(Boolean)) {
    for (const m of scan(s, ['--app=', '--remote-debugging-port', '--remote-debugging-pipe', 'CHROME_PATH', 'chrome.exe', 'msedge.exe', 'zserge/lorca', 'carlo.launch', 'eel.start'])) launcherMarks.add(m);
    if (launcherMarks.size >= 3) break;
  }
  const flags = ['--app=', '--remote-debugging-port', '--remote-debugging-pipe'].filter((m) => launcherMarks.has(m));
  const browser = ['CHROME_PATH', 'chrome.exe', 'msedge.exe', 'zserge/lorca', 'carlo.launch', 'eel.start'].filter((m) => launcherMarks.has(m));
  if (flags.length && browser.length) {
    note(`markers: ${[...flags, ...browser].join(', ')}`);
    const cdp = flags.some((f) => f.startsWith('--remote-debugging'));
    let executable = false;
    if (main) {
      try {
        fs.accessSync(main, fs.constants.X_OK);
        executable = process.platform === 'win32' ? /[.]exe$/i.test(main) : !/[.]exe$/i.test(main);
      } catch {}
    }
    return verdict('chrome-launcher', {
      backend: 'unbound-chromium',
      flavor: cdp ? 'drives the browser over CDP' : 'opens a page with --app',
      ready: !cdp && executable,
      why: !executable ? 'provide an executable launcher for this platform' : `it starts the installed Chrome or Edge${cdp ? ' and drives it over the DevTools protocol, which unbound-chromium answers only in part (its next slice)' : ' with --app'}: unbound-chromium stands in for that browser`,
    });
  }

  return verdict('none', { why: 'no embedded web engine found (no Electron, Tauri, WebView2, CEF, NW.js, Qt WebEngine or Chromium; no launcher of Chrome)' });
}

/** The verdict as a few lines for a person. */
function describe(v) {
  const lines = [];
  const state = !v.can ? 'cannot be unbound' : v.ready ? 'can be unbound now' : 'needs preparation or backend support';
  lines.push(`${v.target}: ${v.engine}${v.flavor ? ` (${v.flavor})` : ''}${v.version ? ` ${v.version}` : ''} — ${state}`);
  if (v.backend) lines.push(`  backend: ${v.backend}`);
  lines.push(`  why: ${v.why}`);
  if (v.then) lines.push(`  how: ${v.then}`);
  for (const e of v.evidence || []) lines.push(`  seen: ${e}`);
  return lines.join('\n');
}

module.exports = { detect, describe, locate, scan, BACKENDS };
