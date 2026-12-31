'use strict';
// Whether the JS bridge a window will run on has what unbound-electron's windows need of it, and whether it is as new
// as the checkout unbound-electron runs from.
//
// The bridge is built apart (a checkout's native/lilyframe-jsbridge/target, or a package's native/<platform>/), so it
// can be older than this unbound-electron. Two levels say so, before the app's first window:
// - the features refuse. One built before the fixes below opens the window, then fails deep in the app (VS Code's
//   workbench: "SyntaxError: Unexpected token '.'", its style sheets parsed as JavaScript because the import map it
//   inserts was ignored). Each fix is found by a line of the bridge's DOM source, embedded as text or DEFLATE.
//   A bridge without one of them is refused (bridgeProblem);
// - the build stamp warns. Every bridge carries the last commit that touched native/lilyframe-jsbridge when it was
//   built, with -dirty when that folder had changes not committed (build.rs, src/stamp.rs). From a git checkout,
//   bridgeStampCheck asks git for the commits of the checkout that touched the folder since then: a bridge that lacks
//   some, or was built from changes not committed, is said with a warning, and runs. Most of the bridge's commits are
//   not something the windows need, and a refusal for each would stop a branch's every run; what they do need is the
//   features' business. A bridge without a stamp (built before bridges had one), one stamped unknown (built without
//   git), a checkout without git, or a commit the checkout does not have is a note of one line. A package, which is no
//   checkout, compares nothing.
//
// The bridge carries its sources without their comments and their indents (lilyframe-jsbridge's lighter.rs): a line named here is
// of code, on one line. (« A missing image is asked for once », 1d8d0951, moved lines and had only a comment of its own: a bridge
// without it lacks 99e73ace too, which came after.)
//
// test/bridge-check.test.cjs checks each line is in the bridge's sources still, so that a change to one of them changes
// it here too, and that it came with the commit named, so that a bridge built before that commit is refused. A change
// of the bridge that an app's windows need brings its line here: a bridge without it passes otherwise, and the app
// fails in a window (one built before the lines of 22b960e2 to 6b062b5c, which came to main together in 5835066b,
// passed until they were added). A change of the bridge's Rust has no text of its own in it: the parser adding a text
// node's characters in place (afe43107), which came in that same merge, is stood for by its lines.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { lilyframe } = require('./lilyframe.cjs');

