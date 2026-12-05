'use strict';
// scalpel's interface: one model, two views. The model is pure: `update(state, input) -> state` takes a key ('up',
// 'enter', 'q', 'r'…), a click ({ type: 'toggle', id }…) or what an effect brought back ({ type: 'sample', … }), and
// `view(state)` says what is on screen as plain data. Whatever has to touch the machine (listing the processes,
// sampling a tree, writing a file) the model only asks for, in `state.effects`, and a driver does it and feeds the
// answer back. Two drivers: the LilyFrame window (tools/scalpel-window, an app on unbound-electron: its page draws the
// view) and the terminal (`renderText`, in raw mode). Nothing here needs a terminal or a window, so the tests drive it.
//
// What it shows (tools/scalpel.cjs for the groups):
//   - the trees running now worth dissecting: unbound-electron's main processes, FrogLight windows, Electron apps (VS
//     Code among them) and Chromium apps, each with its processes (`ps`) and its footprint without its GPU memory,
//     and with it (top's MEM, footprint for the processes the GPU's is in, every 10 s at most); or a pid typed;
//   - a tree, as spark shows a profile: the whole footprint, then by role, process, group and category, and for
//     unbound's isolates the JS heap by isolate and V8 space, each line with its MB, its share of the tree and a bar;
//     or by group first (who holds the JS heap). Above it, the role table and the groups' bar;
//   - beyond memory (tools/scalpel-hardware.cjs), the same tree sized by another measure, a tab each: CPU (on the
//     performance and the efficiency cores), GPU time, GPU memory, energy, disk, network, threads; the machine;
//   - one process's categories, all of them, biggest first, with their groups, and what it takes of the machine; the
//     V8 heaps;
//   - a mark: a sample kept, and every line's difference against it, until the next mark;
//   - processes picked by hand, from any trees or apps (a list of every process, filtered by name, role, app or pid,
//     ticked with space): their whole consumption as a tree's, every category summed, the V8 spaces, every measure;
//   - two trees side by side, or a tree and a pick, or two picks: memory by group, role and category, with the
//     difference in MB and %, and every other measure; a sample again, or every few seconds; the JSON saved
//     (--json's shape, with what each process took of the machine);
//   - a FrogLight window's frames (FROGLIGHT_STATS: its `<pid>-window.json`): how many a second over its last
//     interval, those that worked longer than a 60 Hz frame, the work and the gaps between presents at percentiles,
//     where the work went stage by stage, its slowest frames with their stages, what it holds on the GPU, its JS
//     heaps beside its footprint; a line a window on the tree, the whole on its own screen (f);
//   - FrogLight said as what it runs (native, or unbound-electron's) and whether the JS bridge is in it; and, marked
//     experimental, an Electron app started again on unbound-electron beside itself (tools/scalpel-unbound.cjs);
//   - all of it in English, French, Spanish, German or Portuguese (tools/scalpel-i18n.cjs): state.lang, L to change
//     it. view(), update() and renderText() run within the state's language; what names something (roles, macOS's
//     categories, V8's spaces, a frame's stages, units) and scalpel's own printout stay as they are.

const fs = require('node:fs');
const path = require('node:path');
const { execFile } = require('node:child_process');
const scalpel = require('./scalpel.cjs');
const hw = require('./scalpel-hardware.cjs');
const proc = require('./scalpel-proc.cjs');
const i18n = require('./scalpel-i18n.cjs');
const runSettings = require('./scalpel-run-settings.cjs');
const sampleHistory = require('./scalpel-history.cjs');
const { roleOf } = require('./measure-tree.cjs');

const { tr, trn, colon } = i18n;

const MIB = 1048576;
const EVERY = [1, 2, 5, 10, 30, 60];
const KINDS = ['unbound-electron', 'froglight', 'electron', 'chromium', 'pid'];
// (FrogLight is said as what it runs: an unbound-electron app's windows, or a native one, a LilyFrame site of its own.)
const ON_FROGLIGHT = 'unbound-electron (FrogLight)';
const KIND_LABELS = { 'unbound-electron': ON_FROGLIGHT, froglight: 'FrogLight', electron: 'Electron', chromium: 'Chromium', pid: 'process', picked: 'picked by hand' };
const KIND_NAMES = { 'unbound-electron': 'unbound-electron', froglight: 'FrogLight', pid: 'process' };
const GROUP_LABEL = Object.fromEntries(scalpel.GROUPS.map((g) => [g.key, g.label]));
const V8_TAG = 'App-Specific Tag 16';
// (Windows' too: cmd and the console host each console program has.)
const WRAPPER = /^(\S*\/)?(sh|bash|zsh|env|cmd|conhost)(\s|$)/i;
const VSCODE = /Visual Studio Code|VSCodium|Code - OSS|Code - Insiders|\/MacOS\/Code(\s|$)|\/Microsoft VS Code( Insiders)?\/Code(\s|$)|^\/(usr\/share|opt)\/code(-insiders)?\/code(\s|$)/;
// (What scalpel runs to read the machine: ps, lsof, footprint, and the hardware's (tools/scalpel-hardware.cjs); `(ps)`
// once one has ended and not yet been reaped; on Windows scalpel-proc's PowerShell.)
const SCALPEL_READS = /^(\S*\/)?\(?(ps|lsof|footprint|ioreg|nettop|osascript|sysctl|powershell)(\)|\s|$)/i;

const MB = (bytes) => bytes / MIB;
const MEASURE_KEYS = hw.MEASURES.map((m) => m.key);
const measureOf = (key) => hw.MEASURES.find((m) => m.key === key) || hw.MEASURES[0];
// (Said in the interface's language: a group's name, a measure's, its unit where it is a word, a tree's kind where it
// is not a name, a tag.)
const groupText = (key) => tr(GROUP_LABEL[key] || 'other');
const measureText = (key) => tr(measureOf(key).label);
const WORD_UNITS = new Set(['per s', 'threads']);
const unitText = (key) => (WORD_UNITS.has(measureOf(key).unit) ? tr(measureOf(key).unit) : measureOf(key).unit);
const KIND_WORDS = new Set(['process', 'picked by hand']);
const kindText = (t) => (KIND_WORDS.has(kindLabel(t)) ? tr(kindLabel(t)) : kindLabel(t));
const shortPath = (p) => String(p || '').split('/').filter(Boolean).slice(-2).join('/');

// ---- the trees running now ----

/** Where an executable's own files are: its .app bundle, or its folder. */
function bundleOf(command) {
  const exe = command.split(/\s--?\w/)[0].trim();
  const bundle = exe.match(/^(.*?\.app)\//);
  return bundle ? bundle[1] : path.dirname(exe);
}

/**
 * Whether an .app bundle is Electron's (it carries Electron Framework) rather than another Chromium's; on Windows and
 * Linux, whether the executable's folder is (its resources hold an app.asar, an app folder, Electron's default app).
 */
function electronBundle(bundle) {
  if (!/\.app$/.test(bundle) && process.platform !== 'darwin') return proc.electronFolder(bundle);
  return fs.existsSync(path.join(bundle, 'Contents', 'Frameworks', 'Electron Framework.framework'));
}

/** What a tree is called, from its top process's command line. */
function treeName(kind, command, pid, native = true) {
  if (kind === 'electron' || kind === 'chromium') {
    const bundle = command.match(/\/([^/]+)\.app\/Contents\/MacOS\//);
    return `${bundle ? bundle[1] : command.split(/\s--?\w/)[0].split('/').pop()} ${pid}`;
  }
  return `${kind === 'froglight' && !native ? ON_FROGLIGHT : KIND_NAMES[kind]} ${pid}`;
}

/** A FrogLight window is native unless unbound-electron started it (it then links to its main process: --electron). */
const nativeFrogLight = (command) => !/\s--electron[= ]/.test(command);

/** A tree's kind, said: FrogLight's as what it runs (scalpel's own, FrogLight). */
function kindLabel(t) {
  return t.kind === 'froglight' && t.native === false && !t.self ? ON_FROGLIGHT : KIND_LABELS[t.kind] || t.kind;
}

/** Whether a tree's FrogLight windows run on the JS bridge (liblilyframe_jsbridge mapped), said; null when unknown. */
const bridgeText = (t) => (t && t.jsBridge === true ? 'JS bridge' : t && t.jsBridge === false ? 'without the JS bridge library' : null);

/** What a tree is beside its kind: scalpel's own (self), a FrogLight's native, and whether it is on the JS bridge. */
function tagsOf(t) {
  if (!t || (t.kind !== 'froglight' && t.kind !== 'unbound-electron')) return [];
  if (t.self) return ['self', bridgeText(t)].filter(Boolean);
  return [t.kind === 'froglight' && t.native !== false && 'native', bridgeText(t)].filter(Boolean);
}

/** What a tree's FrogLight processes are called in it: an unbound-electron app's windows, or native ones. */
function frogLightAs(t) {
  if (!t || (t.kind !== 'froglight' && t.kind !== 'unbound-electron')) return null;
  const base = t.kind === 'unbound-electron' || (t.native === false && !t.self) ? ON_FROGLIGHT : 'FrogLight';
  return [base, ...tagsOf(t).map((x) => tr(x))].join(' · ');
}

/** The pids whose mapped files (`lsof -Fpn`'s output) include the JS bridge: liblilyframe_jsbridge, or a build of it (_v8). */
function bridgeMapped(text) {
  const out = new Set();
  let pid = 0;
  // (Windows' PowerShell ends its lines with \r\n.)
  for (const line of String(text).split(/\r?\n/)) {
    if (line[0] === 'p') pid = Number(line.slice(1));
    else if (line[0] === 'n' && pid && /(^|[/\\])(lib)?lilyframe_jsbridge(_[a-z0-9]+)?\.(dylib|so|dll)$/.test(line)) out.add(pid);
  }
  return out;
}

/** Trees told whether their FrogLight windows run on the JS bridge: `mapped` the pids mapping it (bridgeMapped). */
function withBridges(trees, mapped) {
  return trees.map((t) => (t.froglights && t.froglights.length ? { ...t, jsBridge: t.froglights.some((p) => mapped.has(p)) } : t));
}

/** What it runs: unbound-electron's app, FrogLight's site and page, an Electron app's data folder. */
function treeLabel(kind, command) {
  if (kind === 'unbound-electron') return shortPath((command.split(/unbound-electron\.js\s+/)[1] || '').split(/\s+/)[0]);
  if (kind === 'froglight') {
    const site = command.match(/--site[= ](\S+)/);
    const page = command.match(/--page[= ](\S+)/);
    return [site && shortPath(site[1]), page && page[1].split('?')[0]].filter(Boolean).join(' · ');
  }
  const data = command.match(/--user-data-dir[= ](\S+)/);
  return data ? `data ${shortPath(data[1])}` : '';
}

/**
 * The trees worth dissecting in a `ps -axww -o pid=,ppid=,rss=,command=` table: unbound-electron's main processes,
 * Electron and Chromium apps' (a process with Chromium helpers of its own bundle below it), and FrogLight windows that
 * are no part of one of those. Each with its kind, name, label, processes (shells and `env`s left out) and RSS in bytes;
 * unbound's first, then FrogLight's, Electron's, Chromium's, the biggest first. VS Code is an Electron app like the
 * others, said as one; `vscode` on its tree has x start it isolated from the user's VS Code (scalpel-unbound.cjs).
 * `self` (the window's own main process) is scalpel's own tree, listed last as a FrogLight one with `self` true and
 * named Scalpel: from `node tools/scalpel.cjs` that started it, when it did, down to its window, wherever it was started
 * from (a terminal inside another app's tree: it is then cut out of that tree, which says so in `except`, the roots its
 * sample leaves out; so is an app scalpel started on unbound-electron, x, out of scalpel's). `isElectron(bundle)` tells
 * Electron's bundles from Chromium's.
 * A FrogLight tree says whether it is `native`; an app's tree carries its `bundle` (the experimental unbound option);
 * each its FrogLight processes' pids (`froglights`), and `jsBridge` null until withBridges says whether they run on it;
 * `gpuPids` the processes its GPU memory is in: its main process, Chromium's GPU process, its FrogLight windows (a
 * renderer, a utility process hold next to none: under 0.1 MB in every app measured, readMemory's footprint left out).
 */
function findTrees(table, self = 0, isElectron = electronBundle) {
  const rows = [];
  for (const line of table.split('\n')) {
    const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(\S.*)$/);
    if (m) rows.push({ pid: Number(m[1]), ppid: Number(m[2]), rss: Number(m[3]) * 1024, command: m[4] });
  }
  const byPid = new Map(rows.map((r) => [r.pid, r]));
  const children = new Map();
  for (const r of rows) {
    if (!children.has(r.ppid)) children.set(r.ppid, []);
    children.get(r.ppid).push(r);
  }
  const kindOf = (r) => {
    if (/utility-child\.cjs/.test(r.command)) return null;
    if (/unbound-electron\.js(\s|$)/.test(r.command)) return 'unbound-electron';
    if (/(^|\/)froglight(\s|$)/i.test(r.command)) return 'froglight';
    // (Helpers of its own bundle: launchd and the shells that start apps have helpers below them too.)
    if (r.pid > 1 && !/--type=/.test(r.command)) {
      const bundle = bundleOf(r.command);
      if (bundle !== '.' && bundle !== '/' && (children.get(r.pid) || []).some((c) => /--type=/.test(c.command) && c.command.startsWith(`${bundle}/`))) {
        if (VSCODE.test(r.command)) return 'electron';
        return isElectron(bundle) ? 'electron' : 'chromium';
      }
    }
    return null;
  };
  const kinds = new Map();
  for (const r of rows) {
    const kind = kindOf(r);
    if (kind) kinds.set(r.pid, kind);
  }
  // (Scalpel's own tree: from the launcher that started its main process, if one did.)
  const selfRoot = byPid.has(self) ? selfRootOf(byPid, self) : 0;
  if (selfRoot) {
    kinds.delete(self);
    kinds.set(selfRoot, 'froglight');
  }
  // (Inside another tree, a tree is part of it; but scalpel's own is listed wherever it runs, and so is an app it
  // started on unbound-electron, though it runs below scalpel.)
  const insideAnother = (pid) => {
    if (pid === selfRoot) return false;
    const seen = new Set([pid]);
    for (let p = byPid.get(pid).ppid; p > 1 && byPid.has(p) && !seen.has(p); p = byPid.get(p).ppid) {
      if (p === selfRoot && kinds.get(pid) === 'unbound-electron') return false;
      if (kinds.has(p)) return true;
      seen.add(p);
    }
    return false;
  };
  const roots = new Set([...kinds.keys()].filter((pid) => !insideAnother(pid)));
  // (A tree's processes stop at another tree listed: the roots met are the ones its sample leaves out.)
  const below = (pid) => {
    const out = [];
    const cut = [];
    const seen = new Set();
    for (const stack = [pid]; stack.length; ) {
      const p = stack.pop();
      if (seen.has(p)) continue;
      seen.add(p);
      if (p !== pid && roots.has(p)) {
        cut.push(p);
        continue;
      }
      if (byPid.has(p)) out.push(byPid.get(p));
      for (const c of children.get(p) || []) stack.push(c.pid);
    }
    return { list: out.filter((r) => !WRAPPER.test(r.command)), cut };
  };
  const trees = [];
  for (const [pid, kind] of kinds) {
    if (!roots.has(pid)) continue;
    const { command } = byPid.get(pid);
    const mine = pid === selfRoot;
    // (Scalpel's own reads, ps, lsof, footprint and the hardware's, are no part of what it runs: they come and go.)
    const { list: all, cut } = below(pid);
    const list = mine ? all.filter((r) => !(r.ppid === self && SCALPEL_READS.test(r.command))) : all;
    const native = kind === 'froglight' && !mine ? nativeFrogLight(command) : null;
    const bundle = kind === 'electron' || kind === 'chromium' ? bundleOf(command) : null;
    const vscode = kind === 'electron' && VSCODE.test(command);
    const froglights = list.filter((r) => /(^|\/)froglight(\s|$)/i.test(r.command)).map((r) => r.pid);
    const gpuPids = list.filter((r) => r.pid === pid || /\s--type=gpu-process(\s|$)/.test(r.command) || froglights.includes(r.pid)).map((r) => r.pid);
    const name = mine ? `Scalpel ${pid}` : treeName(kind, command, pid, native !== false);
    const label = mine ? treeLabel('unbound-electron', byPid.get(self).command) : treeLabel(kind, command);
    trees.push({ pid, kind, name, label, processes: list.length, rss: list.reduce((s, r) => s + r.rss, 0), native, bundle, vscode, froglights, gpuPids, jsBridge: null, pids: list.map((r) => r.pid), cpu: null, ...(mine ? { self: true } : {}), ...(cut.length ? { except: cut.sort((a, b) => a - b) } : {}) });
  }
  return trees.sort((a, b) => Boolean(a.self) - Boolean(b.self) || KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind) || b.rss - a.rss);
}

// ---- the running trees' memory: their footprint, without the GPU's and with it ----

/**
 * How often the list reads its trees' footprints, at most, in seconds: one rusage read for all their processes (about
 * 0.15 s of CPU for 150 of them; top's MEM column, the same figure, costs 1.5 s).
 */
const MEMORY_EVERY = 10;

/**
 * How often it reads again what of them is the GPU's, in seconds: one footprint call per process that holds GPU memory
 * (about 0.08 s of CPU each, 17 of them for 9 apps); a process the last read did not have is read with the next.
 */
const GPU_EVERY = 30;

/**
 * A tree's memory, from the last read (readMemory's, in `memory`): `total` its footprint, `gpu` what of it is the GPU's
 * (footprint's GPU categories, as the GPU memory measure counts them), `ram` the rest, all in bytes; null before any
 * read, or when the read knows none of its processes (one started since counts once the next read has it).
 */
function memoryOf(t, memory) {
  if (!memory || !t) return null;
  const known = (t.pids || []).filter((pid) => memory.footprint[pid] !== undefined);
  if (!known.length) return null;
  const total = known.reduce((sum, pid) => sum + memory.footprint[pid], 0);
  const gpu = Math.min(total, (t.gpuPids || []).reduce((sum, pid) => sum + (memory.gpu[pid] || 0), 0));
  return { total, gpu, ram: total - gpu };
}

/** The trees in findTrees' order, the biggest first by their memory without the GPU's once read (by RSS until then). */
const byMemory = (trees, memory) => {
  const size = (t) => {
    const m = memoryOf(t, memory);
    return m ? m.ram : t.rss;
  };
  return [...trees].sort((a, b) => Boolean(a.self) - Boolean(b.self) || KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind) || size(b) - size(a));
};

/**
 * Where scalpel's own tree starts, its main process `self` given (a row of `byPid`, pid → { ppid, command }): the
 * `node tools/scalpel.cjs` that started it, shells between them skipped, else `self` itself.
 */
function selfRootOf(byPid, self) {
  let root = self;
  const seen = new Set([self]);
  for (let p = byPid.get(self).ppid; p > 1 && byPid.has(p) && !seen.has(p); p = byPid.get(p).ppid) {
    seen.add(p);
    const { command } = byPid.get(p);
    // (A shell first: `zsh -c 'node tools/scalpel.cjs'` names it too, but is no part of it.)
    if (WRAPPER.test(command)) continue;
    if (/(^|[\s/])scalpel\.cjs(\s|$)/.test(command)) root = p;
    else break;
  }
  return root;
}

// ---- every process, to pick some by hand ----

/**
 * What a process is called in the list to pick from: its executable (an app's, spaces and all, up to its first
 * option or path), and for an interpreter the script it runs (the module, for unbound's utility processes).
 */
function programOf(command) {
  const app = command.match(/^(.*?\.app\/Contents\/.*?)(?=\s+-|\s+\/|$)/);
  const file = app ? app[1] : command.split(/\s+/)[0];
  const exe = file.split('/').pop();
  if (/^(node|nodejs|bun|deno|python[\d.]*|ruby|perl)$/.test(exe)) {
    const child = command.match(/utility-child\.cjs\s+(\S+)/);
    const script = child ? child[1] : command.slice(file.length).trim().split(/\s+/).find((a) => a && !a.startsWith('-'));
    if (script) return `${exe} ${script.split('/').pop()}`.slice(0, 60);
  }
  return exe.slice(0, 60) || command.slice(0, 60);
}

/**
 * Every process of a `ps -axww -o pid=,ppid=,rss=,command=` table, to pick from: each with its program, its role (as
 * in its tree, measure-tree's), its RSS in bytes and the tree it is part of (`trees`, findTrees's: its name, app and
 * kind), launchd, shells and `env`s left out; scalpel's own as Scalpel's (findTrees). The trees' processes first, in the
 * trees' order, each tree's main process first and the others biggest first; then the others, biggest first.
 */
function processRows(table, trees) {
  const rows = [];
  for (const line of table.split('\n')) {
    const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(\S.*)$/);
    if (m) rows.push({ pid: Number(m[1]), ppid: Number(m[2]), rss: Number(m[3]) * 1024, command: m[4] });
  }
  const treeOf = new Map();
  trees.forEach((t, order) => (t.pids || [t.pid]).forEach((pid) => treeOf.set(pid, { t, order })));
  return rows
    .filter((r) => r.pid > 1 && !WRAPPER.test(r.command))
    .map((r) => {
      const at = treeOf.get(r.pid);
      const top = Boolean(at && at.t.pid === r.pid);
      const program = programOf(r.command);
      // (A role measure-tree has no name for is its command's tail: the program says it better.)
      const role = roleOf(r.command, top);
      const plain = role === (r.command.split(/\s--?\w/)[0].split('/').pop() || 'other');
      return { pid: r.pid, program, role: plain ? program : role, rss: r.rss, tree: at ? at.t.name : null, app: at ? appName(at.t) : null, kind: at ? at.t.kind : null, order: at ? at.order : trees.length, top };
    })
    .sort((a, b) => a.order - b.order || b.top - a.top || b.rss - a.rss || a.pid - b.pid);
}

/** The processes a filter matches: by pid, program, role or tree (any case); all of them for an empty filter. */
function pickMatches(rows, filter) {
  const f = String(filter || '').trim().toLowerCase();
  if (!f) return rows;
  return rows.filter((r) => String(r.pid).includes(f) || r.program.toLowerCase().includes(f) || r.role.toLowerCase().includes(f) || (r.tree || '').toLowerCase().includes(f));
}

// ---- a sample as a tree, as spark shows one ----

const byBytes = (a, b) => b.bytes - a.bytes || (a.label < b.label ? -1 : 1);
const spaceName = (s) => s.replace(/_space$/, '').replace(/^new_large_object$/, 'new large').replace(/_/g, ' ');
const isolateName = (h) => (h.thread ? tr('{name} (thread {n})', { name: String(h.what || 'isolate').split('/').pop(), n: h.thread }) : String(h.what || 'isolate').split('/').pop());
const live = (bytes) => tr('{mb} live', { mb: MB(bytes).toFixed(1) });

/** The isolates' heaps under a process's V8 pages: each isolate, its spaces, and the V8 pages no heap holds. */
function isolateNodes(base, heaps, bytes) {
  const nodes = heaps.map((h) => ({
    id: `${base}/i:${h.thread}`,
    label: isolateName(h),
    note: live(h.heap.used),
    kind: 'isolate',
    group: 'js',
    pid: h.pid,
    bytes: h.heap.physical,
    children: h.spaces
      .filter((s) => s.physical > 0)
      .map((s) => ({ id: `${base}/i:${h.thread}/s:${s.name}`, label: spaceName(s.name), note: live(s.used), kind: 'space', group: 'js', pid: h.pid, bytes: s.physical, children: [] }))
      .sort(byBytes),
  }));
  const beyond = bytes - heaps.reduce((s, h) => s + h.heap.physical, 0);
  if (heaps.length && beyond >= 65536) nodes.push({ id: `${base}/beyond`, label: tr('V8 pages no heap holds'), note: tr('reserved, or not given back yet'), kind: 'beyond', group: 'js', pid: heaps[0].pid, bytes: beyond, children: [] });
  return nodes.sort(byBytes);
}

function categoryNodes(base, p, key, heaps) {
  return p.categories
    .filter((c) => c.dirty > 0 && scalpel.groupOf(c.category) === key)
    .map((c) => {
      const id = `${base}/c:${c.category}`;
      const mine = c.category === V8_TAG ? heaps.filter((h) => h.pid === p.pid) : [];
      return { id, label: scalpel.nameOf(c.category), kind: 'category', group: key, pid: p.pid, bytes: c.dirty, children: isolateNodes(id, mine, c.dirty) };
    })
    .sort(byBytes);
}

const labelOf = (p, froglight) => (froglight && p.label === 'froglight' ? froglight : p.label);

function processNode(base, p, heaps, label = `${p.pid} ${p.label}`) {
  const id = `${base}/p:${p.pid}`;
  const groups = scalpel.GROUPS.filter((g) => p.groups[g.key] > 0).map((g) => ({
    id: `${id}/g:${g.key}`,
    label: tr(g.label),
    kind: 'group',
    group: g.key,
    pid: p.pid,
    bytes: p.groups[g.key],
    children: categoryNodes(`${id}/g:${g.key}`, p, g.key, heaps),
  }));
  return { id, label, kind: 'process', pid: p.pid, bytes: p.footprint, children: groups.sort(byBytes) };
}

/**
 * A sample (collect's) as a tree of nodes { id, label, note, kind, group, pid, bytes, children }, each node's children
 * biggest first. `pivot` 'role': the tree, its roles, their processes, each process's groups, their categories, and
 * the V8 pages' isolates and spaces. 'group': the tree, its groups, their categories, the processes holding each.
 * The ids say the path, so that a node keeps its id from one sample to the next (and against a mark). `froglight`:
 * what FrogLight's processes are called (frogLightAs), their command's name otherwise.
 */
