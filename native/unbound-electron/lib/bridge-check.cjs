'use strict';
// Whether the JS bridge a window will run on has what unbound-electron's windows need of it.
//
// The bridge is built apart (a checkout's native/lilyframe-jsbridge/target, or a package's native/<platform>/), so it
// can be older than this unbound-electron: one built before the fixes below opens the window, then fails deep in the
// app (VS Code's workbench: "SyntaxError: Unexpected token '.'", its style sheets parsed as JavaScript because the
// import map it inserts was ignored). Each fix is found by a line of the bridge's DOM source, which the bridge carries
// as it is (include_str!): no build of it lacks its own source text. test/bridge-check.test.cjs checks each line is in
// the bridge's sources still, so that a change to one of them changes it here too, and that it came with the commit
// named, so that a bridge built before that commit is refused.
//
// A change of the bridge that an app's windows need brings its line here: a bridge without it passes otherwise, and
// the app fails in a window (one built before the lines of 22b960e2 to 6b062b5c, which came to main together in
// 5835066b, passed until they were added). A change of the bridge's Rust has no text of its own in it: the parser
// adding a text node's characters in place (afe43107), which came in that same merge, is stood for by its lines.

const fs = require('node:fs');
const path = require('node:path');

/** What the windows need of the bridge: what it is, the LilyFrame commit that brought it, a line of its source. */
const BRIDGE_FEATURES = [
  { what: 'an import map a script inserts', since: 'c3bcea4e', file: '09-host.js', text: 'else addImportMap(N.string(id, 4));' },
  { what: 'MessagePorts transferred by window.postMessage', since: 'c3bcea4e', file: '07-window.js', text: 'messageInto(message, options.transfer)' },
  { what: 'blob: and data: modules', since: 'c3bcea4e', file: '09-host.js', text: '/^(blob|data):/i.test(url) ? workerScriptText(url)' },
  { what: "relList.supports() answering Chromium's rel keywords", since: '22b960e2', file: '03-html.js', text: "case 't': d = { get() { return tokenListOf(this[ID], attr, def); }" },
  { what: "the scripts an app scheme's page adds and the modules it imports", since: 'd85e4870', file: '09-host.js', text: 'const address = code === undefined || code === null ? scriptAddress(src) : null;' },
  { what: "a style sheet link's load and error events", since: '850b85bc', file: '09-host.js', text: "if (sheetLink(id)) fireEvent(wrap(id), new Event(sheetExists(href) ? 'load' : 'error'));" },
  { what: "an http page's own files asked for by their path", since: '850b85bc', file: '09-host.js', text: 'if (u.protocol === page.protocol && u.host === page.host && /^(https?|file):$/.test(page.protocol))' },
  { what: "a standard scheme's origin", since: '6a05598c', file: '09-host.js', text: "for (const scheme of m.standardSchemes) if (typeof scheme === 'string'" },
  { what: "a web page's cookies and navigations as its main process's", since: '6b062b5c', file: '07-window.js', text: 'const ownNetwork = networkPage && /^https?:/i.test(target.href);' },
];

const known = new Map();

/**
 * The features of `features` whose line is not in the file `bridge` (read a chunk at a time, so that a bridge of tens
 * of megabytes is never in memory at once). Remembered per file, size and modification time.
 */
function bridgeLacks(bridge, features = BRIDGE_FEATURES, chunk = 1 << 20) {
  const stat = fs.statSync(bridge);
  const key = `${bridge}\0${stat.size}\0${stat.mtimeMs}\0${features.map((f) => f.text).join('\0')}`;
  if (known.has(key)) return known.get(key);
  const needles = features.map((f) => Buffer.from(f.text, 'utf8'));
  const overlap = Math.max(0, ...needles.map((n) => n.length)) - 1;
  const found = needles.map(() => false);
  const buffer = Buffer.alloc(chunk + overlap);
  const fd = fs.openSync(bridge, 'r');
  try {
    let kept = 0;
    for (let position = 0; found.includes(false); ) {
      const read = fs.readSync(fd, buffer, kept, chunk, position);
      if (read === 0) break;
      position += read;
      const window = buffer.subarray(0, kept + read);
      needles.forEach((n, i) => (found[i] ||= window.includes(n)));
      // (The end of this chunk starts the next one, for a line that straddles them.)
      kept = Math.min(overlap, window.length);
      window.copy(buffer, 0, window.length - kept);
    }
  } finally {
    fs.closeSync(fd);
  }
  const lacks = features.filter((_, i) => !found[i]);
  known.set(key, lacks);
  return lacks;
}