/** What the windows need of the bridge: what it is, the LilyFrame commit that brought it, a line of its source. */
const BRIDGE_FEATURES = [
  { what: 'an import map a script inserts', since: 'c3bcea4e', file: '09-host.js', text: 'else addImportMap(N.string(id, 4));' },
  { what: 'MessagePorts transferred by window.postMessage', since: 'c3bcea4e', file: '07-window.js', text: 'messageInto(message, options.transfer)' },
  { what: 'blob: and data: modules', since: 'c3bcea4e', file: '09-host.js', text: '/^(blob|data):/i.test(url) ? workerScriptText(url)' },
  { what: "relList.supports() answering Chromium's rel keywords", since: '22b960e2', file: '03-html.js', text: "case 't': d = { get() { return tokenListOf(this[ID], attr, def); }" },
  { what: "the scripts an app scheme's page adds and the modules it imports", since: 'd85e4870', file: '09-host.js', text: 'const address = code === undefined || code === null ? scriptAddress(src) : null;' },
  { what: "an http page's own files asked for by their path", since: '850b85bc', file: '09-host.js', text: 'if (u.protocol === page.protocol && u.host === page.host && /^(https?|file):$/.test(page.protocol))' },
  { what: "a standard scheme's origin", since: '6a05598c', file: '09-host.js', text: "for (const scheme of m.standardSchemes) if (typeof scheme === 'string'" },
  { what: "a web page's cookies and navigations as its main process's", since: '6b062b5c', file: '07-window.js', text: 'const ownNetwork = networkPage && /^https?:/i.test(target.href);' },
  { what: "a page's navigator.userAgent as its webContents' user agent", since: 'b69d853b', file: '07-window.js', text: 'get userAgent() { return pageUserAgent || defaultUserAgent; },' },
  { what: "the user's own user agent setting (LILYFRAME_USER_AGENT)", since: '6ca8167c', file: '07-window.js', text: "const defaultUserAgent = (typeof N.userAgent === 'function' && N.userAgent()) ||" },
  { what: "another origin's iframe as HTML's cross-origin WindowProxy", since: 'b5304054', file: '086-frames.js', text: "const crossOriginFallback = new Set(['then', Symbol.toStringTag" },
  { what: "postMessage needs its message, and an undefined message arrives as undefined", since: 'eca8abf0', file: '07-window.js', text: "postMessageArity(arguments.length, 'Window');" },
  { what: 'Web Animations: Element.animate, Animation, KeyframeEffect, document.timeline', since: 'b4ab2e63', file: '0867-animations.js', text: 'function animateElement(element, keyframes, options) {' },
  { what: 'document.startViewTransition (ViewTransition, its promises)', since: 'fd6af6d3', file: '0867-animations.js', text: 'function startViewTransition(callbackOptions) {' },
  { what: 'CSSAnimation and CSSTransition in getAnimations, controlled by script', since: '0175053f', file: '0867-animations.js', text: 'function cssAnimationsOf(root, subtree, scope) {' },
  { what: "the console as V8 writes it, running nothing of the page's (LFJS_CONSOLE_DETAIL for the detailed text)", since: '064eb6a8', file: '07-window.js', text: "else say('info', 'console.trace');" },
  { what: "an img's image as a record kept by its URL: natural size turned by its EXIF orientation, srcset and currentSrc, decode()", since: '26ea6b76', file: '03-html.js', text: 'function imageRecordAt(href, raw, doc, blob' },
  { what: "an iframe's image of another origin fetched through the host as an img asks it (no-cors or cors), drawn in canvases; a CORS-same-origin one keeps a canvas clean", since: 'f252020c', file: '03-html.js', text: 'function otherOriginImage(href, raw, crossOrigin) {' },
  { what: "drawImage, createPattern and createImageBitmap of an img, its pixels decoded natively and kept within a budget", since: '26ea6b76', file: '0864-canvas.js', text: 'function imagePixelsOf(rec) {' },
  { what: 'createImageBitmap(Blob) in windows and workers', since: '26ea6b76', file: '0864-canvas.js', text: 'function blobImageSource(blob, what) {' },
  { what: 'fillRect with an image pattern', since: '26ea6b76', file: '0864-canvas.js', text: 'function fillPattern(s, x, y, w, h, p) {' },
  { what: "a canvas's pixels given to the host as they are, not in base64", since: '99e73ace', file: '09-host.js', text: "if (hostCallBytes('canvas.rgba', `${h} ${w} ${height}" },
  { what: "a page from the web's fetch and XMLHttpRequest answered later, the window running meanwhile", since: '6806ad57', file: '07-window.js', text: "const r = hostJson('fetch.later', request);" },
  { what: "an img of another origin answered later, its picture kept by the host as it came", since: '644d9c49', file: '03-html.js', text: 'return hostRequestLater(request, (r, body, kept) => done(otherOriginRecord(href, raw, crossOrigin, imageAnswer(r, body), kept))) > 0;' },
  { what: "a style sheet a script adds not waited for, its load event sent once it came", since: '644d9c49', file: '09-host.js', text: 'comingScripts.push({ name, ordered: false, run: () => { come();' },
  { what: "a page from the web's module imports asked of the host at once, as soon as a module is compiled", since: '2503aebc', file: '09-host.js', text: 'hostFunctions.__lily_module_ahead = (specifiers, base) => {' },
  { what: "a page from the web's modulepreload links and later scripts asked of the host at once", since: '2503aebc', file: '09-host.js', text: "if (isHtml(id, 'link')) elementAhead(id);" },
  { what: "a blob: URL's image given to the host as the URL is made, for a style that names it", since: '9f5d9691', file: '07-window.js', text: 'putBlobImage(id, blobData.get(blob));' },
  { what: "a page's img of another origin asked of the host's network (its session) before the bridge's own", since: '6cf157a1', file: '03-html.js', text: "doc === N.main() && !imageResources.has(" },
  { what: "an img's width and height its natural size until it shows (a preloaded new Image()), then its content box", since: 'dcd9f3de', file: '03-html.js', text: "return imagesOf(id).naturals.get(id)?.[p === 'width' ? 0 : 1] ?? 0;" },
  { what: "a style sheet's and a script's load and error, made when somebody can hear them", since: '2f9700f8', file: '09-host.js', text: "else queueTask(() => fireLoadOrError(id, 'error'));" },
  { what: 'a window waits for its iframes', since: '4d239e15', file: '086-frames.js', text: 'const framesAwaited = new Map();' },
];