function buildTree(sample, pivot = 'role', name = 'tree', { froglight = null, measure = 'memory' } = {}) {
  if (measure !== 'memory') return measureTree(sample, measure, pivot, name, froglight);
  const { processes, heaps = [] } = sample;
  const total = processes.reduce((s, p) => s + p.footprint, 0);
  const root = { id: '', label: name, note: trn(processes.length, '{n} process', '{n} processes'), kind: 'tree', bytes: total, children: [] };
  if (pivot === 'group') {
    for (const g of scalpel.GROUPS) {
      const categories = new Map();
      for (const p of processes) {
        for (const c of p.categories) {
          if (c.dirty <= 0 || scalpel.groupOf(c.category) !== g.key) continue;
          if (!categories.has(c.category)) categories.set(c.category, []);
          categories.get(c.category).push({ p, bytes: c.dirty });
        }
      }
      if (categories.size === 0) continue;
      const gid = `g:${g.key}`;
      const children = [...categories].map(([category, holders]) => {
        const cid = `${gid}/c:${category}`;
        return {
          id: cid,
          label: scalpel.nameOf(category),
          kind: 'category',
          group: g.key,
          bytes: holders.reduce((s, h) => s + h.bytes, 0),
          children: holders
            .map(({ p, bytes }) => ({
              id: `${cid}/p:${p.pid}`,
              label: `${p.role} · ${p.pid} ${labelOf(p, froglight)}`,
              kind: 'process',
              group: g.key,
              pid: p.pid,
              bytes,
              children: category === V8_TAG ? isolateNodes(`${cid}/p:${p.pid}`, heaps.filter((h) => h.pid === p.pid), bytes) : [],
            }))
            .sort(byBytes),
        };
      });
      root.children.push({ id: gid, label: tr(g.label), kind: 'group', group: g.key, bytes: children.reduce((s, c) => s + c.bytes, 0), children: children.sort(byBytes) });
    }
  } else {
    const roles = new Map();
    for (const p of processes) {
      if (!roles.has(p.role)) roles.set(p.role, []);
      roles.get(p.role).push(p);
    }
    for (const [role, list] of roles) {
      const rid = `r:${role}`;
      root.children.push({
        id: rid,
        label: role,
        note: list.length > 1 ? tr('{n} processes', { n: list.length }) : '',
        kind: 'role',
        bytes: list.reduce((s, p) => s + p.footprint, 0),
        children: list.map((p) => processNode(rid, p, heaps, `${p.pid} ${labelOf(p, froglight)}`)).sort(byBytes),
      });
    }
  }
  root.children.sort(byBytes);
  const valued = (n) => {
    n.value = n.bytes;
    n.children.forEach(valued);
  };
  valued(root);
  return root;
}

// ---- the same tree sized by what it takes of the machine beyond memory ----

const byValue = (a, b) => b.value - a.value || (a.label < b.label ? -1 : 1);

/**
 * What a process takes of a measure, in tools/scalpel-hardware.cjs's units (bytes, cores busy, the GPU's share, watts,
 * bytes per second, threads); null where it was not measured or macOS would not say.
 */
function valueOf(measure, p) {
  const h = p.hardware;
  switch (measure) {
    case 'memory':
      return p.footprint;
    case 'vram':
      return hw.gpuMemoryOf(p).bytes;
    case 'cpu':
      return h ? h.cpu : null;
    case 'gpu':
      return h ? h.gpu : null;
    case 'energy':
      return h ? h.energy : null;
    case 'disk':
      return h && h.diskRead !== null ? h.diskRead + h.diskWrite : null;
    case 'network':
      return h && h.netIn !== null ? h.netIn + h.netOut : null;
    case 'threads':
      return h ? h.threads : null;
    default:
      return null;
  }
}

/** A process's parts of a measure, { key, label, value }: none for the GPU's time, which is one. */
function partsOf(measure, p) {
  const h = p.hardware;
  switch (measure) {
    case 'vram':
      return hw.gpuMemoryOf(p).parts.map((c) => ({ key: c.category, label: scalpel.nameOf(c.category), value: c.dirty }));
    case 'cpu':
      return h && h.cpu !== null && h.cpuP !== null ? [{ key: 'p', label: tr('performance cores'), value: h.cpuP }, { key: 'e', label: tr('efficiency cores'), value: Math.max(0, h.cpu - h.cpuP) }] : [];
    case 'energy':
      return h && h.energy !== null && h.energyP !== null ? [{ key: 'p', label: tr('on the performance cores'), value: h.energyP }, { key: 'e', label: tr('on the efficiency cores'), value: Math.max(0, h.energy - h.energyP) }] : [];
    case 'disk':
      return h && h.diskRead !== null ? [{ key: 'read', label: tr('read'), value: h.diskRead }, { key: 'write', label: tr('written'), value: h.diskWrite }] : [];
    case 'network':
      return h && h.netIn !== null ? [{ key: 'in', label: tr('received'), value: h.netIn }, { key: 'out', label: tr('sent'), value: h.netOut }] : [];
    case 'threads':
      return h && h.threads !== null ? [{ key: 'running', label: tr('running'), value: h.running || 0 }, { key: 'waiting', label: tr('waiting'), value: Math.max(0, h.threads - (h.running || 0)) }] : [];
    default:
      return [];
  }
}

/** What a process's line says beside its value. */
function noteOf(measure, p) {
  const h = p.hardware;
  if (measure === 'vram') return '';
  if (!h) return tr('not measured');
  const unreadable = tr('macOS gives it only for your own processes');
  switch (measure) {
    case 'cpu':
      return h.cpu === null ? unreadable : [tr('{n} threads', { n: h.threads }), h.wakeups !== null ? tr('{n} wakeups/s', { n: Math.round(h.wakeups) }) : null, h.ipc ? `IPC ${h.ipc.toFixed(2)}` : null].filter(Boolean).join(' · ');
    case 'gpu':
      return h.totals.gpu ? tr('{s} s of GPU so far', { s: h.totals.gpu.toFixed(1) }) : tr('no GPU work');
    case 'energy':
      return h.energy === null ? unreadable : tr('{j} J so far', { j: h.totals.energy.toFixed(1) });
    case 'disk':
      return h.diskRead === null ? unreadable : tr('{read} read, {written} written so far', { read: hw.bytesText(h.totals.diskRead), written: hw.bytesText(h.totals.diskWrite) });
    case 'network':
      return tr('{in} in, {out} out on its open sockets', { in: hw.bytesText(h.totals.netIn), out: hw.bytesText(h.totals.netOut) });
    case 'threads':
      return h.threads === null ? unreadable : '';
    default:
      return '';
  }
}

/**
 * A sample's memory: `whole` its processes' footprint, `gpu` what of it is the GPU's (their footprint's GPU categories,
 * the GPU memory measure's; null when no process has them: off a Mac, or nothing for the GPU), `ram` the rest, in bytes.
 */
function heldBy(sample) {
  const whole = sample.processes.reduce((sum, p) => sum + (p.footprint || 0), 0);
  const gpu = sample.processes.some((p) => (p.categories || []).length) ? Math.min(whole, totalOf(sample, 'vram')) : null;
  return { whole, gpu, ram: whole - (gpu || 0) };
}

/** Whether a sample says anything of a measure (one of its processes measured in it). */
const measuredIn = (sample, measure) => sample.processes.some((p) => valueOf(measure, p) !== null);

/** What the whole tree's line says, for a measure: the machine around it. */
function rootNote(sample, measure, total) {
  const n = trn(sample.processes.length, '{n} process', '{n} processes');
  const h = sample.hardware || {};
  const m = h.machine || {};
  if (measure === 'cpu' && m.cores) return `${n} · ${tr("{pct}% of the machine's {n} cores", { pct: ((total / m.cores) * 100).toFixed(1), n: m.cores })}`;
  if (measure === 'gpu' && h.gpuBusy !== null && h.gpuBusy !== undefined) return `${n} · ${tr('the GPU {pct}% busy, every app', { pct: Math.round(h.gpuBusy * 100) })}`;
  if (measure === 'vram' && h.gpuInUse) return `${n} · ${tr('{bytes} in use by the GPU, every app', { bytes: hw.bytesText(h.gpuInUse) })}`;
  return n;
}

/**
 * The tree sized by `measure`: by role, the tree, its roles, their processes and each one's parts (CPU on each kind of
 * core, disk read and written…); by part (pivot 'group'), the parts first and the processes in each, or the processes
 * alone for a measure in one part. The ids are the memory tree's, so that what is open stays open from one to another.
 */
function measureTree(sample, measure, pivot, name, froglight) {
  const { processes } = sample;
  const v = (p) => valueOf(measure, p) || 0;
  const total = processes.reduce((sum, p) => sum + v(p), 0);
  const root = { id: '', label: name, note: rootNote(sample, measure, total), kind: 'tree', value: total, children: [] };
  const parts = (id, p) => partsOf(measure, p).filter((x) => x.value > 0).map((x) => ({ id: `${id}/x:${x.key}`, label: x.label, kind: 'part', pid: p.pid, value: x.value, children: [] })).sort(byValue);
  if (pivot === 'group') {
    const byPart = new Map();
    const whole = [];
    for (const p of processes) {
      const list = partsOf(measure, p);
      if (!list.length) whole.push(p);
      for (const x of list) {
        if (!byPart.has(x.key)) byPart.set(x.key, { label: x.label, holders: [] });
        byPart.get(x.key).holders.push({ p, value: x.value });
      }
    }
    const holder = (base, p, value) => ({ id: `${base}/p:${p.pid}`, label: `${p.role} · ${p.pid} ${labelOf(p, froglight)}`, note: noteOf(measure, p), kind: 'process', pid: p.pid, value, children: [] });
    for (const [key, { label, holders }] of byPart) {
      const id = `x:${key}`;
      root.children.push({ id, label, kind: 'part', value: holders.reduce((sum, h) => sum + h.value, 0), children: holders.map((h) => holder(id, h.p, h.value)).sort(byValue) });
    }
    if (byPart.size === 0) root.children.push(...whole.map((p) => holder('', p, v(p))));
    else if (whole.some((p) => v(p) > 0)) root.children.push({ id: 'x:', label: tr('not split'), kind: 'part', value: whole.reduce((sum, p) => sum + v(p), 0), children: whole.filter((p) => v(p) > 0).map((p) => holder('x:', p, v(p))).sort(byValue) });
  } else {
    const roles = new Map();
    for (const p of processes) {
      if (!roles.has(p.role)) roles.set(p.role, []);
      roles.get(p.role).push(p);
    }
    for (const [role, list] of roles) {
      const rid = `r:${role}`;
      root.children.push({
        id: rid,
        label: role,
        note: list.length > 1 ? tr('{n} processes', { n: list.length }) : '',
        kind: 'role',
        value: list.reduce((sum, p) => sum + v(p), 0),
        children: list.map((p) => ({ id: `${rid}/p:${p.pid}`, label: `${p.pid} ${labelOf(p, froglight)}`, note: noteOf(measure, p), kind: 'process', pid: p.pid, value: v(p), children: parts(`${rid}/p:${p.pid}`, p) })).sort(byValue),
      });
    }
  }
  root.children.sort(byValue);
  return root;
}

/** The rows a tree shows with these nodes open: depth first, a closed node's children left out. */
function flatten(root, open) {
  const isOpen = open instanceof Set ? open : new Set(open);
  const rows = [];
  const walk = (node, depth, parent) => {
    const opened = node.children.length > 0 && isOpen.has(node.id);
    rows.push({ node, depth, open: opened, parent });
    if (opened) for (const c of node.children) walk(c, depth + 1, node.id);
  };
  walk(root, 0, null);
  return rows;
}

/** Every node's bytes by id, for the difference against a mark. */
function bytesById(root) {
  const out = new Map();
  const walk = (n) => {
    out.set(n.id, n.bytes);
    n.children.forEach(walk);
  };
  walk(root);
  return out;
}

/** Every node's value by id (its measure's), for the difference against a mark. */
function valuesById(root) {
  const out = new Map();
  const walk = (n) => {
    out.set(n.id, n.value);
    n.children.forEach(walk);
  };
  walk(root);
  return out;
}

/** A node opened, and the only child of each opened node after it (a role with one process opens to its groups). */
function opened(open, node) {
  const next = new Set(open);
  for (let n = node; n && n.children.length; n = n.children.length === 1 ? n.children[0] : null) next.add(n.id);
  return [...next];
}

function closed(open, node) {
  return open.filter((id) => id !== node.id);
}

/** A node and everything below it opened. */
function openedAll(open, node) {
  const next = new Set(open);
  const walk = (n) => {
    if (n.children.length) next.add(n.id);
    n.children.forEach(walk);
  };
  walk(node);
  return [...next];
}

// ---- the state and what changes it ----

/** The state the interface starts in. `trees` the running trees if already listed; `now` the clock. */
function initial(options = {}) {
  return {
    screens: [{ name: 'trees', sel: 0, typing: null, forCompare: false }],
    unbound: null,
    runs: 0,
    // (An unbound run's settings, by the app's bundle: kept from one run to the next, and saved by the window when one
    // starts after they changed, `settingsChanged`.)
    runSettings: options.runSettings && typeof options.runSettings === 'object' ? options.runSettings : {},
    settingsChanged: false,
    // (scalpel's --user-agent: the user agent of every run this session, in place of the app's own field; null when it
    // was not given, '' when it was given empty: LilyFrame's own.)
    userAgent: typeof options.userAgent === 'string' ? options.userAgent : null,
    trees: options.trees || [],
    listed: Boolean(options.trees),
    // (The trees' memory, read apart from the list, MEMORY_EVERY seconds at most: { footprint, gpu, at, gpuAt }, bytes
    // by pid, `at` the clock when it came, `gpuAt` when the GPU's parts were all read; `memoryAsked` while it is read:
    // 'all', or 'new' when only the GPU processes not read yet are.)
    memory: options.memory || null,
    memoryAsked: false,
    // (The running trees list themselves again on their own, each `every` seconds, two at least, while they are shown:
    // `listing` while ps runs, `listedAt` the clock at the last list.)
    listing: false,
    listedAt: options.now || 0,
    procs: options.procs || null,
    every: options.every || 5,
    auto: false,
    a: null,
    b: null,
    mark: null,
    pivot: 'role',
    measure: 'memory',
    open: [''],
    tables: true,
    explain: false,
    lang: i18n.langOf(options.lang),
    busy: 0,
    message: null,
    now: options.now || 0,
    json: options.json || null,
    top: options.top || 4,
    // (Whether a tree can be split off into a pane of its own (n): the LilyFrame window's, not the terminal's.)
    panes: Boolean(options.panes),
    effects: [],
    quit: false,
  };
}

const here = (s) => s.screens[s.screens.length - 1];
const patchHere = (s, patch) => ({ ...s, screens: [...s.screens.slice(0, -1), { ...here(s), ...patch }] });
const push = (s, screen) => ({ ...s, screens: [...s.screens, screen], message: null });
const ask = (s, effect) => ({ ...s, effects: [...s.effects, effect] });
// (An unbound run lives as long as its comparison: leaving it, or quitting, stops the run.)
const stopUnbound = (s) => (s.unbound ? ask({ ...s, unbound: null }, { kind: 'unbound-stop', id: s.unbound.id }) : s);
const quit = (s) => ask({ ...stopUnbound(s), quit: true }, { kind: 'quit' });
const pop = (s) => {
  if (s.screens.length === 1) return quit(s);
  const leaving = here(s);
  let next = { ...s, screens: s.screens.slice(0, -1), message: null };
  if (leaving.name === 'compare') {
    if (s.unbound) next = { ...stopUnbound(next), auto: false, message: tr('{app} on unbound-electron stopped, its scratch folder deleted', { app: s.unbound.app }) };
    next = { ...next, b: null };
  }
  if (leaving.name === 'tree') next = { ...next, auto: false };
  return next;
};
const clamp = (n, lo, hi) => Math.max(lo, Math.min(hi, n));

function pad2(n) {
  return String(n).padStart(2, '0');
}
/** A time of day, HH:MM:SS, local. */
function clock(at) {
  if (!at) return '';
  const d = new Date(at);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
}
function stamp(at) {
  const d = new Date(at || 0);
  return `${d.getFullYear()}${pad2(d.getMonth() + 1)}${pad2(d.getDate())}-${pad2(d.getHours())}${pad2(d.getMinutes())}${pad2(d.getSeconds())}`;
}

// (`except`: the trees listed apart from it, below it, that its sample leaves out: findTrees's. `self`: scalpel's own.)
const slotOf = (t) => ({ pid: t.pid, kind: t.kind, name: t.name, label: t.label || '', native: t.native ?? null, jsBridge: t.jsBridge ?? null, bundle: t.bundle || null, vscode: Boolean(t.vscode), ...(t.self ? { self: true } : {}), ...(t.except ? { except: t.except } : {}), sample: null, at: null, gone: false, history: sampleHistory.empty() });
/** A tree opened by its pid, named once sampled: its program's name and its pid ('busy-target.cjs 23120'). */
function programName(sample, pid) {
  const root = sample.processes.find((p) => p.pid === pid) || sample.processes[0];
  return root && root.label ? `${root.label} ${pid}` : null;
}
const treeForPid = (s, pid) => s.trees.find((t) => t.pid === pid) || { pid, kind: 'pid', name: `pid ${pid}`, label: '' };
const choices = (s) => (here(s).forCompare && s.a ? s.trees.filter((t) => t.pid !== s.a.pid) : s.trees);

function sample(s, slot) {
  const x = s[slot];
  return { ...ask(s, { kind: 'sample', slot, pid: x.pid, ...(x.pids ? { pids: x.pids } : {}), ...(x.except ? { except: x.except } : {}) }), busy: s.busy + 1 };
}

// ---- processes picked by hand ----

/** Processes the pick screen shows at most: a filter narrows the rest. */
const PICK_SHOWN = 250;
const pickShown = (s) => pickMatches(s.procs || [], here(s).filter).slice(0, PICK_SHOWN);

/**
 * A slot for processes picked by hand (processRows' rows): sampled as those pids, wherever they are, each process
 * keeping the role it has in its tree, said with its app's name when they come from more than one. A process no role
 * names (its role is its program) keeps the collection's from one app: the main one, for the first of a pick, as a
 * tree's. `other` the name of the slot it is compared with, so that two picks are told apart.
 */