/**
 * The V8 library already on disk in the bridge's crate, for its build to take rather than download (cargo's
 * environment, '' when there is none). On macOS on ARM64 the crate builds V8 with pointer compression (its Cargo.toml),
 * whose library and binding are their own (target/rusty_v8_ptrcomp, where the crate's build downloads them): the
 * full-pointer library rusty_v8 built in gn_out would give a bridge with neither its cage nor its binding.
 */
function localV8(crate, platform = process.platform, arch = process.arch) {
  if (platform === 'darwin' && arch === 'arm64') {
    const dir = path.join(crate, 'target', 'rusty_v8_ptrcomp');
    const archive = path.join(dir, 'librusty_v8_ptrcomp_release_aarch64-apple-darwin.a.gz');
    const binding = path.join(dir, 'src_binding_ptrcomp_release_aarch64-apple-darwin.rs');
    return fs.existsSync(archive) && fs.existsSync(binding) ? `RUSTY_V8_ARCHIVE=${archive} RUSTY_V8_SRC_BINDING_PATH=${binding} ` : '';
  }
  const archive = path.join(crate, 'target', 'release', 'gn_out', 'obj', platform === 'win32' ? 'rusty_v8.lib' : 'librusty_v8.a');
  return fs.existsSync(archive) ? `RUSTY_V8_ARCHIVE=${archive} ` : '';
}

/** What to do about a bridge that lacks something: build it again where it was built, or make the package again. */
function rebuildAdvice(bridge, platform = process.platform, arch = process.arch) {
  const parts = path.resolve(bridge).split(path.sep);
  const at = parts.lastIndexOf('lilyframe-jsbridge');
  if (at > 0 && parts[at + 1] === 'target') {
    const crate = parts.slice(0, at + 1).join(path.sep);
    const env = localV8(crate, platform, arch);
    return `Build it again from a current LilyFrame (cd ${crate} && ${env}cargo build --release --lib --features v8 --target-dir target/v8, which unbound-electron picks first)`;
  }
  return 'Make this unbound_electron package again from a current LilyFrame (tools/make-package.cjs)';
}

/**
 * Why the windows cannot run on `bridge` (null when they can, or when there is no bridge to look at); `instead` the
 * other way out the message offers.
 */
function bridgeProblem(bridge, { features = BRIDGE_FEATURES, instead = 'name another bridge with FROG_JSBRIDGE (UNBOUND_ELECTRON_BRIDGE_CHECK=0 runs on this one anyway)' } = {}) {
  if (!bridge || !fs.existsSync(bridge)) return null;
  const lacks = bridgeLacks(bridge, features);
  if (lacks.length === 0) return null;
  const built = fs.statSync(bridge).mtime;
  const since = [...new Set(lacks.map((f) => f.since))].join(', ');
  return (
    `the JS bridge ${bridge} (built ${built.toISOString().replace('T', ' ').slice(0, 16)} UTC) is older than this unbound-electron: ` +
    `it lacks ${lacks.map((f) => f.what).join('; ')} (LilyFrame ${since}), and an app's windows would fail on it. ` +
    `${rebuildAdvice(bridge)}, or ${instead}.`
  );
}

module.exports = { BRIDGE_FEATURES, bridgeLacks, bridgeProblem, rebuildAdvice };