/** What comes before the build stamp in the bridge (src/stamp.rs), and the stamp's forms. */
const STAMP_MARKER = 'lilyframe-jsbridge-source-stamp:';
const STAMP_FORM = /^(?:[0-9a-f]{40}(?:-dirty)?|unknown)$/;
// (The bytes after the marker that hold the stamp and its NUL: 47 at most.)
const STAMP_ROOM = 64;
/** The folder whose commits the stamp names, in a checkout. */
const FOLDER = 'native/lilyframe-jsbridge';
/** Its HTML parser, the page compiler's too, in a folder of its own: its commits count as the bridge's. */
const PARSER = 'native/lilyframe-html';

// native/lilyframe-jsbridge/build.rs (compact-dom) puts both sizes before the raw DEFLATE stream.
const DOM_MARKER = Buffer.from('LFJS_DOM_v1\0');
const MAX_DOM = 8 << 20;
function compactDom(fd, offset, size) {
  const header = Buffer.alloc(8);
  if (fs.readSync(fd, header, 0, 8, offset) !== 8) return null;
  const packed = header.readUInt32LE(0);
  const length = header.readUInt32LE(4);
  if (!packed || !length || packed > MAX_DOM || length > MAX_DOM || offset + 8 + packed > size) return null;
  const data = Buffer.allocUnsafe(packed);
  if (fs.readSync(fd, data, 0, packed, offset + 8) !== packed) return null;
  try {
    const { buffer, engine } = require('node:zlib').inflateRawSync(data, { maxOutputLength: length, info: true });
    return engine.bytesWritten === packed && buffer.length === length && buffer[length - 1] === 0 ? buffer : null;
  } catch {
    return null;
  }
}

const scanned = new Map();
// What earlier processes found, from the file rememberIn reads, and what this one found since (to be written there):
// scans by their key, kept as the lines lacked and the stamp; git's lists of commits by checkout, git, commit and HEAD.
const keptScans = new Map();
const keptAnswers = new Map();
/** How many of each the file keeps, the last found. */
const REMEMBERED = 8;
let fresh = false;
// (Git's kept lists answer only once rememberIn read them: a process that keeps nothing asks each git it is given.)
let remembering = false;
const keep = (kept, key, value) => {
  kept.delete(key);
  kept.set(key, value);
  fresh = true;
};

/**
 * What the file `bridge` lacks of `features` and the build stamp it carries (null when none), in one reading of it, a
 * chunk at a time (a bridge of tens of megabytes is never in memory at once). Remembered per file, size and
 * modification time. A stamp of neither form counts as unknown.
 */