function pickedSlot(rows, other = null) {
  const pids = rows.map((r) => r.pid);
  const apps = [...new Set(rows.map((r) => r.app || tr('other processes')))];
  const named = rows.filter((r) => apps.length > 1 || r.role !== r.program);
  const roles = Object.fromEntries(named.map((r) => [r.pid, (apps.length > 1 ? `${r.app || tr('other')} · ${r.role}` : r.role).replace(/\//g, '∕')]));
  let name = rows.length === 1 ? `${rows[0].program} ${rows[0].pid}` : tr('{n} processes picked', { n: rows.length });
  if (name === other) name = `${name} (2)`;
  return { ...slotOf({ pid: `picked:${pids.join(',')}`, kind: 'picked', name, label: apps.join(', ') }), pids, roles };
}

/** The pick confirmed: the ticked processes (else the selected one) opened as a tree, or compared with the first. */
function confirmPick(s) {
  const screen = here(s);
  const shown = pickShown(s);
  const pids = screen.picked.length ? screen.picked : shown[screen.sel] ? [shown[screen.sel].pid] : [];
  const rows = pids.map((pid) => (s.procs || []).find((r) => r.pid === pid)).filter(Boolean);
  if (!rows.length) return { ...s, message: tr('nothing picked: space ticks a process') };
  if (screen.forCompare && s.a) {
    const keep = s.screens.filter((sc) => sc.name !== 'pick' && !(sc.name === 'trees' && sc.forCompare));
    return sample({ ...s, b: pickedSlot(rows, s.a.name), screens: [...keep, { name: 'compare', sel: 0 }], message: null }, 'b');
  }
  const next = push({ ...patchHere(s, { picked: rows.map((r) => r.pid), typing: false }), a: pickedSlot(rows), b: null, mark: null, auto: true, open: [''] }, { name: 'tree', sel: '' });
  return sample(next, 'a');
}

/** The ticks of `pids` set (on) or cleared, the others kept in the order they were ticked. */
function ticked(picked, pids, on) {
  const out = picked.filter((pid) => !pids.includes(pid));
  return on ? [...out, ...pids] : out;
}

function pickKey(s, key) {
  let screen = here(s);
  if (screen.typing) {
    if (key === 'enter') return patchHere(s, { typing: false });
    if (key === 'escape') return patchHere(s, { typing: false, filter: '', sel: 0 });
    if (key === 'backspace') return patchHere(s, { filter: screen.filter.slice(0, -1), sel: 0 });
    if (key === 'space' || key.length === 1) return patchHere(s, { filter: `${screen.filter}${key === 'space' ? ' ' : key}`.slice(0, 40), sel: 0 });
    if (key !== 'up' && key !== 'down') return s;
    s = patchHere(s, { typing: false });
    screen = here(s);
  }
  const shown = pickShown(s);
  const row = shown[screen.sel];
  const move = { up: -1, k: -1, down: 1, j: 1, pageup: -10, pagedown: 10, home: -Infinity, end: Infinity }[key];
  if (move !== undefined) return patchHere(s, { sel: clamp(Number.isFinite(move) ? screen.sel + move : move > 0 ? shown.length - 1 : 0, 0, Math.max(0, shown.length - 1)) });
  switch (key) {
    case 'space':
      return row ? patchHere(s, { picked: ticked(screen.picked, [row.pid], !screen.picked.includes(row.pid)) }) : s;
    case 'a': {
      const pids = shown.map((r) => r.pid);
      return patchHere(s, { picked: ticked(screen.picked, pids, !pids.every((pid) => screen.picked.includes(pid))) });
    }
    case 'enter':
    case 'right':
      return confirmPick(s);
    case '/':
      return patchHere(s, { typing: true });
    case 'r':
      return ask(s, { kind: 'processes' });
    case 'escape':
      return screen.filter ? patchHere(s, { filter: '', sel: 0 }) : pop(s);
    case 'q':
    case 'left':
      return pop(s);
    default:
      return s;
  }
}

function resample(s) {
  if (!s.a || s.busy) return s;
  let next = sample(s, 'a');
  if ((here(s).name === 'compare' || here(s).name === 'split') && s.b && !s.b.gone) next = sample(next, 'b');
  return next;
}

function openTree(s, t) {
  if (here(s).name === 'trees' && here(s).forCompare && s.a) {
    const next = { ...s, b: slotOf(t), screens: [...s.screens.slice(0, -1), { name: 'compare', sel: 0 }], message: null };
    return sample(next, 'b');
  }
  // (A tree opened samples itself again each `every` seconds, Auto on: a turns it off.)
  const next = push({ ...s, a: slotOf(t), b: null, mark: null, auto: true, open: [''] }, { name: 'tree', sel: '' });
  return sample(next, 'a');
}

function save(s) {
  if (!s.a || !s.a.sample) return s;
  const what = (x, at) => (x.pids ? `the processes ${x.pids.join(', ')}, picked by hand, at ${clock(at)}` : `the tree below ${x.pid}, at ${clock(at)}`);
  const samples = { [s.a.name]: [s.a.sample] };
  const commands = { [s.a.name]: what(s.a, s.a.at) };
  if (s.mark) {
    const name = `${s.a.name} at the mark`;
    samples[name] = [s.mark.sample];
    commands[name] = what(s.a, s.mark.at);
  }
  if (s.b && s.b.sample) {
    samples[s.b.name] = [s.b.sample];
    commands[s.b.name] = what(s.b, s.b.at);
  }
  const result = { ...scalpel.resultOf(samples, commands, { top: s.top }), taken: new Date(s.a.at).toISOString() };
  for (const [name, [one]] of Object.entries(samples)) result.cases[name].hardware = hardwareSummary(one);
  result.hardwareUnits = HARDWARE_UNITS;
  // (The pane as it is drawn now: a saved file given back to Scalpel (a path on the command line, o) shows it again
  // as it was, beside what the report reader says of the cases above. tools/scalpel-report.cjs.)
  result.pane = { name: s.a.name, view: view({ ...s, message: null, busy: 0 }) };
  const file = s.json || `scalpel-${s.a.name.replace(/[^\w.-]+/g, '-')}-${stamp(s.a.at)}.json`;
  return ask(s, { kind: 'save', file, result });
}

/** A measure's value said with its unit where the number alone does not say it (MB). */
const withUnit = (key, v) => `${hw.format(key, v)}${measureOf(key).unit === 'MB' && v !== null && v !== undefined ? ' MB' : ''}`;

/** A sample's total of a measure, over its processes (one not measured counts as nothing). */
const totalOf = (sample, measure) => sample.processes.reduce((sum, p) => sum + (valueOf(measure, p) || 0), 0);

// ---- how each measure went: the last samples, drawn as small graphs ----

/** Samples a tree's history keeps in memory: two minutes at auto's default (every 2 s); tools/scalpel-history.cjs. */
const HISTORY = sampleHistory.CAPACITY;

/** What one sample says of every measure, kept to draw how it went: the tree's totals, each process's (and its role), memory's groups. */
function pointOf(sample, at) {
  const totals = {};
  for (const key of MEASURE_KEYS) totals[key] = measuredIn(sample, key) ? totalOf(sample, key) : null;
  const byPid = {};
  for (const p of sample.processes) byPid[p.pid] = { role: p.role, values: Object.fromEntries(MEASURE_KEYS.map((key) => [key, valueOf(key, p)])) };
  const groups = Object.fromEntries(scalpel.GROUPS.map((g) => [g.key, sample.processes.reduce((sum, p) => sum + (p.groups[g.key] || 0), 0)]));
  const point = { at, totals, byPid, groups };
  // (A FrogLight window's last interval, by pid: its frames a second and its slowest work.)
  if (sample.windows) point.frames = Object.fromEntries(sample.windows.map((w) => [w.pid, intervalPoint(w)]));
  return point;
}

const sumKnown = (values) => (values.some((v) => v !== null && v !== undefined) ? values.reduce((sum, v) => sum + (v || 0), 0) : null);

/**
 * A row's values over the history, oldest first, or null for a row that is a piece of something else (a category, a
 * part, a process under a part): only the tree, its roles, its processes and memory's groups have one.
 */
function seriesOf(kept, measure, node) {
  const history = sampleHistory.points(kept);
  const at = (h, pid) => (h.byPid[pid] ? h.byPid[pid].values[measure] : null);
  if (node.kind === 'tree') return history.map((h) => h.totals[measure]);
  if (node.kind === 'role') {
    const role = node.id.slice(2);
    return history.map((h) => sumKnown(Object.values(h.byPid).filter((x) => x.role === role).map((x) => x.values[measure])));
  }
  if (node.kind === 'process' && /^(r:[^/]+)?\/p:\d+$/.test(node.id)) return history.map((h) => at(h, node.pid));
  if (node.kind === 'group' && measure === 'memory' && /^g:[^/]+$/.test(node.id)) return history.map((h) => h.groups[node.id.slice(2)]);
  return null;
}

// (Amounts held are drawn from their lowest to their highest; rates from nothing. Below these spans, a line stays flat
// rather than make noise look like a climb.)
const HELD = new Set(['memory', 'vram', 'threads']);
const SPAN = { memory: MIB, vram: MIB, threads: 2, cpu: 0.05, gpu: 0.02, energy: 0.1, disk: 64 * 1024, network: 4 * 1024 };

/**
 * A series as a small graph: each value's height between 0 and 1 (null where it was not measured), and the bottom and
 * top it is drawn between, said; null with fewer than two values.
 */
function sparkOf(measure, series) {
  if (!series) return null;
  const known = series.filter((v) => v !== null && v !== undefined);
  if (known.length < 2) return null;
  const max = Math.max(...known);
  const low = HELD.has(measure) ? Math.min(...known) : 0;
  const span = Math.max(max - low, SPAN[measure] || 0) || 1;
  return { heights: series.map((v) => (v === null || v === undefined ? null : clamp((v - low) / span, 0, 1))), low: withUnit(measure, low), high: withUnit(measure, low + span), last: withUnit(measure, known[known.length - 1]) };
}

/** How long a history goes back, said: 'the last 2 min 10 s'. */
function spanText(kept) {
  const history = sampleHistory.points(kept);
  if (history.length < 2) return '';
  const seconds = Math.round((history[history.length - 1].at - history[0].at) / 1000);
  const m = Math.floor(seconds / 60);
  return tr('the last {span}', { span: m ? `${m} min${seconds % 60 ? ` ${seconds % 60} s` : ''}` : `${seconds} s` });
}

/** The tree's total of a measure over its history: the graph, how far back it goes, and what to do with too few samples. */
function trendOf(slot, measure) {
  const history = slot.history || sampleHistory.empty();
  const spark = sparkOf(measure, sampleHistory.points(history).map((h) => h.totals[measure]));
  return { spark, points: sampleHistory.size(history), span: spanText(history), hint: spark ? '' : tr('its graph starts at the second sample: r samples again, a every few seconds') };
}

const HARDWARE_UNITS = { cpu: 'cores busy (1 is one core, 100% in the interface)', cpuP: 'cores busy, on the performance cores', gpu: "share of the GPU's time", vram: 'bytes', energy: "watts, the CPU's (rusage's energy)", disk: 'bytes per second', network: 'bytes per second, on open sockets', threads: 'threads', totals: 'since the process started: seconds, joules, bytes' };

/** What each process of a sample took of the machine (tools/scalpel-hardware.cjs), for the JSON; null if not measured. */
function hardwareSummary(sample) {
  if (!sample || !sample.hardware) return null;
  const { seconds, machine, gpuBusy, gpuInUse } = sample.hardware;
  return {
    seconds,
    machine,
    gpuBusy,
    gpuInUse,
    totals: Object.fromEntries(hw.MEASURES.filter((m) => m.key !== 'memory').map((m) => [m.key, measuredIn(sample, m.key) ? totalOf(sample, m.key) : null])),
    processes: sample.processes.map((p) => ({ pid: p.pid, role: p.role, label: p.label, vram: hw.gpuMemoryOf(p).bytes, ...(p.hardware || {}) })),
  };
}

// ---- the experimental unbound option: an Electron app started again on unbound-electron, beside itself ----

// (The run's output kept, its oldest lines dropped past it; the window draws its last LOG_SHOWN, Copy all takes them all.)
const LOG_LINES = 5000;
const LOG_SHOWN = 400;
const UNBOUND = {
  title: 'Experimental: not the best way to optimize an application',
  warning:
    "The app's JavaScript backend still runs (its main process, in Node): only the interface is compiled, its windows FrogLight's instead of Chromium's. For the best performance possible, develop the backend in Froglet.",
  limits: [
    "unbound-electron covers part of Electron's API: an app that needs what it lacks may fail to start, or show less.",
    'Native modules built for Electron load only if they use Node-API.',
  ],
};

/** Whether a tree's app can be started on unbound-electron from here: an Electron app's (VS Code's isolated). */
function unboundOffered(t) {
  return Boolean(t && t.kind === 'electron' && t.bundle);
}

/** Why a tree's cannot, said when x is pressed on it. */
function whyNotUnbound(t) {
  switch (t.kind) {
    case 'chromium':
      return tr('{name} is a Chromium app: its backend is native code, with no JavaScript main process for unbound-electron to run', { name: t.name });
    case 'unbound-electron':
    case 'froglight':
      return tr('{name} already runs on FrogLight', { name: t.name });
    default:
      return tr('x starts an Electron app on unbound-electron: {name} is not one', { name: t.name });
  }
}

const appName = (t) => String(t.name).replace(new RegExp(` ${t.pid}$`), '');

/** The confirmation first: what a run is, and is not; its bundle read meanwhile (unbound-probe). */
function offerUnbound(s, t) {
  if (!t) return { ...s, message: tr('x starts an Electron app on unbound-electron: select one') };
  if (!unboundOffered(t)) return { ...s, message: whyNotUnbound(t) };
  const target = { pid: t.pid, kind: t.kind, name: t.name, app: appName(t), label: t.label || '', bundle: t.bundle, ...(t.vscode ? { vscode: true } : {}) };
  return ask(push(s, { name: 'unbound', target, probe: null, problem: null, sel: 0, typing: null }), { kind: 'unbound-probe', pid: t.pid, bundle: t.bundle });
}

/** The run started: the app's tree and the run's, side by side, sampled every few seconds. */
function startUnbound(s) {
  const screen = here(s);
  const t = screen.target;
  if (screen.problem) return { ...s, message: tr('{app} cannot start: {problem}', { app: t.app, problem: screen.problem }) };
  if (!screen.probe) return { ...s, message: tr("still reading {app}'s bundle…", { app: t.app }) };
  if (screen.probe.problem) return { ...s, message: tr('{app} cannot start: {problem}', { app: t.app, problem: screen.probe.problem }) };
  const run = runSettings.runOf(runSettingsOf(s, t.bundle));
  if (run.problem) return { ...patchHere(s, { sel: SETTING_ROWS.length - 1, typing: null }), message: tr('More FrogLight arguments: {problem}', { problem: tr(run.problem) }) };
  const passes = runSettings.describe(run);
  const id = (s.runs || 0) + 1;
  // (From the app's tree, that tree is kept, its sample and mark too; from the list, it is opened under the comparison.)
  const keep = Boolean(s.a && s.a.pid === t.pid && s.a.sample && s.screens[1] && s.screens[1].name === 'tree');
  let next = {
    ...s,
    runs: id,
    a: keep ? s.a : slotOf(t),
    b: null,
    mark: keep ? s.mark : null,
    open: keep ? s.open : [''],
    auto: true,
    unbound: { id, app: t.app, of: t.pid, pid: null, dir: null, phase: 'starting', log: [], dropped: 0, pick: null, exit: null, error: null, source: screen.probe, settings: passes },
    screens: [s.screens[0], keep ? s.screens[1] : { name: 'tree', sel: '' }, { name: 'compare', sel: 0 }],
    message: null,
    settingsChanged: false,
  };
  next = ask(next, { kind: 'unbound', id, pid: t.pid, bundle: t.bundle, ...(t.vscode ? { vscode: true } : {}), ...(passes ? { settings: { args: run.args, env: run.env } } : {}) });
  if (s.settingsChanged) next = ask(next, { kind: 'run-settings', all: s.runSettings });
  return keep ? next : sample(next, 'a');
}

// (The rows of the run's settings, in the order ↑ and ↓ go through them: FrogLight's for its windows, unbound-electron's
// for its main process, then the typed ones, the user agent and the more FrogLight arguments.)
const SETTING_ROWS = [...runSettings.SETTINGS.map((x) => x.id), ...runSettings.TEXTS.map((x) => x.id)];
const TEXT_ROWS = new Set(runSettings.TEXTS.map((x) => x.id));
const settingsFor = (s, bundle) => runSettings.normalize((s.runSettings || {})[bundle]);
/** Whether a typed setting is the command line's this session (the user agent, --user-agent given): shown, not typed. */
const fromOption = (s, id) => id === runSettings.USER_AGENT.id && typeof s.userAgent === 'string';
/** The settings a run of the app passes: its own, its user agent --user-agent's when that was given. */
const runSettingsOf = (s, bundle) => (fromOption(s, runSettings.USER_AGENT.id) ? { ...settingsFor(s, bundle), userAgent: s.userAgent } : settingsFor(s, bundle));

/** The settings of the app offered changed by `f` (kept by its bundle; at their defaults, forgotten). */
function patchSettings(s, f) {
  const { bundle } = here(s).target;
  const next = runSettings.normalize(f(settingsFor(s, bundle)));
  const all = { ...s.runSettings };
  if (Object.keys(next.values).length || next.extra || next.userAgent) all[bundle] = next;
  else delete all[bundle];
  return { ...s, runSettings: all, settingsChanged: true };
}

/** A typed setting's typing begun, what it says kept to be put back by esc; the user agent --user-agent gave is not typed. */
function typeInto(s, id) {
  const screen = here(s);
  const sel = SETTING_ROWS.indexOf(id);
  if (fromOption(s, id)) return { ...patchHere(s, { sel, typing: null }), message: tr("--user-agent gave the user agent: every run's until scalpel quits") };
  const typing = screen.typing !== null && screen.typing !== undefined && SETTING_ROWS[screen.sel || 0] === id ? screen.typing : settingsFor(s, screen.target.bundle)[id];
  return patchHere(s, { sel, typing });
}

function unboundKey(s, key) {
  const screen = here(s);
  // (Typing a typed setting, the selected one: every key is text but ⏎, which ends it, and esc, which puts back what was.)
  if (screen.typing !== null && screen.typing !== undefined) {
    const typed = SETTING_ROWS[screen.sel || 0];
    if (key === 'enter') return patchHere(s, { typing: null });
    if (key === 'escape') return patchHere(patchSettings(s, (x) => ({ ...x, [typed]: screen.typing })), { typing: null });
    if (key === 'backspace') return patchSettings(s, (x) => ({ ...x, [typed]: x[typed].slice(0, -1) }));
    if (key === 'space' || key.length === 1) return patchSettings(s, (x) => ({ ...x, [typed]: `${x[typed]}${key === 'space' ? ' ' : key}` }));
    if (key !== 'up' && key !== 'down') return s;
    s = patchHere(s, { typing: null });
  }
  if (BACK.has(key)) return pop(s);
  const move = { up: -1, k: -1, down: 1, j: 1, home: -Infinity, end: Infinity }[key];
  const last = SETTING_ROWS.length - 1;
  if (move !== undefined) return patchHere(s, { sel: clamp(Number.isFinite(move) ? (screen.sel || 0) + move : move > 0 ? last : 0, 0, last) });
  const id = SETTING_ROWS[screen.sel || 0];
  if (TEXT_ROWS.has(id)) {
    if (key === 'enter' || key === 'right' || key === 'l' || key === 'space') return typeInto(s, id);
  } else {
    if (key === 'right' || key === 'l' || key === 'space') return patchSettings(s, (x) => runSettings.stepped(x, id, 1));
    if (key === 'left' || key === 'h') return patchSettings(s, (x) => runSettings.stepped(x, id, -1));
  }
  if (key === '0') return patchSettings(s, () => null);
  if (key === 'enter' || key === 'x') return startUnbound(s);
  return s;
}

/** A click on a setting: its row selected, and the option clicked chosen (a typed one: typed into). */
function onSetting(s, e) {
  const screen = here(s);
  if (screen.name !== 'unbound') return s;
  const sel = SETTING_ROWS.indexOf(e.id);
  if (sel < 0) return s;
  if (TEXT_ROWS.has(e.id)) return typeInto(s, e.id);
  // (A click elsewhere ends the typing, what was typed kept.)
  const next = patchHere(s, { sel, typing: null });
  return e.value === undefined ? next : patchSettings(next, (x) => runSettings.withValue(x, e.id, e.value));
}

/** What the run's events change: its pid (then its tree sampled), its output, its end. Another run's are ignored. */
function onUnbound(s, e) {
  const u = s.unbound;
  if (e.type === 'unbound-probe') {
    const screen = here(s);
    return screen.name === 'unbound' && screen.target.pid === e.pid ? patchHere(s, { probe: e.probe || null, problem: e.problem || null }) : s;
  }
  if (!u || u.id !== e.id) return s;
  switch (e.type) {
    case 'unbound-started': {
      const b = slotOf({ pid: e.pid, kind: 'unbound-electron', name: `${u.app} · unbound-electron ${e.pid}`, label: tr('experimental') });
      return sample({ ...s, unbound: { ...u, pid: e.pid, dir: e.dir || null, phase: 'running' }, b }, 'b');
    }
    case 'unbound-log': {
      const lines = (e.lines || []).map(String);
      const all = [...u.log, ...lines];
      const cut = Math.max(0, all.length - LOG_LINES);
      const log = cut ? all.slice(cut) : all;
      // (Each line has its number since the run started: the lines picked stay picked as new ones come and old ones go.)
      const dropped = (u.dropped || 0) + cut;
      // (A window's FrogLight that refused an argument, a setting's or one typed, says so and its usage, then ends.)
      const refused = runSettings.refusal(log.slice(-(lines.length + 1)));
      return { ...s, unbound: { ...u, log, dropped, pick: keptPick(u.pick, dropped, dropped + log.length - 1) }, ...(refused ? { message: tr("FrogLight refused its arguments ({problem}): change the run's settings", { problem: refused }) } : {}) };
    }
    case 'unbound-exit': {
      const how = e.signal ? tr('ended ({signal})', { signal: e.signal }) : tr('ended, code {code}', { code: e.code });
      return { ...s, unbound: { ...u, phase: 'ended', exit: { code: e.code ?? null, signal: e.signal || null } }, b: s.b ? { ...s.b, gone: true } : s.b, message: tr('{app} on unbound-electron {how}: its log is below', { app: u.app, how }) };
    }
    case 'unbound-failed':
      return { ...s, unbound: { ...u, phase: 'failed', error: e.message }, message: tr('{app} on unbound-electron: {error}', { app: u.app, error: e.message }) };
    default:
      return s;
  }
}

/** The run's picked lines, by their numbers since it started, cut to the lines still kept; null once none is. */
function keptPick(pick, first, last) {
  if (!pick) return null;
  const from = Math.max(pick.from, first);
  const to = Math.min(pick.to, last);
  return from > to ? null : { ...pick, from, to };
}

/**
 * The run's log: lines picked (a click, a shift-click's range from the line clicked first, all) and copied, the picked
 * ones or every line it keeps, drawn or not. A line is named by its number since the run started.
 */
function onLog(s, e) {
  const u = s.unbound;
  if (!u) return s;
  const first = u.dropped || 0;
  const last = first + u.log.length - 1;
  // (What copying said is the run log's note, the window drawing it in the log's head, the page left where it was; picking
  // other lines ends it.)
  const withPick = (pick) => ({ ...s, unbound: { ...u, pick, note: null }, message: u.note && s.message === u.note ? null : s.message });
  const noted = (message) => ({ ...s, unbound: { ...u, note: message }, message });
  switch (e.type) {
    case 'log-pick': {
      if (e.line === null || e.line === undefined) return u.pick ? withPick(null) : s;
      const line = Number(e.line);
      if (!Number.isInteger(line) || line < first || line > last) return s;
      const was = keptPick(u.pick, first, last);
      if (e.extend && was) return withPick({ anchor: was.anchor, from: Math.min(was.anchor, line), to: Math.max(was.anchor, line) });
      return withPick({ anchor: line, from: line, to: line });
    }
    case 'log-all':
      return u.log.length ? withPick({ anchor: first, from: first, to: last }) : s;
    case 'log-copy': {
      const pick = e.all ? null : keptPick(u.pick, first, last);
      const lines = e.all ? u.log : pick ? u.log.slice(pick.from - first, pick.to - first + 1) : [];
      if (!lines.length) return noted(e.all ? tr('nothing written yet') : tr('No line picked: click one, shift-click another for a range, or press {key}A for all', { key: e.key || '⌘' }));
      return ask(noted(lines.length === 1 ? tr('copied 1 line') : tr('copied {n} lines', { n: lines.length })), { kind: 'copy', text: lines.join('\n') });
    }
    default:
      return s;
  }
}

/** The keys every screen of a tree understands: sample, auto, its interval, mark, unmark, save. */
function actionKey(s, key) {
  if (!s.a) return null;
  switch (key) {
    case 'r':
      return resample(s);
    case 'a':
      if (s.a.gone) return { ...s, message: tr('{name} is gone: nothing to refresh', { name: s.a.name }) };
      return { ...s, auto: !s.auto, message: s.auto ? tr('auto refresh off') : tr('a sample every {n} s', { n: s.every }) };
    case '+':
    case '=':
    case '-': {
      const i = EVERY.indexOf(s.every);
      const every = EVERY[clamp((i < 0 ? 2 : i) + (key === '-' ? -1 : 1), 0, EVERY.length - 1)];
      return { ...s, every, message: s.auto ? tr('a sample every {n} s', { n: every }) : tr('a sample every {n} s once auto refresh is on (a)', { n: every }) };
    }
    case 'm':
      if (!s.a.sample) return s;
      return { ...s, mark: { sample: s.a.sample, at: s.a.at }, message: tr('marked at {at}: the differences are against this sample', { at: clock(s.a.at) }) };
    case 'u':
      return s.mark ? { ...s, mark: null, message: tr('mark cleared') } : s;
    case 's':
      return save(s);
    case 'o':
      return openReport(s);
    default:
      return null;
  }
}

const BACK = new Set(['q', 'escape']);

function treesKey(s, key) {
  const screen = here(s);
  const items = choices(s);
  if (screen.typing !== null && screen.typing !== undefined) {
    if (/^\d$/.test(key)) return patchHere(s, { typing: (screen.typing + key).slice(0, 9) });
    if (key === 'backspace') return patchHere(s, { typing: screen.typing.slice(0, -1) });
    if (key === 'enter') {
      const pid = Number(screen.typing);
      const next = patchHere(s, { typing: null });
      return pid > 0 ? openTree(next, treeForPid(next, pid)) : next;
    }
    if (BACK.has(key) || key === 'left') return patchHere(s, { typing: null });
    return s;
  }
  const count = items.length + 1;
  switch (key) {
    case 'up':
    case 'k':
      return patchHere(s, { sel: clamp(screen.sel - 1, 0, count - 1) });
    case 'down':
    case 'j':
      return patchHere(s, { sel: clamp(screen.sel + 1, 0, count - 1) });
    case 'home':
      return patchHere(s, { sel: 0 });
    case 'end':
      return patchHere(s, { sel: count - 1 });
    case 'enter':
    case 'right':
    case 'space':
      return screen.sel < items.length ? openTree(s, items[screen.sel]) : patchHere(s, { typing: '' });
    case 'p':
      return patchHere(s, { typing: '', sel: items.length });
    case 's':
      return ask(push({ ...s, procs: null }, { name: 'pick', sel: 0, filter: '', typing: false, picked: [], forCompare: Boolean(screen.forCompare) }), { kind: 'processes' });
    case 'r':
      return { ...ask(s, { kind: 'list' }), message: null };
    case 'x':
      return screen.forCompare ? s : offerUnbound(s, items[screen.sel]);
    case 'n':
      return screen.forCompare || screen.sel >= items.length ? s : inNewPane(s, slotOf(items[screen.sel]));
    case 'o':
      return screen.forCompare ? s : openReport(s);
    case 't':
      return screen.forCompare ? s : openTracy(s);
    case 'left':
    case 'q':
    case 'escape':
      return pop(s);
    default:
      if (/^[1-9]$/.test(key) && Number(key) <= items.length) return openTree(s, items[Number(key) - 1]);
      return s;
  }
}

function treeOf(s, slot = 'a') {
  const x = s[slot];
  return x && x.sample ? buildTree(x.sample, s.pivot, x.name, { froglight: frogLightAs(x), measure: s.measure }) : null;
}

function treeKey(s, key) {
  const screen = here(s);
  if (BACK.has(key)) return pop(s);
  const root = treeOf(s);
  if (!root) return actionKey(s, key) || s;
  const rows = flatten(root, s.open);
  const i = Math.max(0, rows.findIndex((r) => r.node.id === screen.sel));
  const row = rows[i];
  const select = (j) => patchHere(s, { sel: rows[clamp(j, 0, rows.length - 1)].node.id });
  switch (key) {
    case 'up':
    case 'k':
      return select(i - 1);
    case 'down':
    case 'j':
      return select(i + 1);
    case 'pageup':
      return select(i - 10);
    case 'pagedown':
      return select(i + 10);
    case 'home':
      return select(0);
    case 'end':
      return select(rows.length - 1);
    case 'enter':
    case 'space':
      if (!row.node.children.length) return s;
      return { ...s, open: row.open ? closed(s.open, row.node) : opened(s.open, row.node) };
    case 'right':
    case 'l':
      if (!row.node.children.length) return s;
      return row.open ? select(i + 1) : { ...s, open: opened(s.open, row.node) };
    case 'left':
      if (row.open && row.node.id !== '') return { ...s, open: closed(s.open, row.node) };
      return row.parent === null ? s : patchHere(s, { sel: row.parent });
    case 'e':
      return { ...s, open: openedAll(s.open, row.node) };
    case 'g':
      return patchHere({ ...s, pivot: s.pivot === 'role' ? 'group' : 'role', open: [''] }, { sel: '' });
    case 'v':
    case 'V': {
      const i = MEASURE_KEYS.indexOf(s.measure);
      return { ...s, measure: MEASURE_KEYS[(i + (key === 'v' ? 1 : MEASURE_KEYS.length - 1)) % MEASURE_KEYS.length], message: null };
    }
    case 't':
      return { ...s, tables: !s.tables };
    case 'h':
      return push(s, { name: 'heaps', sel: 0 });
    case 'f':
      return push(s, { name: 'frames', sel: 0 });
    case 'i': {
      const node = row.node.pid ? row.node : row.node.kind === 'role' && row.node.children.length === 1 ? row.node.children[0] : null;
      if (!node) return { ...s, message: tr('i opens a process: select one, or a line below one') };
      return push(s, { name: 'process', pid: node.pid, sel: 0 });
    }
    case 'c':
      return ask(push(s, { name: 'trees', sel: 0, typing: null, forCompare: true }), { kind: 'list' });
    case 'x':
      return s.a.gone ? { ...s, message: tr('{name} is gone: nothing to start again', { name: s.a.name }) } : offerUnbound(s, s.a);
    case 'n':
      return newPane(s);
    default: {
      if (/^[1-9]$/.test(key)) {
        const node = root.children[Number(key) - 1];
        if (!node) return s;
        const open = s.open.includes('') ? s.open : [...s.open, ''];
        return patchHere({ ...s, open: open.includes(node.id) ? open : opened(open, node) }, { sel: node.id });
      }
      return actionKey(s, key) || s;
    }
  }
}

// ---- two trees side by side, each its own: the split ----

/** The split of a comparison: its two trees side by side, a apart from b, each with its lines and its selection. */
function splitOf(s) {
  if (!s.a || !s.b) return s;
  return push(s, { name: 'split', focus: 'a', panes: { a: { sel: here(s).name === 'tree' ? here(s).sel : '', open: s.open }, b: { sel: '', open: [''] } } });
}

/** A pane of the split as the tree screen it shows: its slot as a, its lines and selection; the mark is a's alone. */
function paneState(s, slot) {
  const pane = here(s).panes[slot];
  return { ...s, a: s[slot], open: pane.open, mark: slot === 'a' ? s.mark : null, screens: [...s.screens.slice(0, -1), { name: 'tree', sel: pane.sel }] };
}

/**
 * `f` (a tree screen's state → another) applied to a pane, which is then the one in focus: its lines and selection
 * kept, and what both share (the pivot, the measure, the message). A new pivot closes both panes' lines; what would
 * leave the tree screen (a process, the heaps) does nothing here.
 */
function inPane(s, slot, f) {
  const screen = here(s);
  if (!s[slot] || !s[slot].sample) return patchHere(s, { focus: slot });
  const out = f(paneState(s, slot));
  const o = here(out);
  if (out.screens.length !== s.screens.length || o.name !== 'tree') return patchHere(s, { focus: slot });
  const panes = out.pivot !== s.pivot ? { a: { sel: '', open: [''] }, b: { sel: '', open: [''] } } : { ...screen.panes, [slot]: { sel: o.sel, open: out.open } };
  return patchHere({ ...s, pivot: out.pivot, measure: out.measure, message: out.message }, { focus: slot, panes });
}

const PANE_KEYS = new Set(['up', 'k', 'down', 'j', 'pageup', 'pagedown', 'home', 'end', 'enter', 'space', 'right', 'l', 'left', 'e', 'g', 'v', 'V']);

function splitKey(s, key) {
  const screen = here(s);
  if (BACK.has(key) || key === 'w') return pop(s);
  if (key === 'tab') return patchHere(s, { focus: screen.focus === 'a' ? 'b' : 'a' });
  if (key === 'n') return inNewPane(s, s[screen.focus]);
  if (PANE_KEYS.has(key) || /^[1-9]$/.test(key)) return inPane(s, screen.focus, (p) => treeKey(p, key));
  return actionKey(s, key) || s;
}

/**
 * A tree opened in a pane of its own, beside this one, going on by itself: the window's (main.cjs); not the terminal's.
 * The list's n (the tree selected) and the split's (the side in focus).
 */
function inNewPane(s, x) {
  if (!s.panes || !x) return s;
  return { ...ask(s, { kind: 'pane', slot: x }), message: tr('{name} opened in a new pane', { name: x.name }) };
}

/** A new pane beside this one, on the running trees, as the window's split buttons open one: a tree's n. */
function newPane(s) {
  return s.panes ? ask(s, { kind: 'pane' }) : s;
}

function scrollKey(s, key, count) {
  const screen = here(s);
  if (BACK.has(key) || key === 'left') return pop(s);
  const move = { up: -1, k: -1, down: 1, j: 1, pageup: -10, pagedown: 10, home: -Infinity, end: Infinity }[key];
  if (move !== undefined) return patchHere(s, { sel: clamp(screen.sel + (Number.isFinite(move) ? move : move > 0 ? count : -count), 0, Math.max(0, count - 1)) });
  return actionKey(s, key) || s;
}

function rowCount(s) {
  const screen = here(s);
  if (!s.a || !s.a.sample) return 0;
  if (screen.name === 'process') {
    const p = s.a.sample.processes.find((x) => x.pid === screen.pid);
    return p ? p.categories.length : 0;
  }
  if (screen.name === 'heaps') return s.a.sample.heaps.reduce((n, h) => n + 1 + h.spaces.filter((sp) => sp.physical > 0).length, 0);
  if (screen.name === 'frames') return frameRows(windowsOf(s.a));
  return 0;
}

/** Whether a screen is being typed into (a pid, a filter): its keys are letters then, L too. */
const typingIn = (screen) => ((screen.name === 'trees' || screen.name === 'unbound') && screen.typing !== null && screen.typing !== undefined) || (screen.name === 'pick' && Boolean(screen.typing));

/** The interface in another language, said in it. */
function inLang(s, lang) {
  const next = i18n.langOf(lang);
  return { ...s, lang: next, message: i18n.within(next, () => tr('language: {name}', { name: i18n.NAMES[next] })) };
}

function onKey(s, key) {
  if (key === 'ctrl-c') return quit(s);
  if (key === 'L' && !typingIn(here(s))) return inLang(s, i18n.nextLang(s.lang));
  // (What each line and column of a process means: shown on asking, so that the numbers come first.)
  if (key === '?' && (here(s).name === 'process' || here(s).name === 'frames')) return { ...s, explain: !s.explain };
  switch (here(s).name) {
    case 'trees':
      return treesKey(s, key);
    case 'pick':
      return pickKey(s, key);
    case 'tree':
      return treeKey(s, key);
    case 'process':
    case 'heaps':
    case 'frames':
      return scrollKey(s, key, rowCount(s));
    case 'compare':
      // (Lines of the run's output picked: Esc lets them go, wherever the keys are (the Copy just pressed has them), and
      // not the comparison, whose leaving stops the run and deletes its log; the next Esc leaves.)
      if (key === 'escape' && s.unbound && s.unbound.pick) return onLog(s, { type: 'log-pick', line: null });
      if (BACK.has(key) || key === 'left') return pop(s);
      if (key === 'w') return splitOf(s);
      return actionKey(s, key) || s;
    case 'split':
      return splitKey(s, key);
    case 'unbound':
      return unboundKey(s, key);
    case 'report':
      return reportKey(s, key);
    case 'tracy':
      return tracyKey(s, key);
    default:
      return s;
  }
}

function onSample(s, e) {
  const x = s[e.slot];
  const next = { ...s, busy: Math.max(0, s.busy - 1) };
  if (!x || x.pid !== e.pid) return next;
  if (e.sample.processes.length === 0) {
    const message = x.pids ? tr('{name}: nothing to read (gone, or footprint may not read them: only your own processes)', { name: x.name }) : tr('pid {pid}: nothing to read (gone, or footprint may not read it)', { pid: e.pid });
    // (An unbound run's tree that has gone stays in its comparison, its log beside it; the app's own goes on.)
    const gone = () => tr('{name} is gone: its last sample ({at}) is shown', { name: x.name, at: clock(x.at) });
    if (e.slot === 'b' && s.unbound) return { ...next, b: { ...x, gone: true }, message: x.sample ? gone() : tr('{name} went before it was sampled: its log is below', { name: x.name }) };
    if (x.sample) return { ...next, [e.slot]: { ...x, gone: true }, auto: false, message: gone() };
    // (A pick read nothing: back to the pick, its ticks kept.)
    const pick = next.screens.findIndex((sc) => sc.name === 'pick');
    if (e.slot === 'a' && x.pids && pick >= 0) return { ...next, a: null, mark: null, auto: false, screens: next.screens.slice(0, pick + 1), message };
    if (e.slot === 'a') return ask({ ...next, a: null, mark: null, auto: false, screens: [{ ...next.screens[0], typing: null }], message }, { kind: 'list' });
    return { ...next, b: null, screens: next.screens.filter((sc) => sc.name !== 'compare'), message };
  }
  const name = x.kind === 'pid' && x.name === `pid ${x.pid}` ? programName(e.sample, x.pid) || x.name : x.name;
  // (A pick's processes keep the roles they have in their trees.)
  const got = x.roles ? { ...e.sample, processes: e.sample.processes.map((p) => ({ ...p, role: x.roles[p.pid] || p.role })) } : e.sample;
  return { ...next, [e.slot]: { ...x, name, sample: got, at: e.at, gone: false, history: sampleHistory.added(x.history || sampleHistory.empty(), pointOf(got, e.at)) } };
}

/** `next`, whose trees came in another order, its list's selection still on the tree it was on (in `s`). */
function keepSelection(s, next) {
  const screen = here(next);
  if (screen.name !== 'trees') return next;
  const was = s.listed ? choices(s)[here(s).sel] : null;
  const again = was ? choices(next).findIndex((t) => t.pid === was.pid) : -1;
  return patchHere(next, { sel: again >= 0 ? again : clamp(screen.sel, 0, choices(next).length) });
}

function onEvent(s, e) {
  switch (e.type) {
    case 'trees': {
      const listed = { ...s, trees: byMemory(e.trees, s.memory), listed: true, listing: false, listedAt: s.now };
      // (Their memory read again with them, once MEMORY_EVERY seconds passed since the last read; their GPU's part each
      // GPU_EVERY seconds, the processes the last read did not have in between.)
      const due = !s.memoryAsked && e.trees.length && !(s.memory && s.now - s.memory.at < MEMORY_EVERY * 1000);
      if (!due) return keepSelection(s, listed);
      const all = !(s.memory && s.now - s.memory.gpuAt < GPU_EVERY * 1000);
      const gpuPids = [...new Set(e.trees.flatMap((t) => t.gpuPids || [t.pid]))];
      const gpu = all ? gpuPids : gpuPids.filter((pid) => s.memory.gpu[pid] === undefined);
      const next = { ...ask(listed, { kind: 'memory', trees: e.trees.map((t) => ({ pids: t.pids || [t.pid], gpuPids: t.gpuPids || [t.pid] })), gpu }), memoryAsked: all ? 'all' : 'new' };
      return keepSelection(s, next);
    }
    case 'memory': {
      // (The GPU's parts read before kept for the processes still there, unless all were read again.)
      const footprint = e.footprint || {};
      const all = s.memoryAsked !== 'new' || !s.memory;
      const kept = all ? {} : Object.fromEntries(Object.entries(s.memory.gpu).filter(([pid]) => footprint[pid] !== undefined));
      const memory = { footprint, gpu: { ...kept, ...(e.gpu || {}) }, at: s.now, gpuAt: all ? s.now : s.memory.gpuAt };
      return keepSelection(s, { ...s, memory, memoryAsked: false, trees: byMemory(s.trees, memory) });
    }
    case 'sample':
      return onSample(s, e);
    case 'processes': {
      const next = { ...s, procs: e.rows };
      return here(next).name === 'pick' ? patchHere(next, { sel: clamp(here(next).sel, 0, Math.max(0, pickShown(next).length - 1)) }) : next;
    }
    case 'filter':
      return here(s).name === 'pick' ? patchHere(s, { filter: String(e.text || '').slice(0, 40), sel: 0 }) : s;
    case 'check': {
      // (A click on a process of the pick: ticked or not, and selected.)
      const screen = here(s);
      if (screen.name !== 'pick') return s;
      const index = pickShown(s).findIndex((r) => r.pid === e.pid);
      if (index < 0) return s;
      return patchHere(s, { sel: index, picked: ticked(screen.picked, [e.pid], !screen.picked.includes(e.pid)) });
    }
    case 'tick': {
      const next = { ...s, now: e.now };
      const screen = here(next);
      if (screen.name === 'trees') {
        const relist = next.listed && !next.listing && !typingIn(screen) && e.now - next.listedAt >= Math.max(2, next.every) * 1000;
        return relist ? { ...ask(next, { kind: 'list' }), listing: true } : next;
      }
      const due = next.auto && next.a && next.a.sample && !next.a.gone && !next.busy && e.now - next.a.at >= next.every * 1000;
      return due ? resample(next) : next;
    }
    case 'saved':
      return { ...s, message: tr('saved {file}', { file: e.file }) };
    case 'report':
    case 'report-ref':
    case 'report-loading':
      return onReport(s, e);
    case 'tracy-window':
    case 'tracy-block':
    case 'tracy-frame':
    case 'tracy-tab':
      return onTracy(s, e);
    case 'error':
      if (e.effect === 'report') return { ...s, busy: Math.max(0, s.busy - 1), message: e.message };
      if (e.effect === 'memory') return { ...s, memoryAsked: false, memory: { footprint: {}, gpu: {}, gpuAt: s.now, ...(s.memory || {}), at: s.now }, message: e.message };
      return { ...s, busy: e.effect === 'sample' ? Math.max(0, s.busy - 1) : s.busy, listing: e.effect === 'list' ? false : s.listing, message: e.message };
    case 'open':
      return Number.isInteger(e.pid) && e.pid > 0 ? openTree({ ...s, screens: s.screens.map((sc) => (sc.name === 'trees' ? { ...sc, typing: null } : sc)) }, treeForPid(s, e.pid)) : s;
    case 'pick': {
      const t = choices(s)[e.index];
      return here(s).name === 'trees' && t ? openTree(s, t) : s;
    }
    case 'select':
      if (here(s).name === 'split') return e.pane === 'a' || e.pane === 'b' ? inPane(s, e.pane, (p) => onEvent(p, { type: 'select', id: e.id })) : s;
      return here(s).name === 'tree' ? patchHere(s, { sel: e.id }) : patchHere(s, { sel: e.index ?? 0 });
    case 'focus':
      return here(s).name === 'split' && (e.pane === 'a' || e.pane === 'b') ? patchHere(s, { focus: e.pane }) : s;
    case 'adopt': {
      // (A tree another pane gave to this one (n): shown at once, sampled again on its own, Auto on.)
      const x = e.slot;
      if (!x || x.pid === undefined || x.pid === null) return s;
      const next = push({ ...s, a: { ...x, gone: false, history: x.history || sampleHistory.empty() }, b: null, mark: null, auto: true, open: [''] }, { name: 'tree', sel: '' });
      return x.sample ? next : sample(next, 'a');
    }
    case 'toggle': {
      if (here(s).name === 'split') return e.pane === 'a' || e.pane === 'b' ? inPane(s, e.pane, (p) => onEvent(p, { type: 'toggle', id: e.id })) : s;
      if (here(s).name !== 'tree') return s;
      const row = treeOf(s) && flatten(treeOf(s), s.open).find((r) => r.node.id === e.id);
      if (!row) return s;
      const next = patchHere(s, { sel: e.id });
      return row.node.children.length ? { ...next, open: row.open ? closed(s.open, row.node) : opened(s.open, row.node) } : next;
    }
    case 'process':
      return here(s).name === 'tree' && s.a && s.a.sample ? push(s, { name: 'process', pid: e.pid, sel: 0 }) : s;
    case 'measure':
      return MEASURE_KEYS.includes(e.key) ? { ...s, measure: e.key } : s;
    case 'back': {
      // (A breadcrumb: back to that screen.)
      let next = s;
      while (next.screens.length > Math.max(1, e.depth + 1)) next = pop(next);
      return next;
    }
    case 'unbound': {
      // (A list's row button, by index, or a test's, by pid: that tree's app offered.)
      const screen = here(s);
      const index = e.pid ? choices(s).findIndex((t) => t.pid === e.pid) : e.index;
      const t = choices(s)[index];
      return screen.name === 'trees' && !screen.forCompare && t ? offerUnbound(patchHere(s, { sel: index }), t) : s;
    }
    case 'unbound-probe':
    case 'unbound-started':
    case 'unbound-log':
    case 'unbound-exit':
    case 'unbound-failed':
      return onUnbound(s, e);
    case 'log-pick':
    case 'log-all':
    case 'log-copy':
      return onLog(s, e);
    case 'setting':
      return onSetting(s, e);
    case 'setting-text': {
      // (A typed setting's field in the window, typed into: its whole text; the more FrogLight arguments' when it names none.)
      const id = TEXT_ROWS.has(e.id) ? e.id : runSettings.EXTRA.id;
      if (here(s).name !== 'unbound' || fromOption(s, id)) return s;
      return patchSettings(typeInto(s, id), (x) => ({ ...x, [id]: String(e.text || '') }));
    }
    case 'setting-done':
      return here(s).name === 'unbound' && here(s).typing != null ? patchHere(s, { typing: null }) : s;
    case 'key':
      return onKey(s, e.key);
    case 'lang':
      return i18n.LANGS.includes(e.lang) ? inLang(s, e.lang) : s;
    default:
      return s;
  }
}

/** The model: a key (a string) or an event (an object) applied to a state, a new state returned. */
function update(state, input) {
  return i18n.within(state.lang, () => (typeof input === 'string' ? onKey(state, input) : onEvent(state, input || {})));
}

// ---- what is on screen ----

const signedMB = (bytes) => {
  const v = MB(bytes);
  if (Math.abs(v) < 0.05) return '0.0';
  return `${v > 0 ? '+' : '−'}${Math.abs(v).toFixed(1)}`;
};

// ---- a report: files read in place of a running tree (tools/scalpel-report.cjs, the reader in tools/scalpel-report/) ----

/** A report's title for the crumbs: cut, so that a long reason does not push the bar's tools away. */
function reportTitle(screen) {
  const title = String((screen.report && screen.report.title) || tr('report'));
  return title.length > 48 ? `${title.slice(0, 47)}…` : title;
}

/**
 * o: the files of a report are asked for (the window's dialog; a terminal has none and says how to give them). Where
 * no report is shown yet, the example is shown meanwhile instead of nothing: a real report read by the same reader,
 * said to be an example, and replaced by the first report read.
 */
function openReport(s, compareWith = null) {
  const asked = ask({ ...s, message: null }, { kind: 'open-report', compareWith });
  if (here(s).name === 'report' || compareWith) return asked;
  return ask({ ...asked, busy: asked.busy + 1 }, { kind: 'load-report', example: true });
}

/**
 * A report read (`report`: { report, sources, paths }, scalpel-report.cjs's load or compare) is a screen over the one
 * shown; a line it points to chosen (`report-ref`) is shown under the bar, chosen again hidden.
 */
function onReport(s, e) {
  if (e.type === 'report-loading') return { ...s, busy: s.busy + 1, message: null };
  if (e.type === 'report') {
    const loaded = e.loaded;
    if (!loaded || !loaded.report || !Array.isArray(loaded.report.sections)) return { ...s, busy: Math.max(0, s.busy - 1), message: tr('the report could not be read') };
    const next = { ...s, busy: Math.max(0, s.busy - 1) };
    // (A Tracy capture has its own screen, wherever it was opened from: its time line and its views. The example
    // gives way to it as a report's does, and it takes the place of the capture shown before it.)
    if (loaded.window && Array.isArray(loaded.window.blocks) && !e.compared) {
      const tracy = { name: 'tracy', report: loaded.report, sources: loaded.sources || {}, paths: loaded.paths || [], example: Boolean(e.example), window: loaded.window, tab: 'timeline', sel: null, picked: null };
      if (here(s).name === 'tracy') return e.example ? next : { ...patchHere(next, tracy), message: null };
      if (here(s).name === 'report' && here(s).example) return { ...patchHere(next, tracy), message: null };
      return push(next, tracy);
    }
    const screen = { name: 'report', report: loaded.report, sources: loaded.sources || {}, paths: loaded.paths || [], compared: Boolean(e.compared), example: Boolean(e.example), sel: null };
    // (The example gives way to the first report read; it never covers one, and is not shown twice.)
    if (here(s).name === 'report' && here(s).example && !e.compared) return e.example ? next : { ...patchHere(next, screen), message: null };
    if (e.example && here(s).name === 'report') return next;
    return push(next, screen);
  }
  const screen = here(s);
  if (screen.name !== 'report' && screen.name !== 'tracy') return s;
  const file = Number(e.file);
  const line = Number(e.line);
  if (!Number.isInteger(file) || !Number.isInteger(line) || !screen.report.files[file]) return s;
  const same = screen.sel && screen.sel.file === file && screen.sel.line === line;
  return patchHere(s, { sel: same ? null : { file, line } });
}

// ---- Tracy: a capture's own screen. Its time line by thread, read again at each zoom and move at the level of detail
// the pane can show (tools/scalpel-report/timeline.flet), and its views: frames, zones, plots and memory, locks,
// messages, and what the reader says of it all. ----

const TRACY_TABS = [
  ['timeline', () => tr('Time line'), []],
  ['frames', () => tr('Frames'), ['frames']],
  ['zones', () => tr('Zones'), ['zones']],
  ['memory', () => tr('Plots and memory'), ['memory']],
  ['locks', () => tr('Locks'), ['locks']],
  ['messages', () => tr('Messages'), ['messages', 'timeline']],
  ['summary', () => tr('Summary'), ['summary']],
];

/** t: the Tracy menu. With no capture yet, its example, and the files asked for as o asks. */
function openTracy(s) {
  return ask({ ...s, busy: s.busy + 1, message: null }, { kind: 'load-report', example: true, tracy: true });
}

/** A window of the capture asked for: from and to in microseconds, kept within the capture and no narrower than 20 µs. */
/**
 * The window a key or a press acts on: the one asked for last while its answer is on its way (`want`), else the one
 * drawn. Keys pressed faster than windows are read each start from where the one before them goes, not from what
 * is still on the screen.
 */
function tracyAim(s) {
  const screen = here(s);
  // (Nothing on its way: a window asked for and never answered, its read having failed, is forgotten.)
  return screen.want && s.busy > 0 ? { ...screen.window, from: screen.want.from, to: screen.want.to } : screen.window;
}

function tracyWindow(s, from, to) {
  const screen = here(s);
  const w = tracyAim(s);
  // (Already at the narrowest: zooming in further asks for nothing.)
  if (to - from < 20 && w.to - w.from <= 20) return s;
  const span = Math.max(20, Math.min(w.last - w.first, to - from));
  const a = clamp(from, w.first, Math.max(w.first, w.last - span));
  if (a === w.from && a + span === w.to) return s;
  return ask(patchHere({ ...s, busy: s.busy + 1 }, { want: { from: a, to: a + span } }), { kind: 'tracy-window', paths: screen.paths, from: a, to: a + span });
}

function tracyKey(s, key) {
  const screen = here(s);
  const w = tracyAim(s);
  if (key === 'escape' && (screen.sel || screen.picked)) return patchHere(s, { sel: null, picked: null });
  if (BACK.has(key)) return pop(s);
  if (key === 'o') return ask({ ...s, message: null }, { kind: 'open-report', compareWith: null });
  if (/^[1-7]$/.test(key)) return patchHere(s, { tab: TRACY_TABS[Number(key) - 1][0], sel: null });
  if (key === 'tab') return patchHere(s, { tab: TRACY_TABS[(TRACY_TABS.findIndex((t) => t[0] === screen.tab) + 1) % TRACY_TABS.length][0], sel: null });
  if (screen.tab !== 'timeline') return key === 'left' ? pop(s) : s;
  const span = w.to - w.from;
  const mid = w.from + span / 2;
  switch (key) {
    case '+':
    case '=':
      return tracyWindow(s, Math.round(mid - span / 4), Math.round(mid + span / 4));
    case '-':
      return tracyWindow(s, Math.round(mid - span), Math.round(mid + span));
    case 'left':
      return tracyWindow(s, Math.round(w.from - span / 4), Math.round(w.to - span / 4));
    case 'right':
      return tracyWindow(s, Math.round(w.from + span / 4), Math.round(w.to + span / 4));
    case '0':
      return tracyWindow(s, w.first, w.last);
    default:
      return s;
  }
}

/**
 * The capture's screen heard from: a window read (`tracy-window`); a block pressed (`tracy-block`: said under the bar,
 * with its source; pressed again, zoomed onto); a frame's column pressed (`tracy-frame`: zoomed onto); a view chosen.
 */
function onTracy(s, e) {
  const screen = here(s);
  if (e.type === 'tracy-window') {
    const next = { ...s, busy: Math.max(0, s.busy - 1) };
    if (screen.name !== 'tracy' || !e.window || !Array.isArray(e.window.blocks) || JSON.stringify(e.paths) !== JSON.stringify(screen.paths)) return next;
    // (A part of a capture read again knows only its own ends: the capture's are the first window's.)
    const window = e.window.part ? { ...e.window, first: screen.window.first, last: screen.window.last } : e.window;
    // (The window asked for last is still on its way while this one is an earlier answer.)
    const want = screen.want && e.from === screen.want.from && e.to === screen.want.to ? null : screen.want || null;
    return patchHere(next, { window, picked: null, want });
  }
  if (screen.name !== 'tracy') return s;
  const w = screen.window;
  const unit = (w.to - w.from) / w.columns;
  if (e.type === 'tracy-tab') return TRACY_TABS.some((t) => t[0] === e.tab) ? patchHere(s, { tab: e.tab, sel: null }) : s;
  if (e.type === 'tracy-frame') {
    const column = Number(e.column);
    if (!Number.isInteger(column) || column < 0 || column >= w.columns || !w.frames[column]) return s;
    const from = w.from + column * unit;
    const length = w.frames[column] / 1000;
    return tracyWindow(s, Math.round(from - length * 0.25), Math.round(from + length * 1.5));
  }
  const index = Number(e.index);
  const block = Number.isInteger(index) ? w.blocks[index] : null;
  if (!block) return s;
  if (screen.picked !== index) return patchHere(s, { picked: index, sel: null });
  const from = w.from + block[1] * unit;
  const length = block[2] * unit;
  return tracyWindow(s, Math.round(from - length * 0.1), Math.round(from + length * 1.1));
}

/** A time of the capture, counted from its first zone: "+0.264 s"; in a window of under 10 ms, "+1.234 ms". */
const tracyTime = (w, at) => (w.to - w.from < 10000 ? `+${((at - w.first) / 1e3).toFixed(3)} ms` : `+${((at - w.first) / 1e6).toFixed(3)} s`);
/** A length of time in nanoseconds as a person reads it (the reader's own sentences use the same words). */
function tracySpan(ns) {
  if (ns < 1000) return `${Math.round(ns)} ns`;
  const us = ns / 1000;
  if (us < 999.5) return `${(Math.round(us * (us < 10 ? 100 : us < 100 ? 10 : 1)) / (us < 10 ? 100 : us < 100 ? 10 : 1)).toFixed(us < 10 ? 2 : us < 100 ? 1 : 0)} µs`;
  return tracyLength(Math.round(us));
}
/** A length of time in microseconds: a window's. */
function tracyLength(us) {
  if (us < 1000) return `${Math.round(us)} µs`;
  // (Rounded half up on whole numbers, as the reader rounds: 58650 µs is 58.7 ms in both.)
  const fixed = (unit, places) => (Math.round((us * 10 ** places) / unit) / 10 ** places).toFixed(places);
  if (us < 1e6) return `${fixed(1000, us < 10000 ? 2 : us < 100000 ? 1 : 0)} ms`;
  return `${fixed(1e6, 2)} s`;
}
/** A share as a CSS length: "12.5%". */
const pctOf = (n, of) => `${+((n * 100) / of).toFixed(3)}%`;

/**
 * The capture's screen: its views (`tabs`), the one shown. The time line: rows (a thread, then a row a depth),
 * blocks placed in shares of the width, the frames above them (a bar a column, the slow ones marked), what the window
 * holds. The other views: the reader's sections, as a report's screen shows them.
 */
function tracyScreen(s, v) {
  const screen = here(s);
  const r = screen.report;
  const w = screen.window;
  const asReport = reportScreen(s, { ...v });
  const sections = asReport.report.sections;
  const tab = TRACY_TABS.find((t) => t[0] === screen.tab) || TRACY_TABS[0];
  const has = (ids) => ids.length === 0 || sections.some((x) => ids.includes(x.id) && (x.statements.length || x.tables.length || x.series.length));
  const longest = Math.max(1, ...w.frames);
  const slowFrom = (() => {
    const said = (sections.find((x) => x.id === 'frames') || { statements: [] }).statements.map((st) => /slow: ([\d.]+) (ns|µs|ms|s) or more/.exec(st.text)).find(Boolean);
    return said ? Number(said[1]) * { ns: 1, µs: 1e3, ms: 1e6, s: 1e9 }[said[2]] : Infinity;
  })();
  const picked = screen.picked !== null && w.blocks[screen.picked] ? w.blocks[screen.picked] : null;
  const unit = (w.to - w.from) / w.columns;
  const blockText = (b) => (b[3] > 1 ? `${b[3]} ${tr('zones')} · ${tracySpan(b[6])}` : `${b[4]} · ${tracySpan(b[6])}${b[7] ? ` · ${b[7]}` : ''}`);
  v.tracy = {
    title: r.title,
    example: asReport.report.example ? { ...asReport.report.example, hint: tr('This is an example, not your data. Open a Tracy capture (o), or give its path on the command line.') } : null,
    tabs: TRACY_TABS.map(([key, label, ids], i) => ({ key, n: i + 1, label: label(), selected: key === tab[0], empty: !has(ids) })),
    tab: tab[0],
    files: asReport.report.files,
    notes: asReport.report.notes,
    timeline:
      tab[0] !== 'timeline'
        ? null
        : {
            from: tracyTime(w, w.from),
            to: tracyTime(w, w.to),
            span: tracyLength(w.to - w.from),
            whole: w.from <= w.first && w.to >= w.last,
            holds: tr('{zones} zones in {blocks} blocks', { zones: w.zones, blocks: w.blocks.length }),
            dropped: w.dropped ? tr('{n} more zones are not drawn: zoom in', { n: w.dropped }) : null,
            ticks: [0, 1, 2, 3].map((i) => ({ left: `${i * 25}%`, text: tracyTime(w, w.from + ((w.to - w.from) * i) / 4) })),
            frames: w.frames.map((dur, column) => (dur ? { column, left: pctOf(column, w.columns), height: Math.max(4, Math.round((dur * 100) / longest)), slow: dur >= slowFrom, title: tracySpan(dur) } : null)).filter(Boolean),
            rows: w.rows.map((row) => ({ thread: row.thread, depth: row.depth })),
            blocks: w.blocks.map((b, index) => ({
              index,
              row: b[0],
              left: pctOf(b[1], w.columns),
              width: pctOf(b[2], w.columns),
              // (A name is written in a block wide enough to hold some of it.)
              label: b[3] === 1 && b[2] * 1000 >= w.columns * 28 ? b[4] : '',
              kind: b[3] > 1 ? 'many' : /^lock-/.test(b[5]) ? b[5] : 'zone',
              title: blockText(b),
              picked: index === screen.picked,
            })),
          },
    picked: picked ? { text: blockText(picked), at: tracyTime(w, w.from + picked[1] * unit), source: picked[7] || null, ref: refView(screen, { file: picked[8], line: picked[9] }) } : null,
    // (The other views are the reader's sections, drawn as a report's.)
    report: tab[0] === 'timeline' ? null : { ...asReport.report, example: null, files: [], notes: [], title: tab[1](), subtitle: '', sections: sections.filter((x) => tab[2].includes(x.id)) },
  };
  v.message = asReport.message || (picked ? `${blockText(picked)}   ${tracyTime(w, w.from + picked[1] * unit)}${picked[9] ? `   ${v.tracy.picked.ref.name}:${picked[9]}` : ''}` : v.message);
  return v;
}

function reportKey(s, key) {
  const screen = here(s);
  if (key === 'escape' && screen.sel) return patchHere(s, { sel: null });
  if (BACK.has(key) || key === 'left') return pop(s);
  if (key === 'o') return openReport(s);
  if (key === 'c' && !screen.compared && !screen.example && !screen.report.pane) return openReport(s, screen.paths);
  return s;
}

/** A ref with what the page shows of it: the file's name, and the line's text when it was kept. */
function refView(screen, ref) {
  const file = screen.report.files[ref.file];
  return { file: ref.file, line: ref.line, name: file ? file.name : '', text: screen.sources[`${ref.file}:${ref.line}`] ?? null };
}

/**
 * A report's screen. A saved pane's is the view it was saved with, drawn as it was drawn live (its crumbs, keys and
 * status this screen's: nothing in it is sampled again); any other report's is `report`: its files, the reader's
 * notes, its sections, the line chosen.
 */
function reportScreen(s, v) {
  const screen = here(s);
  const r = screen.report;
  const pane = r.pane && typeof r.pane === 'object' && typeof r.pane.screen === 'string' && r.pane.screen !== 'report' ? r.pane : null;
  const saved = (r.sections.find((x) => x.id === 'summary') || { statements: [] }).statements.map((st) => st.text);
  if (pane) return { ...pane, lang: v.lang, crumbs: v.crumbs, keys: v.keys, message: v.message, status: { ...(pane.status || {}), busy: v.status.busy, auto: false, saved: true }, saved: { title: r.title, summary: saved } };
  const refs = (list) => (list || []).map((ref) => refView(screen, ref));
  v.report = {
    title: r.title,
    subtitle: r.subtitle,
    compared: screen.compared,
    // (The example says so, with how to show one's own files in its place.)
    example: screen.example ? { label: tr('Example'), hint: tr('This is an example, not your data. Open a trace, logs or a black box report (o), or give its path on the command line.') } : null,
    labels: { lines: tr('lines'), line: tr('line') },
    files: r.files.map((f) => ({ name: f.name, kind: f.kind, size: f.size, lines: f.lines })),
    notes: r.notes.map((n) => ({ level: n.level, text: n.text, ...refView(screen, n) })),
    sections: r.sections.map((section) => ({
      id: section.id,
      title: section.title,
      statements: section.statements.map((st) => ({ text: st.text, tone: st.tone, refs: refs(st.refs) })),
      tables: section.tables.map((table) => ({
        title: table.title,
        columns: table.columns,
        // (How wide each column is drawn: figures, a short text (a time, a level), or a text that takes what is left.)
        kinds: table.columns.map((_, i) => (table.numeric[i] ? 'num' : String(table.columns[i]).length <= 14 && table.rows.every((row) => String(row.cells[i] ?? '').length <= 14) ? 'short' : 'wide')),
        bars: table.rows.some((row) => row.share >= 0),
        more: table.more,
        rows: table.rows.map((row) => ({ cells: row.cells, share: Math.max(0, Math.min(100, Math.round(row.share / 10))), tone: row.tone, depth: row.depth, refs: refs(row.refs) })),
      })),
      series: section.series.map((series) => ({ name: series.name, first: series.first, highest: series.highest, last: series.last, change: series.change, spark: reportSpark(series.values), refs: refs(series.refs) })),
    })),
    sel: screen.sel ? refView(screen, screen.sel) : null,
  };
  // (The line chosen is said where a pane says things: under its bar, above what scrolls.)
  if (v.report.sel) v.message = `${v.report.sel.name}:${v.report.sel.line}${v.report.sel.text === null ? '' : `   ${v.report.sel.text}`}`;
  return v;
}

/** A series' values as heights from 0 to 100, at most 60 of them, for the page's bars. */
function reportSpark(values) {
  const list = Array.isArray(values) ? values.filter((x) => typeof x === 'number' && Number.isFinite(x)) : [];
  if (!list.length) return [];
  const step = Math.ceil(list.length / 60);
  const kept = list.filter((_, i) => i % step === 0 || i === list.length - 1);
  const lo = Math.min(...kept);
  const hi = Math.max(...kept);
  return kept.map((x) => (hi > lo ? Math.round(((x - lo) / (hi - lo)) * 100) : 50));
}

function crumbs(s) {
  const out = [];
  for (const screen of s.screens) {
    if (screen.name === 'trees') out.push(screen.forCompare ? tr('compare {name} with…', { name: s.a ? s.a.name : '' }) : tr('running trees'));
    else if (screen.name === 'pick') out.push(screen.forCompare ? tr('processes to compare') : tr('pick processes'));
    else if (screen.name === 'tree') out.push(s.a ? s.a.name : tr('tree'));
    else if (screen.name === 'process') {
      const p = s.a && s.a.sample && s.a.sample.processes.find((x) => x.pid === screen.pid);
      out.push(p ? `${labelOf(p, frogLightAs(s.a))} ${p.pid}` : `pid ${screen.pid}`);
    } else if (screen.name === 'heaps') out.push(tr('V8 heaps'));
    else if (screen.name === 'frames') out.push(tr('Frames'));
    else if (screen.name === 'compare') out.push(tr('with {name}', { name: s.b ? s.b.name : s.unbound ? `${s.unbound.app} · unbound-electron` : '…' }));
    else if (screen.name === 'split') out.push(tr('split view'));
    else if (screen.name === 'unbound') out.push(tr('{app} on unbound-electron', { app: screen.target.app }));
    else if (screen.name === 'report') out.push(screen.compared ? tr('comparison') : screen.example ? tr('example report') : reportTitle(screen));
    else if (screen.name === 'tracy') out.push(screen.example ? tr('Tracy: example capture') : `Tracy: ${reportTitle(screen)}`);
  }
  return out;
}

function keysOf(s) {
  const screen = here(s);
  const sampling = [['r', tr('sample')], ['a', s.auto ? tr('auto off') : tr('auto')], ['+ −', tr('every {n} s', { n: s.every })], ['m', tr('mark')], ...(s.mark ? [['u', tr('unmark')]] : []), ['s', tr('save')]];
  // (L gives the next language: said in its own words.)
  const lang = ['L', `→ ${i18n.NAMES[i18n.nextLang(s.lang)]}`];
  switch (screen.name) {
    case 'trees':
      if (screen.typing !== null && screen.typing !== undefined) return [['0-9', 'pid'], ['⏎', tr('open')], ['esc', tr('cancel')]];
      return [
        ['↑↓', tr('move')],
        ['⏎', tr('open')],
        ['1-9', tr('open #')],
        ['p', tr('type a pid')],
        ['s', tr('pick processes')],
        ['r', tr('list again')],
        ...(!screen.forCompare ? [['o', tr('open a report')], ['t', tr('Tracy')]] : []),
        ...(!screen.forCompare && unboundOffered(choices(s)[screen.sel]) ? [['x', tr('unbound (experimental)')]] : []),
        ...(s.panes && !screen.forCompare && screen.sel < choices(s).length ? [['n', tr('open in a new pane')]] : []),
        lang,
        ['q', screen.forCompare ? tr('back') : tr('quit')],
      ];
    case 'pick': {
      if (screen.typing) return [['type', tr('filter')], ['⏎', tr('done')], ['esc', tr('clear')]];
      const n = screen.picked.length;
      const go = n ? (screen.forCompare ? tr('compare the {n}', { n }) : tr('open the {n}', { n })) : screen.forCompare ? tr('compare this one') : tr('open this one');
      return [['↑↓', tr('move')], ['space', tr('tick')], ['a', tr('tick all shown')], ['⏎', go], ['/', tr('filter')], ['r', tr('list again')], lang, ['q', tr('back')]];
    }
    case 'tree':
      return [
        ['↑↓', tr('move')],
        ['⏎ →', tr('open')],
        ['←', tr('close')],
        ['e', tr('open all')],
        ['1-9', tr('open #')],
        ['v V', tr('size by {measure}', { measure: measureText(MEASURE_KEYS[(MEASURE_KEYS.indexOf(s.measure) + 1) % MEASURE_KEYS.length]) })],
        ['g', s.pivot === 'role' ? (s.measure === 'memory' ? tr('by group') : tr('by part')) : tr('by role')],
        ['i', tr('process')],
        ['h', tr('V8 heaps')],
        ...(framesOffered(s.a) ? [['f', tr('frames')]] : []),
        ...(s.measure === 'memory' ? [['t', s.tables ? tr('hide tables') : tr('tables')]] : []),
        ['c', tr('compare')],
        ...(s.panes ? [['n', tr('new pane')]] : []),
        ...(unboundOffered(s.a) && !s.a.gone ? [['x', tr('unbound (experimental)')]] : []),
        ...sampling,
        ['o', tr('open a report')],
        lang,
        ['q', tr('back')],
      ];
    case 'process':
    case 'heaps':
    case 'frames':
      return [['↑↓', tr('scroll')], ...(screen.name !== 'heaps' ? [['?', s.explain ? tr('hide what they mean') : tr('what each one means')]] : []), ...sampling, lang, ['q', tr('back')]];
    case 'compare':
      if (s.unbound) return [...(s.b ? [['w', tr('split view')]] : []), ['r', tr('sample both')], ['a', s.auto ? tr('auto off') : tr('auto')], ['s', tr('save')], lang, ...(s.unbound.pick ? [['esc', tr('let the picked lines go')]] : []), ['q', tr('stop the run, back')]];
      return [['w', tr('split view')], ['r', tr('sample both')], ['s', tr('save')], lang, ['q', tr('back')]];
    case 'split':
      return [
        ['tab', tr('the other side')],
        ['↑↓', tr('move')],
        ['⏎ →', tr('open')],
        ['←', tr('close')],
        ['e', tr('open all')],
        ['g', s.pivot === 'role' ? (s.measure === 'memory' ? tr('by group') : tr('by part')) : tr('by role')],
        ['w', tr('the table')],
        ...(s.panes ? [['n', tr('this side in a new pane')]] : []),
        ['r', tr('sample both')],
        ['a', s.auto ? tr('auto off') : tr('auto')],
        ['s', tr('save')],
        lang,
        ['q', tr('back')],
      ];
    case 'unbound': {
      const id = SETTING_ROWS[screen.sel || 0];
      const agent = id === runSettings.USER_AGENT.id;
      if (screen.typing !== null && screen.typing !== undefined) return [['type', agent ? tr('the user agent') : tr('FrogLight arguments')], ['⏎', tr('done')], ['esc', tr('cancel')]];
      const onText = TEXT_ROWS.has(id);
      const change = !onText ? ['←→', tr('its value')] : fromOption(s, id) ? null : ['→', agent ? tr('type it') : tr('type them')];
      return [['↑↓', tr('a setting')], change, ['0', tr('defaults')], [onText ? 'x' : '⏎', tr('start')], lang, ['q', tr('cancel')]].filter(Boolean);
    }
    case 'tracy':
      return [
        ['1-7', tr('a view')],
        ...(screen.tab === 'timeline' ? [['+ −', tr('zoom')], ['← →', tr('move')], ['0', tr('all of it')]] : []),
        ...(screen.sel ? [['esc', tr('hide the line')]] : []),
        ['o', tr('open a capture')],
        lang,
        ['q', s.screens.length === 1 ? tr('quit') : tr('back')],
      ];
    case 'report':
      return [...(screen.sel ? [['esc', tr('hide the line')]] : []), ['o', tr('open a report')], ...(screen.compared || screen.example || screen.report.pane ? [] : [['c', tr('compare with…')]]), lang, ['q', s.screens.length === 1 ? tr('quit') : tr('back')]];
    default:
      return [];
  }
}

function treesView(s) {
  const screen = here(s);
  return {
    listed: s.listed,
    forCompare: screen.forCompare ? (s.a ? s.a.name : '') : null,
    typing: screen.typing ?? null,
    items: choices(s).map((t, index) => ({
      index,
      n: index + 1,
      kind: t.kind,
      kindLabel: kindText(t),
      tags: tagsOf(t),
      native: t.kind === 'froglight' && t.native !== false,
      self: Boolean(t.self),
      jsBridge: t.jsBridge ?? null,
      unbound: unboundOffered(t) && !screen.forCompare,
      pid: t.pid,
      name: t.name,
      label: t.label,
      processes: t.processes,
      rss: MB(t.rss),
      // (Its footprint without the GPU's memory, and with it: null until the first read, the RSS shown meanwhile.)
      ram: memoryOf(t, s.memory) ? MB(memoryOf(t, s.memory).ram) : null,
      total: memoryOf(t, s.memory) ? MB(memoryOf(t, s.memory).total) : null,
      cpu: t.cpu ?? null,
      selected: screen.sel === index,
    })),
    cpu: choices(s).some((t) => t.cpu !== null && t.cpu !== undefined),
    promptSelected: screen.sel === choices(s).length,
  };
}

function pickView(s) {
  const screen = here(s);
  const all = s.procs || [];
  const matches = pickMatches(all, screen.filter);
  const shown = matches.slice(0, PICK_SHOWN);
  const picked = screen.picked.map((pid) => all.find((r) => r.pid === pid)).filter(Boolean);
  return {
    listed: s.procs !== null,
    forCompare: screen.forCompare ? (s.a ? s.a.name : '') : null,
    filter: screen.filter,
    typing: screen.typing,
    total: all.length,
    matching: matches.length,
    more: matches.length - shown.length,
    rows: shown.map((r, index) => ({ index, pid: r.pid, program: r.program, role: r.role === r.program ? '' : r.role, rss: MB(r.rss), tree: r.tree, kind: r.kind, ticked: screen.picked.includes(r.pid), selected: index === screen.sel })),
    picked: { count: picked.length, rss: MB(picked.reduce((sum, r) => sum + r.rss, 0)), names: picked.map((r) => `${r.program} ${r.pid}`) },
  };
}

/** A summary's groups, each with its MB and share, in GROUPS' order (so that a group keeps its colour). */
function groupsOf(r) {
  return scalpel.GROUPS.filter((g) => r.groups[g.key] >= 0.05).map((g) => ({ key: g.key, label: tr(g.label), mb: r.groups[g.key], share: r.footprint ? r.groups[g.key] / r.footprint : 0 }));
}

function roleTable(r) {
  const used = scalpel.GROUPS.filter((g) => r.groups[g.key] >= 0.5);
  const roles = Object.entries(r.roles).sort((a, b) => b[1].footprint - a[1].footprint);
  return {
    groups: used.map(({ key, label }) => ({ key, label: tr(label) })),
    rows: roles.map(([role, v]) => ({ role, count: v.count, total: v.footprint, values: used.map((g) => v.groups[g.key]) })),
    all: { role: tr('all'), count: r.processes, total: r.footprint, values: used.map((g) => r.groups[g.key]) },
  };
}

function treeView(s) {
  const screen = here(s);
  const a = s.a;
  if (!a || !a.sample) return { name: a ? a.name : '', loading: true };
  const measure = s.measure;
  const memory = measure === 'memory';
  const root = buildTree(a.sample, s.pivot, a.name, { froglight: frogLightAs(a), measure });
  const rows = flatten(root, s.open);
  const mark = s.mark ? valuesById(buildTree(s.mark.sample, s.pivot, a.name, { measure })) : null;
  const was = (id) => (mark ? mark.get(id) || 0 : 0);
  const sel = Math.max(0, rows.findIndex((r) => r.node.id === screen.sel));
  const summary = scalpel.summarize([a.sample], s.top);
  const held = heldBy(a.sample);
  const out = {
    name: a.name,
    pid: a.pid,
    kind: a.kind,
    kindLabel: kindText(a),
    tags: tagsOf(a),
    label: a.label,
    unbound: unboundOffered(a),
    gone: a.gone,
    pivot: s.pivot,
    measure,
    unit: unitText(measure),
    about: tr(measureOf(measure).about),
    measured: measuredIn(a.sample, measure),
    measures: hw.MEASURES.map((m) => ({
      key: m.key,
      label: tr(m.label),
      text: !measuredIn(a.sample, m.key) ? '–' : m.key === 'memory' ? withUnit('memory', held.ram) : withUnit(m.key, totalOf(a.sample, m.key)),
      whole: m.key === 'memory' && held.gpu !== null ? hw.format('memory', held.whole) : null,
      selected: m.key === measure,
      measured: measuredIn(a.sample, m.key),
      spark: sparkOf(m.key, sampleHistory.points(a.history).map((h) => h.totals[m.key])),
    })),
    trend: trendOf(a, measure),
    machine: a.sample.hardware ? hw.machineText(a.sample.hardware.machine, a.sample.hardware.gpuBusy) : null,
    total: memory ? MB(root.bytes) : root.value,
    totalText: hw.format(measure, root.value),
    ram: MB(held.ram),
    whole: held.gpu === null ? null : MB(held.whole),
    processes: a.sample.processes.length,
    groups: groupsOf(summary),
    tables: s.tables,
    table: roleTable(summary),
    caseLines: scalpel.renderCase(a.name, summary).split('\n'),
    heaps: a.sample.heaps.length,
    windows: windowsOf(a).map(windowBrief),
    framesOffered: framesOffered(a),
    picked: a.pids ? { asked: a.pids.length, read: a.sample.processes.length } : null,
    rows: rows.map((r, i) => ({
      id: r.node.id,
      depth: r.depth,
      label: r.node.label,
      note: r.node.note || '',
      kind: r.node.kind,
      group: r.node.group || null,
      pid: r.node.pid || null,
      mb: memory ? MB(r.node.bytes) : null,
      value: r.node.value,
      text: hw.format(measure, r.node.value),
      share: root.value ? r.node.value / root.value : 0,
      delta: mark ? (memory ? MB(r.node.value - was(r.node.id)) : r.node.value - was(r.node.id)) : null,
      deltaText: mark ? (mark.has(r.node.id) ? hw.formatDelta(measure, r.node.value - was(r.node.id)) : tr('new')) : null,
      isNew: mark ? !mark.has(r.node.id) : false,
      spark: sparkOf(measure, seriesOf(a.history, measure, r.node)),
      open: r.open,
      leaf: r.node.children.length === 0,
      selected: i === sel,
      shortcut: r.depth === 1 && r.parent === '' ? root.children.indexOf(r.node) + 1 : null,
    })),
    since: null,
  };
  if (s.mark) {
    const before = scalpel.summarize([s.mark.sample], s.top);
    const lines = scalpel.renderSideBySide({ mark: before, now: summary }).split('\n');
    lines[0] = tr('since the mark ({at}), MB:', { at: clock(s.mark.at) });
    out.since = {
      at: clock(s.mark.at),
      total: summary.footprint - before.footprint,
      groups: scalpel.GROUPS.filter((g) => summary.groups[g.key] >= 0.05 || before.groups[g.key] >= 0.05).map((g) => ({ key: g.key, label: tr(g.label), delta: summary.groups[g.key] - before.groups[g.key] })),
      lines,
    };
  }
  return out;
}

function heapIsolates(heaps, roleOfPid) {
  return heaps.map((h) => ({
    who: `${roleOfPid.get(h.pid) || tr('process')} ${h.pid}`,
    name: isolateName(h),
    physical: MB(h.heap.physical),
    used: MB(h.heap.used),
    spaces: h.spaces
      .filter((sp) => sp.physical > 0)
      .sort((x, y) => y.physical - x.physical)
      .map((sp) => ({ name: spaceName(sp.name), physical: MB(sp.physical), used: MB(sp.used) })),
  }));
}

const HEAPS_HINT = 'No V8 heaps: they are written by the isolates of an app started with UNBOUND_ELECTRON_HEAP_STATS=<folder> (scalpel --case sets it; Electron does not write them).';

function processView(s) {
  const screen = here(s);
  const p = s.a && s.a.sample && s.a.sample.processes.find((x) => x.pid === screen.pid);
  if (!p) return { pid: screen.pid, gone: true };
  const before = s.mark && s.mark.sample.processes.find((x) => x.pid === p.pid);
  const was = before ? new Map(before.categories.map((c) => [c.category, c.dirty])) : null;
  const categories = [...p.categories].sort((x, y) => y.dirty - x.dirty || y.clean - x.clean || (x.category < y.category ? -1 : 1));
  const roleOfPid = new Map(s.a.sample.processes.map((x) => [x.pid, x.role]));
  const heaps = s.a.sample.heaps.filter((h) => h.pid === p.pid);
  return {
    pid: p.pid,
    role: p.role,
    label: labelOf(p, frogLightAs(s.a)),
    footprint: MB(p.footprint),
    groups: scalpel.GROUPS.filter((g) => p.groups[g.key] > 0)
      .map((g) => ({ key: g.key, label: tr(g.label), mb: MB(p.groups[g.key]), share: p.footprint ? p.groups[g.key] / p.footprint : 0 }))
      .sort((x, y) => y.mb - x.mb),
    marked: Boolean(was),
    rows: categories.map((c, i) => ({
      category: c.category,
      name: scalpel.nameOf(c.category),
      group: scalpel.groupOf(c.category),
      groupLabel: groupText(scalpel.groupOf(c.category)),
      dirty: MB(c.dirty),
      share: p.footprint ? c.dirty / p.footprint : 0,
      clean: MB(c.clean),
      reclaimable: MB(c.reclaimable),
      regions: c.regions,
      delta: was ? MB(c.dirty - (was.get(c.category) || 0)) : null,
      selected: i === screen.sel,
    })),
    heaps: heapIsolates(heaps, roleOfPid),
    trend: { spark: sparkOf('memory', sampleHistory.points(s.a.history).map((h) => (h.byPid[p.pid] ? h.byPid[p.pid].values.memory : null))), span: spanText(s.a.history) },
    hardware: processHardware(p, s.a.sample, s.a.history),
    columns: CATEGORY_ABOUT.map(([key, about]) => ({ key, name: tr(key), about: tr(about) })),
    explain: s.explain,
  };
}

/**
 * How full a process's line is, as a gauge: its segments' shares and what the whole is. CPU: of one core, or of as many
 * as it keeps busy, each kind of core a segment; threads: the running ones; GPU: of its time; GPU memory: of its
 * footprint; energy, disk and network: of the whole tree's.
 */
function gaugeOf(key, p, sample) {
  const h = p.hardware;
  // (A tree of one process: all of it, which says nothing.)
  const ofTree = () => {
    if (sample.processes.length < 2) return null;
    const v = valueOf(key, p);
    const total = totalOf(sample, key);
    return v === null ? null : { segments: [{ part: 'all', share: total ? v / total : 0 }], whole: tr("of the tree's") };
  };
  switch (key) {
    case 'cpu': {
      const cores = Math.max(1, Math.ceil(h.cpu - 1e-9));
      const segments = h.cpuP !== null ? [{ part: 'performance', share: h.cpuP / cores }, { part: 'efficiency', share: Math.max(0, h.cpu - h.cpuP) / cores }] : [{ part: 'all', share: h.cpu / cores }];
      return { segments, whole: cores === 1 ? tr('of one core') : tr('of {n} cores', { n: cores }) };
    }
    case 'threads':
      return h.threads ? { segments: [{ part: 'running', share: (h.running || 0) / h.threads }], whole: tr('running') } : null;
    case 'gpu':
      return { segments: [{ part: 'all', share: clamp(h.gpu || 0, 0, 1) }], whole: tr("of the GPU's time") };
    case 'vram':
      return p.footprint ? { segments: [{ part: 'all', share: hw.gpuMemoryOf(p).bytes / p.footprint }], whole: tr('of its footprint') } : null;
    case 'energy':
    case 'disk':
    case 'network':
      return ofTree();
    default:
      return null;
  }
}

/**
 * What a process takes of the machine beyond memory, a line each: { key, label, text, about, gauge, spark }, the
 * gauge and the graph of its last samples where `sample` and `history` are given.
 */
function processHardware(p, sample = null, history = sampleHistory.empty()) {
  const lines = hardwareLines(p);
  for (const line of lines) {
    line.gauge = sample && line.key !== 'note' && line.key !== 'neural' ? gaugeOf(line.key, p, sample) : null;
    line.spark = MEASURE_KEYS.includes(line.key) ? sparkOf(line.key, sampleHistory.points(history).map((h) => (h.byPid[p.pid] ? h.byPid[p.pid].values[line.key] : null))) : null;
  }
  return lines;
}

/**
 * A process's lines beyond memory: { key, label, value, details, text, about }: the value said big, the details beside
 * it, and both as one line of text for the terminal.
 */
function hardwareLines(p) {
  const h = p.hardware;
  const f = hw.format;
  const line = (key, label, value, details, text = null) => {
    const kept = details.filter(Boolean);
    return { key, label: tr(label), value, details: kept, text: text || [value, ...kept].join(' · '), about: HARDWARE_ABOUT[key] ? tr(HARDWARE_ABOUT[key]) : '', idle: false };
  };
  const soFar = (seconds) => tr('{s} s so far', { s: seconds.toFixed(1) });
  const vramText = hw.bytesText(hw.gpuMemoryOf(p).bytes);
  const vram = line('vram', 'GPU memory', vramText, [tr("footprint's GPU categories")], `${vramText}, ${tr("footprint's GPU categories")}`);
  if (!h) return [vram];
  const lines = [];
  const rest = (list) => list.filter(Boolean).join(' · ');
  if (h.cpu === null) lines.push(line('note', 'not yours', '', [], tr('macOS gives its CPU, threads, energy and disk only for your own processes')));
  else lines.push(line('cpu', 'CPU', f('cpu', h.cpu), [h.cpuP !== null ? tr('performance cores {p}, efficiency cores {e}', { p: f('cpu', h.cpuP), e: f('cpu', Math.max(0, h.cpu - h.cpuP)) }) : null, soFar(h.totals.cpu)]));
  if (h.threads !== null) {
    const details = [tr('{n} running', { n: h.running }), h.wakeups !== null ? tr('{n} wakeups/s', { n: Math.round(h.wakeups) }) : null, h.ipc ? tr('IPC {ipc} (instructions per cycle)', { ipc: h.ipc.toFixed(2) }) : null];
    lines.push(line('threads', 'Threads', String(h.threads), details, rest([`${h.threads}, ${details[0]}`, ...details.slice(1)])));
  }
  lines.push(line('gpu', 'GPU', f('gpu', h.gpu), [soFar(h.totals.gpu)], `${tr('{pct} of its time', { pct: f('gpu', h.gpu) })} · ${soFar(h.totals.gpu)}`));
  lines.push(vram);
  if (h.energy !== null) {
    const details = [h.energyP !== null ? tr('{w} on the performance cores', { w: f('energy', h.energyP) }) : null, tr('{j} J so far', { j: h.totals.energy.toFixed(1) })];
    lines.push(line('energy', 'Energy', f('energy', h.energy), [tr("its CPU's"), ...details], rest([`${f('energy', h.energy)}, ${tr("its CPU's")}`, ...details])));
  }
  if (h.diskRead !== null) {
    const details = [tr('read {read}, written {written}', { read: hw.perSecond(h.diskRead), written: hw.perSecond(h.diskWrite) }), tr('{read} read, {written} written so far', { read: hw.bytesText(h.totals.diskRead), written: hw.bytesText(h.totals.diskWrite) })];
    lines.push(line('disk', 'Disk', hw.perSecond(h.diskRead + h.diskWrite), details, rest(details)));
  }
  const net = [tr('in {in}, out {out}', { in: hw.perSecond(h.netIn), out: hw.perSecond(h.netOut) }), tr('{in} in, {out} out on its open sockets', { in: hw.bytesText(h.totals.netIn), out: hw.bytesText(h.totals.netOut) })];
  lines.push(line('network', 'Network', hw.perSecond(h.netIn + h.netOut), net, rest(net)));
  if (h.neural) lines.push(line('neural', 'Neural Engine', hw.bytesText(h.neural), [tr('of its memory')], `${hw.bytesText(h.neural)} ${tr('of its memory')}`));
  // (A line with nothing going on, drawn quieter: zero CPU, GPU, energy, disk or network, no GPU memory.)
  for (const l of lines) if (MEASURE_KEYS.includes(l.key) && l.key !== 'threads') l.idle = !valueOf(l.key, p);
  return lines;
}

/** What each line of a process's hardware is, in words. */
const HARDWARE_ABOUT = {
  note: '',
  cpu: 'How busy it kept the CPU over the last second: 100% is one core fully busy, so it can pass 100%. Performance and efficiency cores are the two kinds of core of Apple silicon. So far: its CPU time since it started.',
  threads: 'Running: on a core at that instant. Wakeups: times per second something (a timer, an event) woke the CPU for it; many keep the CPU from resting. IPC: instructions done per CPU cycle, higher is more work for the same time.',
  gpu: "The share of the GPU's time spent on its work over the last second. So far: its GPU time since it started.",
  vram: 'Memory it holds for the GPU: textures, buffers, surfaces. On Apple silicon it is the same RAM, already counted in its footprint.',
  energy: 'The power its CPU work drew over the last second, as macOS estimates it; the GPU and the screen are not in it. So far: joules since it started.',
  disk: 'Real storage work: bytes read from and written to the disk, per second and since it started. Reads the cache answered are not in it.',
  network: 'Bytes received and sent on its sockets that are open now, per second and in all; closed sockets are no longer counted.',
  neural: "Memory it holds on the Neural Engine, Apple silicon's machine-learning unit.",
};

/** What the columns of a process's categories are, in words (the window shows them, the terminal too). */
const CATEGORY_ABOUT = [
  ['dirty', 'pages it wrote: only it holds them, so they are its footprint (with the compressed and swapped ones). The number that matters.'],
  ['clean', 'pages read from a file (code, mapped files) and left as they were: the system can drop them and read them again, so they cost nothing.'],
  ['reclaimable', 'pages it marked purgeable: the system may take them back when memory runs short.'],
  ['regions', 'how many separate memory ranges of that kind it has mapped: a count, not a size.'],
];

function heapsView(s) {
  const a = s.a;
  if (!a || !a.sample) return { isolates: [], hint: tr(HEAPS_HINT), lines: [] };
  const roleOfPid = new Map(a.sample.processes.map((x) => [x.pid, x.role]));
  const text = scalpel.renderHeaps(a.name, { heaps: a.sample.heaps }, roleOfPid);
  return { isolates: heapIsolates(a.sample.heaps, roleOfPid), hint: a.sample.heaps.length ? null : tr(HEAPS_HINT), lines: text ? text.split('\n') : [], sel: here(s).sel };
}

// ---- FrogLight's windows: how they draw (FROGLIGHT_STATS, native/froglight/src/window_stats.rs) ----

/** A frame's stages, in the order FrogLight does them, and what each one is. */
const STAGES = [
  { key: 'input', about: "the window's input: its events given to the page's scripts and to the view" },
  { key: 'steps', about: 'the scripted steps' },
  { key: 'scripts', about: "the scripts' frame: their timers and tasks, and the page compiled again for what they changed" },
  { key: 'view', about: "the view's frame: restyled, laid out, its draw list made" },
  { key: 'draw', about: 'drawing it' },
  { key: 'present', about: 'presenting it' },
];
const FRAME_ABOUT = [
  ['drawn, not drawn', 'frames presented, and frames laid out but not drawn (the picture on screen had not changed, or the window was hidden)'],
  ['work', "a frame's time from its input to its present: every stage, not the wait before it"],
  ['gap', 'the time between two presents: what the eye sees (500 ms is two frames a second)'],
  ['over 16.7 ms', 'frames that worked longer than a 60 Hz frame lasts: one missed at 60 Hz (over 33.3 ms, at 30 Hz too)'],
  ['at s', 'when the frame was done, in seconds since the window started'],
  ['events', 'the input events the frame handled'],
];
/** A window file older than this when sampled (three files missed): the window has stopped writing it. */
const STALE = 6000;
const isNum = (v) => typeof v === 'number' && Number.isFinite(v);
/** Milliseconds said to the precision they deserve. */
const msText = (v) => (!isNum(v) ? '–' : v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v.toFixed(2));
const FRAMES_HINT = 'No FrogLight window says how it draws: a FrogLight window writes <pid>-window.json every two seconds when it is started with FROGLIGHT_STATS=<folder> (unbound-electron gives it the folder of UNBOUND_ELECTRON_HEAP_STATS, which scalpel --case sets).';

/** What a window's last interval adds to the history: its frames a second, its p99 work, the frames over 16.7 ms. */
function intervalPoint(w) {
  const i = w.interval;
  if (!i || !(i.seconds > 0)) return { fps: null, p99: null, over: null };
  return { fps: isNum(i.presented) ? i.presented / i.seconds : null, p99: i.work_ms && i.work_ms.count ? i.work_ms.p99 : null, over: isNum(i.over_16_7) ? i.over_16_7 : null };
}

/** A series as a small graph from 0 (sparkOf's shape), `floor` its least top, `say` its values with their unit. */
function seriesSpark(series, floor, say) {
  const known = series.filter(isNum);
  if (known.length < 2) return null;
  const top = Math.max(floor, ...known);
  return { heights: series.map((v) => (isNum(v) ? clamp(v / top, 0, 1) : null)), low: say(0), high: say(top), last: say(known[known.length - 1]) };
}

/** A frame (of `slowest`) as a row: its number, when, its work, whether it missed a 60 or a 30 Hz frame, its stages. */
function frameRow(f) {
  const work = isNum(f.work) ? f.work : STAGES.reduce((sum, st) => sum + (isNum(f[st.key]) ? f[st.key] : 0), 0);
  return {
    frame: isNum(f.frame) ? f.frame : null,
    at: isNum(f.at_s) ? f.at_s : null,
    work,
    events: isNum(f.events) ? f.events : null,
    drawn: f.drawn !== false,
    missed: work > 1000 / 30 ? 30 : work > 1000 / 60 ? 60 : 0,
    stages: STAGES.filter((st) => isNum(f[st.key])).map((st) => ({ key: st.key, ms: f[st.key], share: work > 0 ? f[st.key] / work : 0 })),
  };
}

const percentilesOf = (p) => (p && isNum(p.count) && p.count > 0 ? { count: p.count, p50: p.p50, p90: p.p90, p99: p.p99, max: p.max } : null);

/**
 * One FrogLight window as the Frames view shows it, from its file (`w`), its process in the sample (`p`, for its role
 * and the footprint scalpel read), when the sample was taken and the slot's history. Every part of the file after
 * `frames` may be missing (an older FrogLight, an older JS bridge): what is not there is null, or an empty list.
 */
function windowOf(w, p, sampledAt, history = sampleHistory.empty(), froglight = null) {
  const i = w.interval || null;
  const stagesMs = i && i.stages_ms ? i.stages_ms : null;
  const stageTotal = stagesMs ? STAGES.reduce((sum, st) => sum + (isNum(stagesMs[st.key]) ? stagesMs[st.key] : 0), 0) : 0;
  const worlds = w.js && Array.isArray(w.js.worlds) ? w.js.worlds.filter((x) => x && x.heap) : [];
  const used = worlds.reduce((sum, x) => sum + (x.heap.used || 0), 0);
  const footprint = p ? p.footprint : w.process && isNum(w.process.footprint) ? w.process.footprint : null;
  const age = isNum(w.at) && isNum(sampledAt) ? Math.max(0, sampledAt - w.at) : null;
  const g = w.gpu || null;
  const points = sampleHistory.points(history).map((h) => (h.frames && h.frames[w.pid]) || null);
  return {
    pid: w.pid,
    who: `${p ? p.role : tr('window')} ${w.pid}`,
    label: p ? labelOf(p, froglight) : 'froglight',
    size: w.window && isNum(w.window.width) ? `${w.window.width} × ${w.window.height}${isNum(w.window.scale) && w.window.scale !== 1 ? ` @${w.window.scale}x` : ''}` : null,
    up: isNum(w.at) && isNum(w.started) ? Math.max(0, (w.at - w.started) / 1000) : null,
    age: age === null ? null : age / 1000,
    stale: age !== null && age > STALE,
    presented: isNum(w.frames.presented) ? w.frames.presented : null,
    skipped: isNum(w.frames.skipped) ? w.frames.skipped : null,
    interval: i
      ? {
          seconds: isNum(i.seconds) ? i.seconds : null,
          presented: isNum(i.presented) ? i.presented : null,
          skipped: isNum(i.skipped) ? i.skipped : null,
          fps: i.seconds > 0 && isNum(i.presented) ? i.presented / i.seconds : null,
          over60: isNum(i.over_16_7) ? i.over_16_7 : null,
          over30: isNum(i.over_33) ? i.over_33 : null,
          work: percentilesOf(i.work_ms),
          gap: percentilesOf(i.gap_ms),
          // (Each stage's share of the interval's work, and how much of the interval the window worked at all.)
          stages: stagesMs ? STAGES.filter((st) => isNum(stagesMs[st.key])).map((st) => ({ key: st.key, about: tr(st.about), ms: stagesMs[st.key], share: stageTotal > 0 ? stagesMs[st.key] / stageTotal : 0 })) : [],
          worked: stagesMs && i.seconds > 0 ? stageTotal / (i.seconds * 1000) : null,
          slowest: Array.isArray(i.slowest) ? i.slowest.map(frameRow) : [],
        }
      : null,
    slowest: Array.isArray(w.slowest) ? w.slowest.map(frameRow) : [],
    gpu: g
      ? {
          layerTargets: isNum(g.layer_targets) ? g.layer_targets : null,
          layerMB: isNum(g.layer_target_bytes) ? MB(g.layer_target_bytes) : null,
          images: isNum(g.images) ? g.images : null,
          imageMB: isNum(g.image_bytes) ? MB(g.image_bytes) : null,
          glyphFaces: isNum(g.glyph_faces) ? g.glyph_faces : null,
          glyphs: isNum(g.glyphs) ? g.glyphs : null,
        }
      : null,
    js: worlds.length
      ? {
          engine: (w.js && w.js.engine) || null,
          used: MB(used),
          total: MB(worlds.reduce((sum, x) => sum + (x.heap.total || 0), 0)),
          worlds: worlds.map((x) => ({
            name: x.label ? `${x.world} · ${x.label}` : String(x.world || 'world'),
            used: MB(x.heap.used || 0),
            total: MB(x.heap.total || 0),
            external: isNum(x.heap.external) ? MB(x.heap.external) : null,
            code: x.code ? MB((x.code.code || 0) + (x.code.bytecode || 0)) : null,
            share: used > 0 ? (x.heap.used || 0) / used : 0,
          })),
        }
      : null,
    footprint: footprint === null ? null : MB(footprint),
    resident: w.process && isNum(w.process.resident) ? MB(w.process.resident) : null,
    // (What of its footprint is the JS heaps, and its layers and images on the GPU: beside each other.)
    jsShare: footprint && used ? used / footprint : null,
    trend: {
      fps: seriesSpark(points.map((x) => (x ? x.fps : null)), 1, (v) => tr('{n} frames/s', { n: v.toFixed(1) })),
      p99: seriesSpark(points.map((x) => (x ? x.p99 : null)), 1000 / 60, (v) => `${msText(v)} ms`),
      span: spanText(history),
    },
  };
}

/** The windows of a slot's sample, as windowOf gives them. */
function windowsOf(slot) {
  if (!slot || !slot.sample || !slot.sample.windows) return [];
  return slot.sample.windows.map((w) => windowOf(w, slot.sample.processes.find((p) => p.pid === w.pid), slot.at, slot.history || sampleHistory.empty(), frogLightAs(slot)));
}

/** The rows the Frames view's selection moves through: each window's slowest frames, the interval's then all of them. */
const frameRows = (windows) => windows.reduce((n, w) => n + (w.interval ? w.interval.slowest.length : 0) + w.slowest.length, 0);

/** Whether a tree has Frames to show: FrogLight windows that write them, or a FrogLight tree (that could). */
const framesOffered = (slot) => Boolean(slot && slot.sample && (slot.sample.windows || slot.kind === 'froglight' || slot.kind === 'unbound-electron'));

/** A window in a few numbers, for the tree's summary: how fast it drew over its last interval, its JS beside its footprint. */
function windowBrief(w) {
  const i = w.interval;
  return {
    pid: w.pid,
    who: w.who,
    label: w.label,
    size: w.size,
    stale: w.stale,
    age: w.age,
    fps: i ? i.fps : null,
    over60: i ? i.over60 : null,
    over30: i ? i.over30 : null,
    p50: i && i.work ? i.work.p50 : null,
    p99: i && i.work ? i.work.p99 : null,
    worst: w.slowest.length ? w.slowest[0].work : null,
    js: w.js ? w.js.used : null,
    footprint: w.footprint,
    spark: w.trend.fps,
  };
}

function framesView(s) {
  const windows = windowsOf(s.a);
  return { windows, hint: windows.length ? null : tr(FRAMES_HINT), sel: here(s).sel, explain: s.explain, about: FRAME_ABOUT.map(([key, about]) => ({ key, name: tr(key), about: tr(about) })), stages: STAGES.map((st) => ({ key: st.key, about: tr(st.about) })) };
}

/** An unbound run as the comparison shows it: its state, the end of its output, the warning. */
function unboundStatus(s) {
  const u = s.unbound;
  if (!u) return null;
  const state = { starting: () => tr('starting…'), running: () => tr('running, pid {pid}', { pid: u.pid }), ended: () => (u.exit && u.exit.signal ? tr('ended ({signal})', { signal: u.exit.signal }) : tr('ended, code {code}', { code: u.exit ? u.exit.code : '?' })), failed: () => tr('did not start') }[u.phase]();
  // (Its last LOG_SHOWN lines, the first numbered `from`; `lines` it keeps, `written` since it started; the lines picked.)
  const first = u.dropped || 0;
  const shown = Math.max(0, u.log.length - LOG_SHOWN);
  const pick = keptPick(u.pick, first, first + u.log.length - 1);
  return {
    app: u.app,
    phase: u.phase,
    state,
    pid: u.pid,
    dir: u.dir,
    error: u.error,
    log: u.log.slice(shown),
    from: first + shown,
    lines: u.log.length,
    written: first + u.log.length,
    pick: pick ? { from: pick.from, to: pick.to } : null,
    picked: pick ? pick.to - pick.from + 1 : 0,
    warning: tr(UNBOUND.warning),
    settings: u.settings || '',
    // (Which run: the window's log box, kept from one view to the next, is drawn anew for another.)
    run: u.id,
    // (What copying said while it is still the message: drawn in the log's head, not above the page.)
    note: u.note && s.message === u.note ? u.note : null,
  };
}

/** What the comparison waits for, said. */
function waitingFor(s) {
  const { a, b, unbound: u } = s;
  if (!a || !a.sample) return tr('sampling {name}…', { name: a ? a.name : '…' });
  if (u && (u.phase === 'failed' || ((u.phase === 'ended' || (b && b.gone)) && !(b && b.sample)))) return u.phase === 'failed' ? tr('{app} on unbound-electron did not start: its log says why', { app: u.app }) : tr('{app} on unbound-electron ended before it was sampled: its log says why', { app: u.app });
  if (u && !b) return tr('unpacking {app} and starting it on unbound-electron…', { app: u.app });
  return tr('sampling {name}…', { name: b ? b.name : '…' });
}

function compareView(s) {
  const { a, b } = s;
  const unbound = unboundStatus(s);
  if (!a || !b || !a.sample || !b.sample) return { names: [a ? a.name : '', b ? b.name : unbound ? `${unbound.app} · unbound-electron` : ''], loading: true, waiting: waitingFor(s), unbound };
  const ra = scalpel.summarize([a.sample], s.top);
  const rb = scalpel.summarize([b.sample], s.top);
  const row = (label, x, y, key = null) => ({ key, label, a: x, b: y, delta: y - x, pct: x >= 0.5 ? ((y - x) / x) * 100 : null });
  const rows = scalpel.GROUPS.filter((g) => ra.groups[g.key] >= 0.5 || rb.groups[g.key] >= 0.5).map((g) => row(tr(g.label), ra.groups[g.key], rb.groups[g.key], g.key));
  const roles = [...new Set([...Object.keys(ra.roles), ...Object.keys(rb.roles)])]
    .map((role) => row(role, ra.roles[role] ? ra.roles[role].footprint : 0, rb.roles[role] ? rb.roles[role].footprint : 0))
    .sort((x, y) => Math.max(y.a, y.b) - Math.max(x.a, x.b));
  // (Every category either holds half a MB of, summed over its processes, the biggest first.)
  const categoriesOf = (sample) => {
    const out = new Map();
    for (const p of sample.processes) for (const c of p.categories) if (c.dirty > 0) out.set(c.category, (out.get(c.category) || 0) + c.dirty);
    return out;
  };
  const [ca, cb] = [categoriesOf(a.sample), categoriesOf(b.sample)];
  const categories = [...new Set([...ca.keys(), ...cb.keys()])]
    .map((c) => ({ ...row(scalpel.nameOf(c), MB(ca.get(c) || 0), MB(cb.get(c) || 0), scalpel.groupOf(c)), group: GROUP_LABEL[scalpel.groupOf(c)] ? groupText(scalpel.groupOf(c)) : '' }))
    .filter((r) => r.a >= 0.5 || r.b >= 0.5)
    .sort((x, y) => Math.max(y.a, y.b) - Math.max(x.a, x.b));
  const hardware = hw.MEASURES.filter((m) => m.key !== 'memory').map((m) => {
    const [x, y] = [totalOf(a.sample, m.key), totalOf(b.sample, m.key)];
    const [mx, my] = [measuredIn(a.sample, m.key), measuredIn(b.sample, m.key)];
    return { key: m.key, label: tr(m.label), about: tr(m.about), a: mx ? x : null, b: my ? y : null, aText: mx ? withUnit(m.key, x) : '–', bText: my ? withUnit(m.key, y) : '–', ratio: mx && my && x > 0 ? y / x : null };
  });
  const width = Math.max(14, a.name.length, b.name.length) + 2;
  const hardwareLines = [tr('beyond memory, at the last samples (ratio: the second over the first):'), `  ${''.padEnd(12)} ${a.name.padStart(width)} ${b.name.padStart(width)} ${tr('ratio').padStart(8)}`, ...hardware.map((h) => `  ${h.label.padEnd(12)} ${h.aText.padStart(width)} ${h.bText.padStart(width)} ${(h.ratio === null ? '' : `${h.ratio.toFixed(2)}×`).padStart(8)}`)];
  const signed = (v) => (Math.abs(v) < 0.05 ? '0.0' : `${v > 0 ? '+' : '−'}${Math.abs(v).toFixed(1)}`);
  const categoryLines = [
    tr('the categories side by side (MB; the difference is the second less the first):'),
    `  ${''.padEnd(36)} ${a.name.padStart(width)} ${b.name.padStart(width)}  ${tr('difference')}`,
    ...categories.map((r) => `  ${fit(r.label, 36)} ${mb1(r.a).padStart(width)} ${mb1(r.b).padStart(width)}  ${signed(r.delta)}${r.pct === null ? '' : ` (${r.pct >= 0 ? '+' : '−'}${Math.abs(r.pct).toFixed(0)}%)`}`),
  ];
  return {
    names: [a.name, b.name],
    processes: [ra.processes, rb.processes],
    rows,
    roles,
    total: row(tr('total'), ra.footprint, rb.footprint),
    categories,
    hardware,
    unbound,
    lines: [...scalpel.renderCase(a.name, ra).split('\n'), '', ...scalpel.renderCase(b.name, rb).split('\n'), '', ...scalpel.renderSideBySide({ [a.name]: ra, [b.name]: rb }).split('\n'), '', ...categoryLines, '', ...hardwareLines],
  };
}

/** The confirmation of an unbound run: the warning, what it does, its limits, whether it can start. */
function unboundView(s) {
  const { target: t, probe, problem } = here(s);
  let code = tr('Its code is read from {path}…', { path: shortPath(t.bundle) });
  if (probe && probe.kind === 'asar') code = tr('Its code, Contents/Resources/app.asar ({files} files, {mb} MB), is unpacked to a scratch folder and started on unbound-electron, as a packaged app.', { files: probe.files, mb: MB(probe.bytes).toFixed(1) });
  else if (probe) code = tr('Its code, the folder Contents/Resources/app, is started on unbound-electron from there, as a packaged app.');
  return {
    app: t.app,
    pid: t.pid,
    bundle: t.bundle,
    title: tr(UNBOUND.title),
    warning: tr(UNBOUND.warning),
    steps: [
      code,
      t.vscode
        ? tr("It runs as a portable VS Code in a scratch folder: its own user data, extensions and shared data, no extension installed, no updates, no telemetry; {app}'s own data and ~/.vscode are neither read nor changed.", { app: t.app })
        : tr("It gets a scratch home folder: it starts signed out, with a profile of its own; {app}'s own data is neither read nor changed.", { app: t.app }),
      tr('{app} keeps running as it is; both trees are sampled side by side, every {n} s. The comparison is rough: one is in use, the other on its first screen.', { app: t.app, n: s.every }),
      tr('Leaving the comparison stops the run and deletes its scratch folder.'),
    ],
    limits: UNBOUND.limits.map((l) => tr(l)),
    reading: !probe && !problem,
    ready: Boolean(probe && !probe.problem),
    problem: problem || (probe && probe.problem) || null,
    settings: settingsView(s),
  };
}

/** The run's settings as the confirmation shows them: by group, each with its options, what it passes, the typed ones. */
function settingsView(s) {
  const screen = here(s);
  const settings = settingsFor(s, screen.target.bundle);
  const run = runSettings.runOf(runSettingsOf(s, screen.target.bundle));
  const sel = screen.sel || 0;
  const rows = runSettings.SETTINGS.map((x, index) => {
    const value = runSettings.valueOf(settings, x.id);
    return {
      index,
      id: x.id,
      group: x.group,
      label: tr(x.label),
      about: tr(x.about),
      flag: x.flag || null,
      variable: x.variable || null,
      value,
      changed: value !== 'default',
      options: x.options.map((o) => ({ value: o.value, label: o.name || tr(o.label), on: o.value === value })),
      selected: sel === index,
    };
  });
  // (The typed ones after: the user agent (--user-agent's, when given, shown and not typed), the more arguments.)
  const typing = screen.typing !== null && screen.typing !== undefined;
  const texts = runSettings.TEXTS.map((x, k) => {
    const index = rows.length + k;
    const option = fromOption(s, x.id);
    return {
      index,
      id: x.id,
      group: x.group,
      label: tr(x.label),
      about: option ? `${tr(x.about)} ${tr('Given by --user-agent, for every run until scalpel quits.')}` : tr(x.about),
      variable: x.variable,
      text: option ? s.userAgent : settings[x.id],
      placeholder: x.placeholder ? tr(x.placeholder) : null,
      fromOption: option,
      typing: typing && sel === index,
      selected: sel === index,
      problem: x.id === runSettings.EXTRA.id && run.problem ? tr(run.problem) : null,
    };
  });
  return {
    groups: runSettings.GROUPS.map((g) => ({ id: g.id, title: tr(g.title), about: tr(g.about), rows: rows.filter((r) => r.group === g.id) })),
    texts,
    userAgent: texts.find((x) => x.id === runSettings.USER_AGENT.id),
    extra: texts.find((x) => x.id === runSettings.EXTRA.id),
    about: sel < rows.length ? rows[sel].about : texts[sel - rows.length].about,
    passes: run.problem ? '' : runSettings.describe(run),
    changed: Object.keys(settings.values).length + texts.filter((x) => x.text.trim()).length,
  };
}

/** What is on screen, as plain data (the window's page draws it; renderText writes it for a terminal). */
function view(s) {
  return i18n.within(s.lang, () => viewIn(s));
}

function viewIn(s) {
  const screen = here(s);
  const v = {
    screen: screen.name,
    lang: i18n.langOf(s.lang),
    crumbs: crumbs(s),
    status: {
      busy: s.busy > 0,
      at: s.a && s.a.at ? clock(s.a.at) : null,
      auto: s.auto,
      every: s.every,
      mark: s.mark ? clock(s.mark.at) : null,
      gone: Boolean(s.a && s.a.gone && screen.name !== 'trees'),
    },
    message: s.message,
    keys: keysOf(s),
    tint: tintsOf(s),
  };
  if (screen.name === 'trees') v.trees = treesView(s);
  else if (screen.name === 'pick') v.pick = pickView(s);
  else if (screen.name === 'tree') v.tree = treeView(s);
  else if (screen.name === 'process') v.process = processView(s);
  else if (screen.name === 'heaps') v.heaps = heapsView(s);
  else if (screen.name === 'frames') v.frames = framesView(s);
  else if (screen.name === 'compare') v.compare = compareView(s);
  else if (screen.name === 'split') v.split = splitView(s);
  else if (screen.name === 'unbound') v.unbound = unboundView(s);
  else if (screen.name === 'report') return reportScreen(s, v);
  else if (screen.name === 'tracy') return tracyScreen(s, v);
  return v;
}

/**
 * The colour a tree is drawn in, as the window names it (its --k-* colours): what it runs on, an app on
 * unbound-electron in unbound-electron's.
 */
const tintOf = (x) => (!x ? null : x.kind === 'unbound-electron' || (x.kind === 'froglight' && x.native === false && !x.self) ? 'unbound' : x.kind);

/**
 * Where one is, as a colour or two the window's glow takes: the trees' accent; a tree's own colour on its screens;
 * a comparison's two, a to b (an unbound run's while it starts); the warning's while an unbound run is offered.
 */
function tintsOf(s) {
  switch (here(s).name) {
    case 'trees':
    case 'pick':
      return ['accent'];
    case 'unbound':
      return ['warn'];
    case 'compare':
    case 'split':
      return [tintOf(s.a) || 'accent', tintOf(s.b) || (s.unbound ? 'unbound' : 'accent')];
    default:
      return [tintOf(s.a) || 'accent'];
  }
}

/** The split's two trees, each as the tree screen draws it, the one in focus said. */
function splitView(s) {
  const screen = here(s);
  const pane = (slot) => ({ slot, focused: screen.focus === slot, tint: tintOf(s[slot]) || 'accent', tree: treeView(paneState(s, slot)) });
  return { focus: screen.focus, panes: [pane('a'), pane('b')] };
}

// ---- the terminal ----

const LABEL = 46;
const BAR = 20;
const KIND = 28;
const EIGHTHS = ['', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];

/** A bar `width` characters long at its fullest, in eighths of a character. */
function bar(share, width = BAR) {
  const eighths = Math.round(clamp(share, 0, 1) * width * 8);
  return `${'█'.repeat(Math.floor(eighths / 8))}${EIGHTHS[eighths % 8]}`.padEnd(width);
}
const BLOCKS = '▁▂▃▄▅▆▇█';
const TREND = 16;

/** A small graph in a terminal's characters, its last `width` values; a value not measured is a space. */
function sparkText(spark, width = TREND) {
  if (!spark) return ''.padEnd(width);
  return spark.heights
    .slice(-width)
    .map((h) => (h === null ? ' ' : BLOCKS[Math.round(h * (BLOCKS.length - 1))]))
    .join('')
    .padStart(width);
}

/** The tree's total over its last samples, a line: the graph, how far back, between what. */
function trendLine(trend, cols) {
  if (!trend) return [];
  if (!trend.spark) return [`  ${tr('how it went')}${colon()}${trend.hint}`];
  const width = clamp((cols || 120) - 60, 12, HISTORY);
  return [`  ${tr('how it went')}, ${trend.span}${colon()}${sparkText(trend.spark, width).trimStart()}  ${tr('now {value} · drawn from {low} to {high}', { value: trend.spark.last, low: trend.spark.low, high: trend.spark.high })}`];
}

const fit = (text, width) => (text.length > width ? `${text.slice(0, width - 1)}…` : text.padEnd(width));
const pct = (share) => `${(share * 100).toFixed(1)}%`;
const mb1 = (mb) => mb.toFixed(1);

function statusText(st, screen) {
  if (screen === 'trees') return '';
  const bits = [];
  if (st.busy) bits.push(tr('sampling…'));
  else if (st.at) bits.push(tr('sampled {at}', { at: st.at }));
  if (st.gone) bits.push(tr('GONE'));
  if (st.auto) bits.push(tr('auto {n} s', { n: st.every }));
  if (st.mark) bits.push(tr('mark {at}', { at: st.mark }));
  return bits.join(' · ');
}

/** Words to lines no wider than the width. */
function wrapWords(text, width) {
  const lines = [''];
  for (const word of String(text).split(/\s+/).filter(Boolean)) {
    const last = lines.length - 1;
    if (lines[last] && lines[last].length + 1 + word.length > width) lines.push(word);
    else lines[last] = lines[last] ? `${lines[last]} ${word}` : word;
  }
  return lines;
}

/** Parts joined by ' · ', a new line where the next one would pass the width. */
function wrapParts(parts, width) {
  const lines = [];
  for (const part of parts) {
    if (lines.length && lines[lines.length - 1].length + 3 + part.length <= width) lines[lines.length - 1] += ` · ${part}`;
    else lines.push(part);
  }
  return lines.map((l) => `  ${l}`);
}

function wrapKeys(keys, width) {
  const lines = [];
  let line = '';
  for (const [key, what] of keys) {
    const bit = `${key} ${what}`;
    if (line && line.length + 3 + bit.length > width) {
      lines.push(line);
      line = '';
    }
    line = line ? `${line}   ${bit}` : bit;
  }
  if (line) lines.push(line);
  return lines.map((l) => `  ${l}`);
}

const mark = (selected, text) => `${selected ? '› ' : '  '}${text}`;

function treesBody(t) {
  const body = [];
  let selected = -1;
  if (t.forCompare !== null) body.push(tr('compare {name} with:', { name: t.forCompare }), '');
  const cpu = (text) => (t.cpu ? ` ${text.padStart(6)}` : '');
  // (Its memory: without the GPU's, then with it in parentheses; the RSS, marked so, until the first read.)
  const memory = (item) => (item.ram !== null && item.ram !== undefined ? `${mb1(item.ram)} (${mb1(item.total)})` : `${mb1(item.rss)} RSS`);
  const MEM = Math.max(15, ...t.items.map((item) => memory(item).length));
  body.push(`     ${tr('kind').padEnd(KIND)} ${'pid'.padStart(6)} ${tr('procs').padStart(5)} ${'MB'.padStart(MEM)}${cpu('CPU %')}   ${tr('what')}`);
  for (const item of t.items) {
    if (item.selected) selected = body.length;
    const tags = item.tags.length ? `[${item.tags.map((x) => tr(x)).join(', ')}]` : '';
    // (An app's name says what it is, and Scalpel's; unbound-electron's or FrogLight's would only say the kind again.)
    const name = item.name.replace(new RegExp(` ${item.pid}$`), '');
    const what = [tags, [item.kind === 'electron' || item.kind === 'chromium' || item.self ? name : '', item.label].filter(Boolean).join(' · ')].filter(Boolean).join(' ');
    body.push(mark(item.selected, `${String(item.n <= 9 ? item.n : ' ').padStart(2)} ${item.kindLabel.padEnd(KIND)} ${String(item.pid).padStart(6)} ${String(item.processes).padStart(5)} ${memory(item).padStart(MEM)}${cpu(item.cpu === null ? '–' : item.cpu.toFixed(1))}   ${what}${item.unbound ? `   (${tr('x: unbound')})` : ''}`));
  }
  if (!t.items.length) body.push(`   ${t.listed ? tr('nothing running worth dissecting (unbound-electron, VS Code, FrogLight, Electron, Chromium): type a pid') : tr('listing…')}`);
  if (t.promptSelected) selected = body.length;
  body.push(mark(t.promptSelected, t.typing !== null ? ` … pid${colon()}${t.typing}▏` : ` … ${tr('type a pid')}`));
  body.push('', `   ${tr("MB: each tree's footprint without GPU memory; in parentheses, with it (the same RAM on a Mac).")}`, `   ${tr('Read every 10 s; RSS until the first read.')}`);
  if (t.cpu) body.push(`   ${tr("CPU %: ps's, a recent average over the tree's processes (100% is one core).")}`);
  return { body, selected };
}

function pickBody(p) {
  const body = [];
  let selected = -1;
  if (p.forCompare !== null) body.push(tr('processes to compare {name} with, picked from any tree or app:', { name: p.forCompare }), '');
  const count = p.filter ? tr('{n} of {total} processes match', { n: p.matching, total: p.total }) : tr('{n} processes', { n: p.total });
  body.push(`  ${tr('filter')}${colon()}${p.filter}${p.typing ? '▏' : ''}${p.filter || p.typing ? '   ' : ''}${p.listed ? count : tr('listing…')}   (${tr('/ types one: a name, a role, an app or a pid')})`);
  body.push(`  ${tr('picked')}${colon()}${p.picked.count ? `${p.picked.count}, ${mb1(p.picked.rss)} MB RSS${colon()}${p.picked.names.join(', ')}` : tr('none yet (space ticks one)')}`, '');
  body.push(`       ${'pid'.padStart(6)}  ${tr('program').padEnd(32)} ${tr('role').padEnd(18)} ${'RSS MB'.padStart(8)}`);
  let tree;
  for (const r of p.rows) {
    if (r.tree !== tree || (r.index === 0 && r.tree === null)) {
      tree = r.tree;
      body.push(`  ${tree || tr('other processes')}`);
    }
    if (r.selected) selected = body.length;
    body.push(mark(r.selected, `${r.ticked ? '[x]' : '[ ]'} ${String(r.pid).padStart(6)}  ${fit(r.program, 32)} ${fit(r.role, 18)} ${mb1(r.rss).padStart(8)}`));
  }
  if (p.listed && !p.rows.length) body.push(`   ${tr('nothing matches "{filter}"', { filter: p.filter })}`);
  if (p.more > 0) body.push(`   … ${tr('{n} more: narrow the filter to see them', { n: p.more })}`);
  return { body, selected };
}

const measureLabel = (key) => measureText(key);

function treeBody(t, cols) {
  if (t.loading) return { body: [`  ${tr('sampling {name}…', { name: t.name })}`], selected: -1 };
  const body = [];
  const memory = t.measure === 'memory';
  // (The measures, as tabs: the one the tree is sized by in brackets, each with the tree's total.)
  body.push(...wrapKeys(t.measures.map((m) => [m.selected ? `[${m.label}]` : m.label, m.whole ? `${m.text} (${m.whole})` : m.text]), (cols || 120) - 4));
  if (t.about) body.push(...wrapWords(t.about, (cols || 120) - 4).map((l) => `  ${l}`));
  body.push('');
  body.push(...trendLine(t.trend, cols), '');
  if (t.windows && t.windows.length) {
    for (const w of t.windows) body.push(...wrapParts([...windowBriefParts(w), tr('f for more')], (cols || 120) - 4));
    body.push('');
  }
  if (memory && t.tables) {
    body.push(...t.caseLines, '');
    body.push(...wrapKeys(t.groups.map((g) => [g.label, `${mb1(g.mb)} (${pct(g.share)})`]), (cols || 120) - 4), '');
    if (t.since) body.push(...t.since.lines, '');
  }
  if (!memory) {
    // (The machine, cut where its parts meet when the window is narrow.)
    if (t.machine) body.push(...wrapParts(t.machine.split(' · '), (cols || 120) - 4));
    if (!t.measured) body.push(`  ${measureLabel(t.measure)}${colon()}${tr('not measured in this sample (macOS only, and only for your own processes)')}`);
    body.push('');
  }
  const width = memory ? 9 : 11;
  const marked = t.rows.some((r) => r.deltaText !== null);
  // (The rows' graphs, where the width leaves room for them beside the label.)
  const trends = t.rows.some((r) => r.spark) && (cols || 120) >= 110;
  const label = Math.max(24, Math.min(LABEL, (cols || 120) - 2 - 1 - width - 7 - 2 - BAR - (marked ? 11 : 0) - (trends ? TREND + 2 : 0) - 1));
  const by = t.pivot === 'role' ? tr('by role') : memory ? tr('by group') : tr('by part');
  const trendHead = trends ? `  ${fit(tr('how it went'), TREND).trimEnd().padStart(TREND)}` : '';
  body.push(`  ${fit(`${by}${colon()}${tr('what')}`, label)} ${(memory ? 'MB' : t.unit).padStart(width)} ${tr('share').padStart(6)}  ${''.padEnd(BAR)}${trendHead}${marked ? `  Δ ${tr('mark')}`.padStart(memory ? 9 : 11) : ''}`);
  let selected = -1;
  for (const r of t.rows) {
    if (r.selected) selected = body.length;
    const twisty = r.leaf ? ' ' : r.open ? '▾' : '▸';
    const text = `${'  '.repeat(r.depth)}${twisty} ${r.shortcut && r.shortcut <= 9 ? `${r.shortcut} ` : ''}${r.label}${r.note ? `  ${r.note}` : ''}`;
    const delta = !marked ? '' : memory ? (r.isNew ? tr('new') : Math.abs(r.delta) < 0.05 ? '·' : `${r.delta > 0 ? '+' : '−'}${Math.abs(r.delta).toFixed(1)}`).padStart(9) : (r.deltaText || '').padStart(11);
    body.push(mark(r.selected, `${fit(text, label)} ${(memory ? mb1(r.mb) : r.text).padStart(width)} ${pct(r.share).padStart(6)}  ${bar(r.share)}${trends ? `  ${sparkText(r.spark)}` : ''}${delta}`));
  }
  if (t.gone) body.push('', `  ${tr('this tree is gone: its last sample is shown')}`);
  return { body, selected };
}

/** A text cut into lines of `width` at most, at spaces. */
function wrapText(text, width) {
  const out = [];
  let line = '';
  for (const word of String(text).split(/\s+/).filter(Boolean)) {
    if (line && line.length + 1 + word.length > width) {
      out.push(line);
      line = word;
    } else line = line ? `${line} ${word}` : word;
  }
  if (line) out.push(line);
  return out;
}

function unboundBody(u, cols) {
  const width = Math.max(40, Math.min(100, (cols || 100) - 8));
  const items = (list) => list.flatMap((text) => wrapText(text, width - 2).map((l, i) => `   ${i ? '  ' : '- '}${l}`));
  const body = [`  ${tr('{app} (pid {pid}) on unbound-electron', { app: u.app, pid: u.pid })}`, '', `  ! ${u.title}`, ...wrapText(u.warning, width).map((l) => `    ${l}`), '', `  ${tr('What it does')}${colon().trimEnd()}`, ...items(u.steps), '', `  ${tr('Its limits')}:`, ...items(u.limits), ''];
  const { body: settings, selected } = settingsLines(u.settings, width);
  const at = body.length;
  body.push(...settings, '');
  if (u.problem) body.push(`  ${tr('It cannot start: {problem}', { problem: u.problem })}`);
  else body.push(`  ${u.reading ? tr('reading the bundle…') : tr('⏎ starts it, q cancels.')}`);
  return { body, selected: at + selected };
}

/** The run's settings in a terminal: a line each, › on the selected, its value in brackets, what it passes after. */
function settingsLines(st, width) {
  const label = Math.max(...st.groups.flatMap((g) => g.rows.map((r) => r.label.length)), ...st.texts.map((x) => x.label.length)) + 2;
  const body = [`  ${tr('Its settings')}${colon().trimEnd()} ${st.changed ? tr('{n} changed', { n: st.changed }) : tr('as unbound-electron and FrogLight have them')}`];
  let selected = 0;
  const mark = (on) => (on ? '›' : ' ');
  for (const g of st.groups) {
    body.push(`   ${g.title}`);
    for (const r of g.rows) {
      if (r.selected) selected = body.length;
      const options = r.options.map((o) => (o.on ? `[${o.label}]` : o.label)).join(' ');
      body.push(`  ${mark(r.selected)} ${r.label.padEnd(label)}${options}${r.changed ? `   ${r.flag || r.variable}` : ''}`);
    }
  }
  for (const x of st.texts) {
    if (x.selected) selected = body.length;
    const empty = x.typing || x.text ? '' : x.placeholder ? `— ${x.placeholder}` : '—';
    body.push(`  ${mark(x.selected)} ${x.label.padEnd(label)}${x.text}${x.typing ? '▏' : empty}${x.fromOption ? '   --user-agent' : ''}`);
    if (x.problem) body.push(`    ${' '.repeat(label)}${x.problem}`);
  }
  body.push(...wrapText(st.about, width - 4).map((l) => `      ${l}`));
  if (st.passes) body.push(...wrapText(`${tr('passes')}${colon()}${st.passes}`, width - 4).map((l) => `    ${l}`));
  return { body, selected };
}

/** An unbound run's lines above its comparison: its state, the reminder, the end of its output. */
function runLines(u, cols) {
  const width = (cols || 120) - 6;
  return [
    `  ${tr('{app} on unbound-electron, experimental: {state}', { app: u.app, state: u.state })}${u.error ? `${colon()}${u.error}` : ''}`,
    ...wrapText(u.warning, width).map((l) => `    ${l}`),
    ...(u.settings ? wrapText(`${tr('its settings')}${colon()}${u.settings}`, width).map((l) => `    ${l}`) : []),
    ...(u.log.length ? [`  ${tr('its output, the last lines:')}`, ...u.log.slice(-6).map((l) => `  │ ${l}`)] : []),
    '',
  ];
}

function processBody(p, cols) {
  if (p.gone) return { body: [`  ${tr('pid {pid} is not in the last sample any more', { pid: p.pid })}`], selected: -1 };
  const width = (cols || 120) - 4;
  // (A line and the words saying what it is under it, indented to its text.)
  const explained = (label, text, about, pad) => {
    const words = about ? wrapWords(about, width - pad - 3) : [];
    // (No text: the words start on the label's line.)
    const lines = text ? [text, ...words] : words;
    return lines.map((l, i) => `    ${(i ? '' : label).padEnd(pad)} ${l}`);
  };
  const body = [`${p.pid} ${p.label} (${p.role})${colon()}${tr('{mb} MB footprint, {n} categories', { mb: mb1(p.footprint), n: p.rows.length })}`, `  ${p.groups.map((g) => `${g.label} ${mb1(g.mb)}`).join(' · ')}`, ''];
  if (p.trend && p.trend.spark) body.push(`  ${tr('its footprint')}, ${p.trend.span}${colon()}${sparkText(p.trend.spark, clamp(width - 60, 12, HISTORY)).trimStart()}  ${tr('drawn from {low} to {high}', { low: p.trend.spark.low, high: p.trend.spark.high })}`, '');
  // (A line's graph after its text, when it has one.)
  const withSpark = (h) => (h.spark ? `${h.text}  ${sparkText(h.spark, 12).trimStart()}` : h.text);
  // (The words saying what each line and column is, on asking: ? shows them.)
  const about = (text) => (p.explain ? text : '');
  if (p.hardware && p.hardware.length) body.push(`  ${tr('beyond memory, over the last second:')}`, ...p.hardware.flatMap((h) => explained(h.label, withSpark(h), about(h.about), 14)), '');
  const categories = tr('its categories: the kinds of memory macOS tags, in MB but regions');
  if (p.explain) body.push(`  ${categories}`, ...p.columns.flatMap((c) => explained(c.name || c.key, '', c.about, 13)), '');
  else body.push(`  ${categories} (${tr('? says what each line and column means')})`, '');
  // (Each number's column as wide as its heading in the language, at least as wide as its numbers.)
  const [dirty, share, clean, reclaim, regions] = ['dirty MB', 'share', 'clean MB', 'reclaim', 'regions'].map((h) => tr(h));
  const w = { name: clamp(Math.max(tr('category').length, ...p.rows.map((r) => r.name.length)), 20, 40), group: clamp(Math.max(tr('group').length, ...p.rows.map((r) => r.groupLabel.length)), 12, 16), dirty: Math.max(8, dirty.length), share: Math.max(6, share.length), clean: Math.max(8, clean.length), reclaim: Math.max(8, reclaim.length), regions: Math.max(7, regions.length) };
  body.push(`  ${fit(tr('category'), w.name)} ${fit(tr('group'), w.group)} ${dirty.padStart(w.dirty)} ${share.padStart(w.share)} ${clean.padStart(w.clean)} ${reclaim.padStart(w.reclaim)} ${regions.padStart(w.regions)}${p.marked ? `  Δ ${tr('mark')}`.padStart(9) : ''}`);
  let selected = -1;
  for (const r of p.rows) {
    if (r.selected) selected = body.length;
    const delta = p.marked ? (Math.abs(r.delta) < 0.05 ? '·' : `${r.delta > 0 ? '+' : '−'}${Math.abs(r.delta).toFixed(1)}`).padStart(9) : '';
    body.push(mark(r.selected, `${fit(r.name, w.name)} ${fit(r.groupLabel, w.group)} ${mb1(r.dirty).padStart(w.dirty)} ${pct(r.share).padStart(w.share)} ${mb1(r.clean).padStart(w.clean)} ${mb1(r.reclaimable).padStart(w.reclaim)} ${String(r.regions).padStart(w.regions)}${delta}`));
  }
  if (p.heaps.length) {
    body.push('', tr('its V8 heaps, in memory (live), MB:'));
    for (const h of p.heaps) body.push(`  ${fit(h.name, 30)} ${mb1(h.physical).padStart(7)} (${mb1(h.used)})${colon()}${h.spaces.map((sp) => `${sp.name} ${mb1(sp.physical)}`).join(' · ')}`);
  }
  return { body, selected };
}

/** A window in a line, for the tree: who, how fast it drew, its slowest work, its JS beside its footprint. */
function windowBriefParts(w) {
  const parts = [tr('frames of {who}', { who: w.label === 'froglight' ? w.who : `${w.who} ${w.label}` })];
  if (w.fps !== null) parts.push(tr('{n} frames/s', { n: w.fps.toFixed(1) }));
  if (w.over60 !== null) parts.push(tr('{n} over 16.7 ms', { n: w.over60 }));
  if (w.p99 !== null) parts.push(tr('work p50 {p50}, p99 {p99} ms', { p50: msText(w.p50), p99: msText(w.p99) }));
  if (w.worst !== null) parts.push(tr('slowest {ms} ms', { ms: msText(w.worst) }));
  if (w.js !== null) parts.push(w.footprint !== null ? tr('JS {mb} MB of {of}', { mb: mb1(w.js), of: mb1(w.footprint) }) : `JS ${mb1(w.js)} MB`);
  if (w.stale) parts.push(tr('its file {ago} old', { ago: agoText(w.age) }));
  return parts;
}

/** How long ago, said: '2.0 s', '1 min 4 s'. */
function agoText(seconds) {
  if (!isNum(seconds)) return '–';
  if (seconds < 60) return `${seconds.toFixed(seconds < 10 ? 1 : 0)} s`;
  const m = Math.floor(seconds / 60);
  return `${m} min${Math.round(seconds % 60) ? ` ${Math.round(seconds % 60)} s` : ''}`;
}

/** A window's headline: who, its size, how long it has run, how old its file was. */
function windowHead(w) {
  return [w.label === 'froglight' ? w.who : `${w.who} ${w.label}`, w.size, w.up !== null ? tr('up {ago}', { ago: agoText(w.up) }) : null, w.stale ? tr('its file is {ago} old: the window no longer writes it', { ago: agoText(w.age) }) : null].filter(Boolean).join(' · ');
}

/** The percentiles of a list of times in a line: 'p50 0.52  p90 1.78  p99 14.5  max 14.5'. */
const percentilesText = (p) => ['p50', 'p90', 'p99', 'max'].map((k) => `${k} ${msText(p[k]).padStart(6)}`).join('  ');

const STAGE_KEYS = STAGES.map((st) => st.key);
/** A frame's row in the text: its number, when, its work, each stage, its events, what it missed. */
function frameText(f) {
  const ms = Object.fromEntries(f.stages.map((st) => [st.key, st.ms]));
  const missed = !f.drawn ? tr('not drawn') : f.missed ? `${f.missed} Hz` : '';
  const w = frameWidths();
  return `${String(f.frame ?? '–').padStart(w.frame)} ${(f.at === null ? '–' : f.at.toFixed(2)).padStart(w.at)} ${msText(f.work).padStart(w.work)}${STAGE_KEYS.map((k) => msText(ms[k]).padStart(9)).join('')} ${String(f.events ?? '–').padStart(w.events)}  ${missed}`;
}
/** The frames table's headings in the language, each column as wide as its heading, at least as wide as its numbers. */
function frameWidths() {
  const [frame, at, work, events] = ['frame', 'at s', 'work ms', 'events'].map((h) => tr(h));
  return { frame: Math.max(7, frame.length), at: Math.max(8, at.length), work: Math.max(8, work.length), events: Math.max(6, events.length), heads: { frame, at, work, events } };
}
const frameHead = () => {
  const w = frameWidths();
  return `${w.heads.frame.padStart(w.frame)} ${w.heads.at.padStart(w.at)} ${w.heads.work.padStart(w.work)}${STAGE_KEYS.map((k) => k.padStart(9)).join('')} ${w.heads.events.padStart(w.events)}  ${tr('missed')}`;
};

function framesBody(f, cols) {
  if (f.hint) return { body: [...wrapWords(f.hint, (cols || 120) - 4).map((l) => `  ${l}`)], selected: -1 };
  const width = (cols || 120) - 4;
  const body = [];
  let selected = -1;
  let n = 0;
  if (f.explain) {
    for (const a of f.about) body.push(...wrapWords(`${a.name || a.key}${colon()}${a.about}`, width).map((l, i) => `  ${i ? '  ' : ''}${l}`));
    for (const st of f.stages) body.push(...wrapWords(`${st.key}${colon()}${st.about}`, width).map((l, i) => `  ${i ? '  ' : ''}${l}`));
    body.push('');
  }
  const LW = Math.max(10, ...['work, ms', 'gap, ms', 'stages, ms', 'frames/s', 'p99 work', 'JS heaps', 'footprint'].map((l) => tr(l).length));
  for (const w of f.windows) {
    body.push(windowHead(w));
    if (w.presented !== null) body.push(`    ${tr('since it started: {drawn} frames drawn, {not} not (laid out, nothing new to draw)', { drawn: w.presented, not: w.skipped ?? '–' })}`);
    const i = w.interval;
    if (i) {
      const over = i.over60 === null ? '' : ` · ${tr('{n} over 16.7 ms', { n: i.over60 })}${i.over30 ? `, ${tr('{n} over 33.3', { n: i.over30 })}` : ''}`;
      const worked = i.worked === null ? '' : ` · ${tr('working {pct} of the time', { pct: pct(i.worked) })}`;
      body.push(`    ${tr('the last {s} s: {fps} frames/s · {drawn} drawn, {not} not', { s: i.seconds === null ? '–' : i.seconds.toFixed(1), fps: i.fps === null ? '–' : i.fps.toFixed(1), drawn: i.presented ?? '–', not: i.skipped ?? '–' })}${over}${worked}`);
      if (i.work) body.push(`    ${fit(tr('work, ms'), LW)} ${percentilesText(i.work)}   (${tr('{n} frames', { n: i.work.count })})`);
      if (i.gap) body.push(`    ${fit(tr('gap, ms'), LW)} ${percentilesText(i.gap)}   (${tr('{n} between presents', { n: i.gap.count })})`);
      if (i.stages.length) {
        const shown = [...i.stages].sort((x, y) => y.ms - x.ms);
        body.push(...wrapWords(shown.map((st) => `${st.key} ${msText(st.ms)} (${pct(st.share)})`).join(' · '), width - LW - 5).map((l, k) => `    ${fit(k ? '' : tr('stages, ms'), LW)} ${l}`));
      }
    }
    if (w.trend.fps) body.push(`    ${fit(tr('frames/s'), LW)} ${sparkText(w.trend.fps, 24).trimStart()}  ${tr('now {value}', { value: w.trend.fps.last })}, ${w.trend.span}`);
    if (w.trend.p99) body.push(`    ${fit(tr('p99 work'), LW)} ${sparkText(w.trend.p99, 24).trimStart()}  ${tr('now {value}', { value: w.trend.p99.last })}`);
    if (w.gpu) {
      const g = w.gpu;
      const parts = [g.layerTargets !== null ? `${trn(g.layerTargets, '{n} layer target', '{n} layer targets')}${g.layerMB !== null ? ` ${mb1(g.layerMB)} MB` : ''}` : null, g.images !== null ? `${trn(g.images, '{n} image', '{n} images')}${g.imageMB !== null ? ` ${mb1(g.imageMB)} MB` : ''}` : null, g.glyphs !== null ? (g.glyphFaces !== null ? tr('{n} glyphs in {faces} faces', { n: g.glyphs, faces: g.glyphFaces }) : tr('{n} glyphs', { n: g.glyphs })) : null].filter(Boolean);
      body.push(`    ${'GPU'.padEnd(LW)} ${parts.join(' · ')}`);
    }
    if (w.js) {
      const beside = w.footprint !== null ? ` · ${tr('{pct} of its {mb} MB footprint', { pct: pct(w.jsShare || 0), mb: mb1(w.footprint) })}` : '';
      body.push(`    ${fit(tr('JS heaps'), LW)} ${trn(w.js.worlds.length, '{used} MB live of {total} MB in {n} world', '{used} MB live of {total} MB in {n} worlds', { used: mb1(w.js.used), total: mb1(w.js.total) })}${w.js.engine ? ` (${w.js.engine})` : ''}${beside}`);
      body.push(...wrapWords(w.js.worlds.map((x) => `${x.name} ${mb1(x.used)}`).join(' · '), width - LW - 5).map((l) => `    ${''.padEnd(LW)} ${l}`));
    } else if (w.footprint !== null) body.push(`    ${fit(tr('footprint'), LW)} ${mb1(w.footprint)} MB${w.resident !== null ? `, ${tr('{mb} MB resident', { mb: mb1(w.resident) })}` : ''}`);
    const table = (title, rows) => {
      if (!rows.length) return;
      body.push('', `    ${title}`, `    ${frameHead()}`);
      for (const r of rows) {
        if (n === f.sel) selected = body.length;
        body.push(`  ${mark(n === f.sel, frameText(r))}`);
        n++;
      }
    };
    if (i) table(tr('the slowest of the last {span}', { span: i.seconds === null ? '' : `${i.seconds.toFixed(1)} s` }), i.slowest);
    table(tr('the slowest since it started'), w.slowest);
    body.push('');
  }
  if (!f.explain) body.push(`  ${tr('? says what each number means')}`);
  return { body, selected };
}

function heapsBody(h) {
  if (h.hint) return { body: [`  ${h.hint}`], selected: -1 };
  const body = [];
  let selected = -1;
  let n = 0;
  for (const iso of h.isolates) {
    if (n++ === h.sel) selected = body.length;
    body.push(mark(n - 1 === h.sel, `${fit(`${iso.who} · ${iso.name}`, 44)} ${mb1(iso.physical).padStart(8)} MB  (${tr('{mb} live', { mb: mb1(iso.used) })})`));
    for (const sp of iso.spaces) {
      if (n++ === h.sel) selected = body.length;
      body.push(mark(n - 1 === h.sel, `    ${fit(sp.name, 40)} ${mb1(sp.physical).padStart(8)} MB  (${tr('{mb} live', { mb: mb1(sp.used) })})  ${bar(iso.physical ? sp.physical / iso.physical : 0, 12)}`));
    }
  }
  return { body, selected };
}

/**
 * A view as a terminal's lines: a title and status, the screen's body, the keys. With `height`, the body is cut to fit
 * around its selected line; with `cols`, every line is cut to the width. A selected line starts with '› '.
 */
function renderText(v, options = {}) {
  return i18n.within(v.lang, () => renderIn(v, options));
}

function renderIn(v, { height = 0, cols = 0 } = {}) {
  const status = statusText(v.status, v.screen);
  const head = [`scalpel › ${v.crumbs.join(' › ')}${status ? `   ${status}` : ''}`];
  if (v.message) head.push(`  ${v.message}`);
  head.push('');
  let part = { body: [], selected: -1 };
  if (v.trees) part = treesBody(v.trees);
  else if (v.pick) part = pickBody(v.pick);
  else if (v.tree) part = treeBody(v.tree, cols);
  else if (v.process) part = processBody(v.process, cols);
  else if (v.heaps) part = heapsBody(v.heaps);
  else if (v.frames) part = framesBody(v.frames, cols);
  else if (v.compare) part = { body: [...(v.compare.unbound ? runLines(v.compare.unbound, cols) : []), ...(v.compare.loading ? [`  ${v.compare.waiting}`] : v.compare.lines)], selected: -1 };
  else if (v.split) part = splitBody(v.split, cols);
  else if (v.unbound) part = unboundBody(v.unbound, cols);
  // (A report, as `scalpel read` writes it: its top, as far as the terminal is high.)
  else if (v.report) part = { body: require('./scalpel-report.cjs').textOf(v.report).split('\n').map((l) => `  ${l}`), selected: -1 };
  const foot = ['', ...wrapKeys(v.keys, (cols || 120) - 4)];
  let body = part.body;
  if (height > 0 && head.length + body.length + foot.length > height) {
    const room = Math.max(1, height - head.length - foot.length);
    const start = clamp((part.selected < 0 ? 0 : part.selected) - Math.floor(room / 2), 0, Math.max(0, body.length - room));
    body = body.slice(start, start + room);
  }
  const lines = [...head, ...body, ...foot];
  return cols > 0 ? lines.map((l) => (l.length >= cols ? l.slice(0, cols - 1) : l)) : lines;
}

/** A pane of the split in the terminal, `width` characters wide: its tree's name and total, then its lines. */
function paneLines(p, width) {
  const t = p.tree;
  const fit = (text, w) => (text.length > w ? `${text.slice(0, w - 1)}…` : text.padEnd(w));
  const head = fit(`${p.focused ? '▶' : ' '} ${t.name}${t.loading ? '' : `  ${t.totalText}`}`, width);
  if (t.loading) return { lines: [head, fit(`  ${tr('sampling {name}…', { name: t.name })}`, width)], selected: -1 };
  const lines = [head, ''.padEnd(width)];
  let selected = -1;
  for (const r of t.rows) {
    if (r.selected) selected = lines.length;
    const mark = r.selected ? (p.focused ? '›' : '·') : ' ';
    const num = (t.measure === 'memory' ? r.mb.toFixed(1) : r.text).padStart(9);
    lines.push(`${mark}${fit(`${'  '.repeat(r.depth)}${r.leaf ? ' ' : r.open ? '▾' : '▸'} ${r.label}`, width - 10)}${num}`);
  }
  return { lines, selected };
}

/** The split in the terminal: the two panes side by side, the selection of the one in focus kept in sight. */
function splitBody(sp, cols) {
  const width = Math.max(30, Math.floor(((cols || 120) - 5) / 2));
  const [a, b] = sp.panes.map((p) => paneLines(p, width));
  const body = [];
  for (let i = 0; i < Math.max(a.lines.length, b.lines.length); i++) body.push(`  ${a.lines[i] || ''.padEnd(width)} │ ${b.lines[i] || ''}`.trimEnd());
  return { body, selected: (sp.focus === 'a' ? a : b).selected };
}

// ---- doing what the model asks ----

const runAsync = (file, args) =>
  new Promise((resolve) => {
    execFile(file, args, { encoding: 'utf8', maxBuffer: 1 << 26 }, (error, stdout) => resolve(typeof stdout === 'string' ? stdout : ''));
  });

/** The trees with their CPU now: ps's %CPU (a recent average, 100 is one core) summed over their processes. */
function withCpu(trees, text) {
  const byPid = new Map();
  for (const line of String(text || '').split('\n')) {
    const m = line.trim().match(/^(\d+)\s+(\d+(?:[.,]\d+)?)$/);
    if (m) byPid.set(Number(m[1]), Number(m[2].replace(',', '.')));
  }
  if (!byPid.size) return trees;
  return trees.map((t) => ({ ...t, cpu: (t.pids || []).reduce((sum, pid) => sum + (byPid.get(pid) || 0), 0) }));
}

/**
 * The memory of the trees' processes (`trees`: each its `pids` and `gpuPids`): `footprint` every process's (rusage's
 * physical footprint, one osascript for all), `gpu` what of it is the GPU's in the processes that hold it (`gpu`, all
 * the trees' `gpuPids` if not given: their footprint's GPU categories, one footprint each, three at a time), both in
 * bytes by pid. A process footprint cannot read counts as holding none.
 */
async function readMemory(trees, { gpu: gpuPids = null, concurrency = 3 } = {}) {
  const wanted = [...new Set(trees.flatMap((t) => t.pids))];
  // (rusage and footprint are macOS's: Windows and Linux read theirs through scalpel-proc (private bytes and the GPU's
  // memory; smaps_rollup and the DRM clients'); elsewhere the list keeps its RSS.)
  if (process.platform !== 'darwin') return proc.supported ? proc.memory(wanted, [...new Set(gpuPids || trees.flatMap((t) => t.gpuPids))]) : { footprint: {}, gpu: {} };
  const footprint = {};
  const gpu = {};
  if (!wanted.length) return { footprint, gpu };
  const { byPid } = hw.parseCounters(await runAsync('/usr/bin/osascript', ['-l', 'JavaScript', '-e', hw.JXA, ...wanted.map(String)]));
  for (const [pid, c] of byPid) if (c.footprint !== null) footprint[pid] = c.footprint;
  const queue = [...new Set(gpuPids || trees.flatMap((t) => t.gpuPids))].filter((pid) => footprint[pid] !== undefined);
  const worker = async () => {
    for (let pid = queue.shift(); pid !== undefined; pid = queue.shift()) {
      try {
        const [p] = scalpel.parseFootprint(await runAsync('/usr/bin/footprint', ['-f', 'bytes', '-p', String(pid)]));
        gpu[pid] = p ? Math.min(footprint[pid], hw.gpuMemoryOf(p).bytes) : 0;
      } catch {
        // (Gone since, or not one of the user's: none, until all are read again.)
        gpu[pid] = 0;
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(concurrency, queue.length) }, worker));
  return { footprint, gpu };
}

/** The trees running now (findTrees), each told whether its FrogLight windows map the JS bridge (one lsof for all). */
async function listTrees(self = 0) {
  const elsewhere = process.platform !== 'darwin' && proc.supported;
  const [table, cpu] = elsewhere ? [await proc.table('rss'), await proc.cpu()] : await Promise.all([runAsync('/bin/ps', ['-axww', '-o', 'pid=,ppid=,rss=,command=']), runAsync('/bin/ps', ['-axo', 'pid=,%cpu='])]);
  const trees = withCpu(findTrees(table, self), cpu);
  const pids = trees.flatMap((t) => t.froglights);
  if (!pids.length) return trees;
  return withBridges(trees, bridgeMapped(elsewhere ? await proc.bridgeText(pids) : await runAsync('/usr/sbin/lsof', ['-a', '-p', pids.join(','), '-d', 'txt', '-Fpn'])));
}

/** A `ps -axww -o pid=,ppid=,rss=,command=` table: ps's on macOS, scalpel-proc's on Windows and Linux. */
const rssTable = () => (process.platform !== 'darwin' && proc.supported ? proc.table('rss') : runAsync('/bin/ps', ['-axww', '-o', 'pid=,ppid=,rss=,command=']));

/**
 * Does one effect and dispatches what it brought back. `self` the pid the list leaves out; `write(file, text)` how a
 * file is saved (the window asks where first).
 */
function perform(effect, dispatch, { self = 0, cwd = process.cwd(), write = null } = {}) {
  const failed = (kind) => (error) => dispatch({ type: 'error', effect: kind, message: `${kind}: ${error && error.message ? error.message : error}` });
  switch (effect.kind) {
    case 'list':
      listTrees(self).then((trees) => dispatch({ type: 'trees', trees }), failed('list'));
      break;
    case 'memory':
      readMemory(effect.trees, { gpu: effect.gpu }).then((m) => dispatch({ type: 'memory', ...m }), failed('memory'));
      break;
    case 'sample':
      scalpel.collectAsync(effect.pids || effect.pid, undefined, { hardware: true, except: effect.except }).then((s) => dispatch({ type: 'sample', slot: effect.slot, pid: effect.pid, sample: s, at: Date.now() }), failed('sample'));
      break;
    case 'processes':
      rssTable().then((table) => dispatch({ type: 'processes', rows: processRows(table, findTrees(table, self)) }), failed('processes'));
      break;
    case 'save': {
      const text = `${JSON.stringify(effect.result, null, 2)}\n`;
      const file = path.resolve(cwd, effect.file);
      Promise.resolve(write ? write(file, text) : fs.promises.writeFile(file, text)).then((written) => written !== false && dispatch({ type: 'saved', file: typeof written === 'string' ? written : file }), failed('save'));
      break;
    }
    case 'unbound-probe':
      setImmediate(() => {
        try {
          dispatch({ type: 'unbound-probe', pid: effect.pid, probe: require('./scalpel-unbound.cjs').probe(effect.bundle) });
        } catch (error) {
          dispatch({ type: 'unbound-probe', pid: effect.pid, probe: null, problem: error.message });
        }
      });
      break;
    case 'unbound':
      require('./scalpel-unbound.cjs').start(effect, dispatch).catch(failed('unbound'));
      break;
    case 'unbound-stop':
      require('./scalpel-unbound.cjs').stop(effect.id);
      break;
    case 'copy':
      copyText(effect.text).catch(failed('copy'));
      break;
    case 'load-report': {
      // (Files read as a report, or two sets of them compared: tools/scalpel-report.cjs.)
      const reports = require('./scalpel-report.cjs');
      const reading = effect.example && effect.tracy ? reports.exampleTracy() : effect.example ? reports.example() : effect.compareWith ? reports.compare(effect.compareWith, effect.paths) : reports.load(effect.paths);
      reading.then((loaded) => dispatch({ type: 'report', loaded, compared: Boolean(effect.compareWith), example: Boolean(effect.example) }), failed('report'));
      break;
    }
    case 'tracy-window':
      require('./scalpel-report.cjs')
        .window(effect.paths, effect.from, effect.to)
        .then((window) => dispatch({ type: 'tracy-window', window, paths: effect.paths, from: effect.from, to: effect.to }), failed('report'));
      break;
    case 'open-report':
      // (The window asks for the files with the system's dialog (scalpel-window/main.cjs); a terminal has none.)
      dispatch({ type: 'error', effect: 'report', message: tr('give the files to read on the command line: scalpel <file or folder>…') });
      break;
    default:
      break;
  }
}

/** Text put on the system's clipboard, where the window's Electron clipboard is not at hand (the terminal). */
function copyText(text) {
  const tools = process.platform === 'darwin' ? [['/usr/bin/pbcopy', []]] : process.platform === 'win32' ? [['clip.exe', []]] : [['wl-copy', []], ['xclip', ['-selection', 'clipboard']]];
  const { spawn } = require('node:child_process');
  const attempt = (i) =>
    new Promise((resolve, reject) => {
      const [file, args] = tools[i];
      const child = spawn(file, args, { stdio: ['pipe', 'ignore', 'ignore'] });
      child.on('error', reject);
      child.on('close', (code) => (code === 0 ? resolve() : reject(new Error(`${path.basename(file)} ended, code ${code}`))));
      child.stdin.end(String(text));
    }).catch((error) => (i + 1 < tools.length ? attempt(i + 1) : Promise.reject(error)));
  return attempt(0);
}

/** The terminal's key names, from readline's keypress. */
function keyName(str, key = {}) {
  if (key.ctrl && key.name === 'c') return 'ctrl-c';
  const names = { up: 'up', down: 'down', left: 'left', right: 'right', return: 'enter', enter: 'enter', escape: 'escape', backspace: 'backspace', delete: 'backspace', pageup: 'pageup', pagedown: 'pagedown', home: 'home', end: 'end', space: 'space', tab: 'tab' };
  if (key.name && names[key.name] && !key.ctrl && !key.meta) return names[key.name];
  return str || key.name || '';
}

/**
 * Options of the interface: --menu (the terminal) or --window, --pid, --every, --json, --top, --theme, --lang, and
 * --user-agent <value> (or --user-agent=<value>): the user agent of every unbound run this session, in place of the
 * app's own "User agent" setting; an empty one, LilyFrame's own. The value is the user's: none is offered.
 */
function parseMenu(argv) {
  const o = { window: null, pid: null, every: 5, json: null, top: 4, theme: null, lang: null, userAgent: null, reports: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--menu') o.window = false;
    else if (a === '--window') o.window = true;
    // (Scalpel v3: scalpel-window/v3/scalpel.html, its logic a Froglet script beside it, scalpel.flet, sent the views
    // as JSON.)
    else if (a === '--v3') o.v3 = true;
    else if (a === '--pid' || a === '--every' || a === '--top') {
      const n = Number(argv[++i]);
      if (!Number.isFinite(n) || n <= 0 || (a !== '--every' && !Number.isInteger(n))) throw new Error(`${a} needs a positive number`);
      o[a.slice(2)] = n;
    } else if (a === '--json') {
      if (i + 1 >= argv.length) throw new Error('--json needs a file');
      o.json = argv[++i];
    } else if (a === '--theme') {
      const theme = argv[++i];
      if (!['auto', 'light', 'dark'].includes(theme)) throw new Error('--theme takes auto, light or dark');
      o.theme = theme;
    } else if (a === '--lang') {
      const lang = argv[++i];
      if (!i18n.LANGS.includes(lang)) throw new Error(`--lang takes ${i18n.LANGS.join(', ')}`);
      o.lang = lang;
    } else if (a === '--user-agent' || a.startsWith('--user-agent=')) {
      // (A value that is an option is the value forgotten: no user agent starts with --.)
      const given = a === '--user-agent' ? argv[++i] : a.slice('--user-agent='.length);
      if (given === undefined || given.startsWith('--')) throw new Error("--user-agent needs a value (an empty one: LilyFrame's own)");
      o.userAgent = runSettings.textOf(runSettings.USER_AGENT.id, given).trim();
    } else if (!a.startsWith('--') && a !== '') {
      // (A path: a trace, logs, a black box report's folder or files, a Scalpel export: read as a report,
      // tools/scalpel-report.cjs. Several paths are one report.)
      o.reports.push(a);
    } else throw new Error(`unknown option ${a} (the interface takes --menu, --window, --v3, --pid, --every, --json, --top, --theme, --lang, --user-agent, and the paths of files to read as a report)`);
  }
  return o;
}

/** The interface in this terminal, in raw mode, until q; the terminal given back as it was, on Ctrl-C too. */
function runTerminal(options = {}) {
  const readline = require('node:readline');
  const { stdin, stdout } = process;
  if (!stdin.isTTY || !stdout.isTTY) throw new Error('the menu needs a terminal: run it in one, or use --pid or --case');
  let state = initial({ every: options.every, json: options.json, top: options.top, lang: options.lang, userAgent: options.userAgent, now: Date.now() });
  let restored = false;
  let timer = null;
  const restore = () => {
    if (restored) return;
    restored = true;
    clearInterval(timer);
    try {
      stdin.setRawMode(false);
    } catch {}
    stdout.write('\x1b[0m\x1b[?25h\x1b[?1049l');
  };
  const paint = () => {
    if (restored) return;
    const cols = stdout.columns || 100;
    const lines = renderText(view(state), { height: stdout.rows || 30, cols });
    const styled = lines.map((l, i) => (l.startsWith('› ') ? `\x1b[7m${l.padEnd(cols - 1)}\x1b[0m` : i === 0 ? `\x1b[1m${l}\x1b[0m` : l));
    stdout.write(`\x1b[H${styled.map((l) => `${l}\x1b[K`).join('\r\n')}\x1b[J`);
  };
  return new Promise((resolve) => {
    const finish = () => {
      restore();
      stdin.removeListener('keypress', onKeypress);
      stdin.pause();
      resolve();
    };
    const dispatch = (input) => {
      if (restored) return;
      state = update(state, input);
      const effects = state.effects;
      state = { ...state, effects: [] };
      for (const e of effects) perform(e, dispatch, { self: 0, cwd: process.cwd() });
      if (state.quit) return finish();
      paint();
    };
    const onKeypress = (str, key) => dispatch(keyName(str, key));
    readline.emitKeypressEvents(stdin);
    stdin.setRawMode(true);
    stdin.resume();
    stdin.on('keypress', onKeypress);
    stdout.write('\x1b[?1049h\x1b[?25l');
    process.on('exit', restore);
    for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
      process.once(signal, () => {
        restore();
        process.exit(130);
      });
    }
    process.once('uncaughtException', (error) => {
      restore();
      process.stderr.write(`scalpel: ${error && error.stack ? error.stack : error}\n`);
      process.exit(1);
    });
    stdout.on('resize', paint);
    timer = setInterval(() => dispatch({ type: 'tick', now: Date.now() }), 1000);
    dispatch(options.pid ? { type: 'open', pid: options.pid } : 'r');
    if (options.pid) perform({ kind: 'list' }, dispatch);
    // (The command line's paths: a report over the running trees.)
    if (options.reports && options.reports.length) {
      dispatch({ type: 'report-loading' });
      perform({ kind: 'load-report', paths: options.reports }, dispatch);
    }
  });
}

/**
 * The interface in a LilyFrame window: tools/scalpel-window on unbound-electron, its output here. Its page needs only
 * IPC and contextBridge, so a JS bridge older than unbound-electron opens it as well: the bridge check is off unless
 * UNBOUND_ELECTRON_BRIDGE_CHECK says otherwise.
 *
 * On Windows the window's main process is this one (windowInProcess): a Node started for it would leave this one
 * waiting, 16 MB of private bytes doing nothing, and on Windows unbound-electron's main process is not started again
 * for its V8 flags anyway (bin/unbound-electron.js: no process.execve there). Elsewhere it is a Node of its own, which
 * takes its V8 flags (and on macOS its app bundle) by starting again in place.
 */
function openWindow(options = {}, argv = []) {
  const launcher = path.join(__dirname, '..', 'bin', 'unbound-electron.js');
  const args = windowArgs(argv);
  const env = { UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_BRIDGE_CHECK: '0', ...process.env };
  // (An unbound run started from the window turns the check on again: tools/scalpel-unbound.cjs.)
  if (!('UNBOUND_ELECTRON_BRIDGE_CHECK' in process.env)) env.SCALPEL_BRIDGE_CHECK_DEFAULTED = '1';
  const { froglightPath } = require('../lib/froglight.cjs');
  const icons = iconArgs(froglightPath());
  if (icons.length) env.UNBOUND_ELECTRON_FROGLIGHT_ARGS = withFrogLightArgs(env.UNBOUND_ELECTRON_FROGLIGHT_ARGS, icons);
  // (scalpel v3, --v3 or SCALPEL_WINDOW_V3=1: its script beside the page, v3/scalpel.flet, is native Froglet, which
  // FrogLight loads only under the user's froglet-native grant; launching scalpel is that grant, for its own window.)
  if (argv.includes('--v3') || process.env.SCALPEL_WINDOW_V3 === '1') {
    env.UNBOUND_ELECTRON_FROGLIGHT_ARGS = withFrogLightArgs(env.UNBOUND_ELECTRON_FROGLIGHT_ARGS, ['--grant', 'froglet-native', ...cpuArgs(froglightPath())]);
  }
  const windowArgv = [launcher, path.join(__dirname, 'scalpel-window'), ...args];
  if (windowInProcess()) {
    // The launcher as `node <launcher> <app> <args>` would run it: its arguments and environment, then the app's main
    // script, which keeps this process until the window's app quits (and exits it).
    for (const [name, value] of Object.entries(env)) if (process.env[name] !== value) process.env[name] = value;
    process.argv = [process.execPath, ...windowArgv];
    require(launcher);
    return new Promise(() => {});
  }
  const { spawn } = require('node:child_process');
  const child = spawn(process.execPath, windowArgv, { stdio: 'inherit', env });
  return new Promise((resolve) => child.on('exit', (code) => resolve((process.exitCode = code || 0))));
}

/** Whether openWindow runs the window's main process in this one: on Windows, unless SCALPEL_WINDOW_SPAWN=1. */
function windowInProcess(platform = process.platform, env = process.env) {
  return platform === 'win32' && env.SCALPEL_WINDOW_SPAWN !== '1';
}

/**
 * The window's arguments: scalpel's but --window, a --user-agent=<value> given as two. unbound-electron reads Chromium's
 * `--user-agent=` on its own command line, and that user agent is the runs', not scalpel's window's.
 */
function windowArgs(argv) {
  return argv.filter((a) => a !== '--window').flatMap((a) => (a.startsWith('--user-agent=') ? ['--user-agent', a.slice('--user-agent='.length)] : [a]));
}

/**
 * FrogLight's arguments for scalpel's icon, one `--icon` a size (tools/scalpel-window/icons, drawn by make-icon.cjs:
 * the Dock's on macOS, each window's on Windows and X11), for a FrogLight that takes them; [] for one that does not.
 * FrogLight refuses an argument it does not know and the window would not open, so they go only to a binary that holds
 * the refusals of the app identity's arguments (`--icon: ` and `--app-id `, which came together). Not the flags
 * themselves: the compiler matches a short one against integers, and `--hidden`, which every FrogLight takes, is in no
 * binary as text. Electron's own ways (the window's `icon`, `app.dock.setIcon`) are given too, in main.cjs, for a runtime
 * that forwards them.
 */
function iconArgs(froglight, icons = require('./scalpel-window/make-icon.cjs').ICONS) {
  let binary;
  try {
    binary = froglight ? fs.readFileSync(froglight) : null;
  } catch {
    binary = null;
  }
  if (!binary || !binary.includes('--icon: ') || !binary.includes('--app-id ')) return [];
  return icons.filter((file) => fs.existsSync(file)).flatMap((file) => ['--icon', file]);
}

/**
 * FrogLight's arguments for scalpel v3's window to be drawn on the CPU (`--renderer cpu`, cpu.rs), asked with
 * SCALPEL_RENDERER=cpu: on Windows, unless FROGLIGHT_RENDERER says otherwise, for a FrogLight that takes them (its
 * refusal names cpu). The window is drawn by Direct3D 11 otherwise (the user's choice, 2026-12-04: Direct3D 11, aiming
 * at 70 MB); the CPU renderer needs no graphics device, about half its memory (docs/scalpel-memory.md). An argument,
 * not FROGLIGHT_RENDERER, so the apps scalpel starts keep their own renderer.
 */
function cpuArgs(froglight, platform = process.platform, env = process.env) {
  if (platform !== 'win32' || (env.SCALPEL_RENDERER || '').trim() !== 'cpu' || (env.FROGLIGHT_RENDERER || '').trim()) return [];
  let binary;
  try {
    binary = froglight ? fs.readFileSync(froglight) : null;
  } catch {
    binary = null;
  }
  return binary && binary.includes('d3d11, d3d12 or cpu') ? ['--renderer', 'cpu'] : [];
}

/** UNBOUND_ELECTRON_FROGLIGHT_ARGS with `more` after what it says already, as the JSON array form (a path may hold a space). */
function withFrogLightArgs(value, more) {
  const { extraArgs } = require('../lib/froglight.cjs');
  return JSON.stringify([...extraArgs(value || ''), ...more]);
}

/** Whether a LilyFrame window can open here: FrogLight, the engine (macOS) and the JS bridge found. */
function windowMissing() {
  const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
  return [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);
}

module.exports = {
  EVERY,
  HARDWARE_ABOUT,
  CATEGORY_ABOUT,
  HISTORY,
  sparkOf,
  sparkText,
  wrapWords,
  UNBOUND,
  LOG_LINES,
  LOG_SHOWN,
  findTrees,
  processRows,
  pickMatches,
  PICK_SHOWN,
  bundleOf,
  bridgeMapped,
  withBridges,
  frogLightAs,
  buildTree,
  flatten,
  bytesById,
  valuesById,
  valueOf,
  withCpu,
  MEMORY_EVERY,
  GPU_EVERY,
  memoryOf,
  byMemory,
  readMemory,
  hardwareSummary,
  HARDWARE_UNITS,
  initial,
  update,
  view,
  renderText,
  bar,
  clock,
  keyName,
  parseMenu,
  windowArgs,
  perform,
  listTrees,
  runTerminal,
  openWindow,
  windowInProcess,
  cpuArgs,
  windowMissing,
  iconArgs,
  withFrogLightArgs,
  STAGES,
  FRAME_ABOUT,
  FRAMES_HINT,
  HEAPS_HINT,
  windowOf,
};