function scan(bridge, features, chunk) {
  const stat = fs.statSync(bridge);
  const key = `dom1:${bridge}\0${stat.size}\0${stat.mtimeMs}\0${chunk}\0${features.map((f) => f.text).join('\0')}`;
  if (scanned.has(key)) return scanned.get(key);
  const known = keptScans.get(key);
  if (known) {
    const facts = { lacks: features.filter((f) => known.lacks.includes(f.text)), stamp: known.stamp };
    scanned.set(key, facts);
    return facts;
  }
  const needles = features.map((f) => Buffer.from(f.text, 'utf8'));
  const marker = Buffer.from(STAMP_MARKER, 'latin1');
  const overlap = Math.max(DOM_MARKER.length, marker.length + STAMP_ROOM, ...needles.map((n) => n.length)) - 1;
  const found = needles.map(() => false);
  let stamp;
  let compact = false;
  const buffer = Buffer.alloc(chunk + overlap);
  const fd = fs.openSync(bridge, 'r');
  try {
    let kept = 0;
    for (let position = 0; stamp === undefined || (!compact && found.includes(false)); ) {
      const read = fs.readSync(fd, buffer, kept, chunk, position);
      if (read === 0) break;
      position += read;
      const window = buffer.subarray(0, kept + read);
      if (!compact) {
        const block = window.indexOf(DOM_MARKER);
        if (block < 0) needles.forEach((n, i) => (found[i] ||= window.includes(n)));
        else {
          // A marked bridge must carry the required lines in its DOM, even if other sections also contain them.
          compact = true;
          const dom = compactDom(fd, position - window.length + block + DOM_MARKER.length, stat.size);
          needles.forEach((n, i) => (found[i] = dom?.includes(n) ?? false));
        }
      }
      const at = stamp === undefined ? window.indexOf(marker) : -1;
      // (A marker too near the window's end is read whole from the next window, which starts with this one's end,
      // unless the file ends here.)
      if (at >= 0 && (at + marker.length + STAMP_ROOM <= window.length || position >= stat.size)) {
        const room = window.subarray(at + marker.length, at + marker.length + STAMP_ROOM);
        const end = room.indexOf(0);
        const text = end < 0 ? '' : room.subarray(0, end).toString('latin1');
        stamp = STAMP_FORM.test(text) ? text : 'unknown';
      }
      // (The end of this chunk starts the next one, for a line that straddles them.)
      kept = Math.min(overlap, window.length);
      window.copy(buffer, 0, window.length - kept);
    }
  } finally {
    fs.closeSync(fd);
  }
  const facts = { lacks: features.filter((_, i) => !found[i]), stamp: stamp ?? null };
  scanned.set(key, facts);
  keep(keptScans, key, { lacks: facts.lacks.map((f) => f.text), stamp: facts.stamp });
  return facts;
}

/** The features of `features` whose line is not in the file `bridge`. */
function bridgeLacks(bridge, features = BRIDGE_FEATURES, chunk = 1 << 20) {
  return scan(bridge, features, chunk).lacks;
}

/**
 * The build stamp the file `bridge` carries: a commit's 40 hex digits, the same followed by -dirty, 'unknown', or null
 * when it carries none (a bridge built before they had one). Read in the same pass as its features.
 */
function bridgeStamp(bridge, chunk = 1 << 20) {
  return scan(bridge, BRIDGE_FEATURES, chunk).stamp;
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

/** The command that builds the V8 bridge in `crate` where unbound-electron looks for it first. */
function buildCommand(crate, platform = process.platform, arch = process.arch) {
  return `cd ${crate} && ${localV8(crate, platform, arch)}cargo build --release --lib --features v8 --target-dir target/v8`;
}

/** What to do about a bridge that lacks something: build it again where it was built, or make the package again. */
function rebuildAdvice(bridge, platform = process.platform, arch = process.arch) {
  const parts = path.resolve(bridge).split(path.sep);
  const at = parts.lastIndexOf('lilyframe-jsbridge');
  if (at > 0 && parts[at + 1] === 'target') {
    return `Build it again from a current LilyFrame (${buildCommand(parts.slice(0, at + 1).join(path.sep), platform, arch)}, which unbound-electron picks first)`;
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

const asked = new Map();

/**
 * The commit HEAD names in the checkout `repo`, read from the files git keeps it in (a worktree's .git file, HEAD, a
 * loose ref, packed-refs), or null when it cannot be told so (another storage of refs, a damaged checkout).
 */
function headCommit(repo) {
  try {
    let gitDir = path.join(repo, '.git');
    if (fs.statSync(gitDir).isFile()) {
      const named = /^gitdir: (.+)$/m.exec(fs.readFileSync(gitDir, 'utf8'));
      if (!named) return null;
      gitDir = path.resolve(repo, named[1].trim());
    }
    const head = fs.readFileSync(path.join(gitDir, 'HEAD'), 'utf8').trim();
    if (!head.startsWith('ref: ')) return /^[0-9a-f]{40}$/.test(head) ? head : null;
    const ref = head.slice(5);
    const commonFile = path.join(gitDir, 'commondir');
    const common = fs.existsSync(commonFile) ? path.resolve(gitDir, fs.readFileSync(commonFile, 'utf8').trim()) : gitDir;
    for (const dir of new Set([gitDir, common])) {
      const file = path.join(dir, ...ref.split('/'));
      if (fs.existsSync(file)) {
        const commit = fs.readFileSync(file, 'utf8').trim();
        return /^[0-9a-f]{40}$/.test(commit) ? commit : null;
      }
    }
    const line = fs.readFileSync(path.join(common, 'packed-refs'), 'utf8').split('\n').find((l) => l.trimEnd().endsWith(` ${ref}`));
    return line && /^[0-9a-f]{40} /.test(line) ? line.slice(0, 40) : null;
  } catch {
    return null;
  }
}

/**
 * The commits of the checkout `repo` that touched FOLDER or PARSER since `commit` (`{ subjects }`, each '<short hash> <subject>',
 * newest first), or why git could not say (`{ why }`). One `git log` per checkout, commit, HEAD and git, remembered;
 * a list of commits for a HEAD read from the checkout's files is kept for the next processes too (rememberIn), by
 * checkout, commit and HEAD: the commits between two commits are the same whichever git says them.
 */
function commitsSince(repo, commit, git) {
  const head = headCommit(repo);
  const key = `${repo}\0${git}\0${commit}\0${head ?? ''}`;
  if (asked.has(key)) return asked.get(key);
  const keptKey = head && `${repo}\0${commit}\0${head}`;
  const known = keptKey && remembering && keptAnswers.get(keptKey);
  if (known) {
    asked.set(key, known);
    return known;
  }
  // (The checkout named, not one a git hook running this would point at.)
  const env = { ...process.env };
  for (const name of ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY', 'GIT_COMMON_DIR']) delete env[name];
  const r = spawnSync(git, ['-C', repo, '--no-optional-locks', 'log', '--format=%h %s', `${commit}..HEAD`, '--', FOLDER, PARSER], {
    encoding: 'utf8',
    env,
    timeout: 10000,
    maxBuffer: 1 << 24,
  });
  let answer;
  if (r.error) answer = { why: r.error.code === 'ENOENT' ? `git is not found (${git})` : `git failed (${r.error.code || r.error.message})` };
  else if (r.status !== 0) {
    const said = String(r.stderr).trim().split('\n')[0];
    answer = {
      why: /bad revision|unknown revision|invalid revision range|bad object/i.test(said)
        ? `it was built from ${commit.slice(0, 8)}, a commit this checkout does not have`
        : `git failed (${said || `status ${r.status}`})`,
    };
  } else answer = { subjects: r.stdout.split('\n').filter(Boolean) };
  asked.set(key, answer);
  if (keptKey && answer.subjects) keep(keptAnswers, keptKey, answer);
  return answer;
}

/**
 * Whether `bridge` lacks commits of the checkout unbound-electron runs from (`repo`) that touched FOLDER, from its
 * build stamp: `{ level: 'warn', text }` when it lacks some or was built from changes not committed, `{ level: 'note',
 * text }` when that is not known (no stamp, an unknown one, no git, a commit the checkout does not have), null when it
 * lacks none, when there is no bridge, or when `repo` is no checkout (a package). It never refuses: refusing is
 * bridgeProblem's, for the features the windows need.
 */
function bridgeStampCheck(bridge, { repo = lilyframe(), git = 'git' } = {}) {
  if (!bridge || !fs.existsSync(bridge)) return null;
  if (!fs.existsSync(path.join(repo, '.git')) || !fs.existsSync(path.join(repo, ...FOLDER.split('/')))) return null;
  const note = (why) => ({ level: 'note', text: `whether the JS bridge ${bridge} lacks commits of this checkout is not known: ${why}` });
  const stamp = bridgeStamp(bridge);
  if (stamp === null) return note('it carries no build stamp (it was built before bridges had one)');
  if (stamp === 'unknown') return note('its build stamp is unknown (it was built without git)');
  const commit = stamp.slice(0, 40);
  const since = commitsSince(repo, commit, git);
  const said = [];
  if (since.subjects && since.subjects.length) {
    const n = since.subjects.length;
    const shown = since.subjects.slice(0, 5).map((s) => (s.length > 72 ? `${s.slice(0, 71)}…` : s));
    said.push(`lacks ${n} commit${n === 1 ? '' : 's'} of this checkout that touched ${FOLDER} (${shown.join('; ')}${n > 5 ? `; and ${n - 5} more` : ''})`);
  }
  if (stamp.endsWith('-dirty')) said.push(`was built from changes to ${FOLDER} that were not committed, over ${commit.slice(0, 8)}`);
  if (said.length === 0) return since.why ? note(since.why) : null;
  return {
    level: 'warn',
    text:
      `the JS bridge ${bridge} ${said.join(', and ')}${since.why ? ` (${since.why})` : ''}. It runs. To build one from this checkout: ` +
      `${buildCommand(path.join(repo, ...FOLDER.split('/')))} (unbound-electron picks it first unless FROG_JSBRIDGE names another).`,
  };
}

/** Where unbound-electron keeps what its checks found for the next launches: a file in the user's cache folder. */
function rememberedFile(env = process.env, system = process.platform, home = os.homedir()) {
  const cache =
    system === 'win32' ? env.LOCALAPPDATA || path.join(home, 'AppData', 'Local')
    : system === 'darwin' ? path.join(home, 'Library', 'Caches')
    : env.XDG_CACHE_HOME || path.join(home, '.cache');
  return path.join(cache, 'unbound-electron', 'bridge-check.json');
}

/**
 * Takes what earlier processes found from the file `file`, and returns the function that writes there what this one
 * found since, when it found anything: each bridge's lines and stamp by its file, size and modification time, git's
 * lists of commits by checkout, commit and HEAD. A launch then neither reads a bridge of tens of megabytes again nor
 * starts git (about 150 ms of each start). The file keeps the last REMEMBERED of each; one that cannot be read or
 * written is no error, the checks are made again.
 */
function rememberIn(file) {
  try {
    const kept = JSON.parse(fs.readFileSync(file, 'utf8'));
    for (const [key, facts] of kept.scans ?? []) {
      if (Array.isArray(facts?.lacks) && (facts.stamp === null || typeof facts.stamp === 'string')) keptScans.set(key, facts);
    }
    for (const [key, answer] of kept.answers ?? []) if (Array.isArray(answer?.subjects)) keptAnswers.set(key, answer);
  } catch {}
  fresh = false;
  remembering = true;
  return () => {
    if (!fresh) return;
    const last = (kept) => [...kept].slice(-REMEMBERED);
    const temp = `${file}.${process.pid}`;
    try {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(temp, JSON.stringify({ scans: last(keptScans), answers: last(keptAnswers) }));
      fs.renameSync(temp, file);
      fresh = false;
    } catch {
      fs.rmSync(temp, { force: true });
    }
  };
}

module.exports = { BRIDGE_FEATURES, STAMP_MARKER, bridgeLacks, bridgeProblem, bridgeStamp, bridgeStampCheck, rebuildAdvice, rememberIn, rememberedFile };
