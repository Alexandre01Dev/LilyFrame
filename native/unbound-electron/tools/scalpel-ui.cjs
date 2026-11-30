'use strict';
// scalpel's interface: one model, two views. The model is pure: `update(state, input) -> state` takes a key ('up',
// 'enter', 'q', 'r'…), a click ({ type: 'toggle', id }…) or what an effect brought back ({ type: 'sample', … }), and
// `view(state)` says what is on screen as plain data. Whatever has to touch the machine (listing the processes,
// sampling a tree, writing a file) the model only asks for, in `state.effects`, and a driver does it and feeds the
// answer back. Two drivers: the LilyFrame window (tools/scalpel-window, an app on unbound-electron: its page draws the
// view) and the terminal (`renderText`, in raw mode). Nothing here needs a terminal or a window, so the tests drive it.
//
// What it shows (tools/scalpel.cjs for the groups):
//   - the trees running now worth dissecting: unbound-electron's main processes, VS Code's, FrogLight windows, other
//     Electron and Chromium apps, each with its processes and RSS (cheap: `ps`); or a pid typed;
//   - a tree, as spark shows a profile: the whole footprint, then by role, process, group and category, and for
//     unbound's isolates the JS heap by isolate and V8 space, each line with its MB, its share of the tree and a bar;
//     or by group first (who holds the JS heap). Above it, the role table and the groups' bar;
//   - one process's categories, all of them, biggest first, with their groups; the V8 heaps;
//   - a mark: a sample kept, and every line's difference against it, until the next mark;
//   - two trees side by side; a sample again, or every few seconds; the JSON saved (--json's shape).

const fs = require('node:fs');
const path = require('node:path');
const { execFile } = require('node:child_process');
const scalpel = require('./scalpel.cjs');

const MIB = 1048576;
const EVERY = [1, 2, 5, 10, 30, 60];
const KINDS = ['unbound-electron', 'vscode', 'froglight', 'electron', 'chromium', 'pid'];
const KIND_LABELS = { 'unbound-electron': 'unbound-electron', vscode: 'VS Code', froglight: 'FrogLight', electron: 'Electron', chromium: 'Chromium', pid: 'process' };
const GROUP_LABEL = Object.fromEntries(scalpel.GROUPS.map((g) => [g.key, g.label]));
const V8_TAG = 'App-Specific Tag 16';
const WRAPPER = /^(\S*\/)?(sh|bash|zsh|env)(\s|$)/;
const VSCODE = /Visual Studio Code|VSCodium|Code - OSS|Code - Insiders|\/MacOS\/Code(\s|$)/;

const MB = (bytes) => bytes / MIB;
const shortPath = (p) => String(p || '').split('/').filter(Boolean).slice(-2).join('/');

// ---- the trees running now ----

/** Where an executable's own files are: its .app bundle, or its folder. */
function bundleOf(command) {
  const exe = command.split(/\s--?\w/)[0].trim();
  const bundle = exe.match(/^(.*?\.app)\//);
  return bundle ? bundle[1] : path.dirname(exe);
}

/** Whether an .app bundle is Electron's (it carries Electron Framework) rather than another Chromium's. */
function electronBundle(bundle) {
  return fs.existsSync(path.join(bundle, 'Contents', 'Frameworks', 'Electron Framework.framework'));
}

/** What a tree is called, from its top process's command line. */
function treeName(kind, command, pid) {
  if (kind === 'electron' || kind === 'chromium') {
    const bundle = command.match(/\/([^/]+)\.app\/Contents\/MacOS\//);
    return `${bundle ? bundle[1] : command.split(/\s--?\w/)[0].split('/').pop()} ${pid}`;
  }
  return `${KIND_LABELS[kind]} ${pid}`;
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
 * VS Code's and other Electron and Chromium apps' (a process with Chromium helpers of its own bundle below it), and
 * FrogLight windows that are no part of one of those. Each with its kind, name, label, processes (shells and `env`s
 * left out) and RSS in bytes; unbound's first, then VS Code's, FrogLight's, Electron's, Chromium's, the biggest first.
 * `self` (the window's own main process) is left out; `isElectron(bundle)` tells Electron's bundles from Chromium's.
 */
function findTrees(table, self = 0, isElectron = electronBundle) {
  const rows = [];
  for (const line of table.split('\n')) {
    const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/);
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
    if (/(^|\/)froglight(\s|$)/.test(r.command)) return 'froglight';
    // (Helpers of its own bundle: launchd and the shells that start apps have helpers below them too.)
    if (r.pid > 1 && !/--type=/.test(r.command)) {
      const bundle = bundleOf(r.command);
      if (bundle !== '.' && bundle !== '/' && (children.get(r.pid) || []).some((c) => /--type=/.test(c.command) && c.command.startsWith(`${bundle}/`))) {
        if (VSCODE.test(r.command)) return 'vscode';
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
  const insideAnother = (pid) => {
    const seen = new Set([pid]);
    for (let p = byPid.get(pid).ppid; p > 1 && byPid.has(p) && !seen.has(p); p = byPid.get(p).ppid) {
      if (kinds.has(p)) return true;
      seen.add(p);
    }
    return false;
  };
  const below = (pid) => {
    const out = [];
    const seen = new Set();
    for (const stack = [pid]; stack.length; ) {
      const p = stack.pop();
      if (seen.has(p)) continue;
      seen.add(p);
      if (byPid.has(p)) out.push(byPid.get(p));
      for (const c of children.get(p) || []) stack.push(c.pid);
    }
    return out.filter((r) => !WRAPPER.test(r.command));
  };
  const trees = [];
  for (const [pid, kind] of kinds) {
    if (pid === self || insideAnother(pid)) continue;
    const { command } = byPid.get(pid);
    const list = below(pid);
    trees.push({ pid, kind, name: treeName(kind, command, pid), label: treeLabel(kind, command), processes: list.length, rss: list.reduce((s, r) => s + r.rss, 0) });
  }
  return trees.sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind) || b.rss - a.rss);
}

// ---- a sample as a tree, as spark shows one ----

const byBytes = (a, b) => b.bytes - a.bytes || (a.label < b.label ? -1 : 1);
const spaceName = (s) => s.replace(/_space$/, '').replace(/^new_large_object$/, 'new large').replace(/_/g, ' ');
const isolateName = (h) => `${String(h.what || 'isolate').split('/').pop()}${h.thread ? ` (thread ${h.thread})` : ''}`;
const live = (bytes) => `${MB(bytes).toFixed(1)} live`;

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
  if (heaps.length && beyond >= 65536) nodes.push({ id: `${base}/beyond`, label: 'V8 pages no heap holds', note: 'reserved, or not given back yet', kind: 'beyond', group: 'js', pid: heaps[0].pid, bytes: beyond, children: [] });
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

function processNode(base, p, heaps, label = `${p.pid} ${p.label}`) {
  const id = `${base}/p:${p.pid}`;
  const groups = scalpel.GROUPS.filter((g) => p.groups[g.key] > 0).map((g) => ({
    id: `${id}/g:${g.key}`,
    label: g.label,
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
 * The ids say the path, so that a node keeps its id from one sample to the next (and against a mark).
 */
function buildTree(sample, pivot = 'role', name = 'tree') {
  const { processes, heaps = [] } = sample;
  const total = processes.reduce((s, p) => s + p.footprint, 0);
  const root = { id: '', label: name, note: `${processes.length} process${processes.length === 1 ? '' : 'es'}`, kind: 'tree', bytes: total, children: [] };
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
              label: `${p.role} · ${p.pid} ${p.label}`,
              kind: 'process',
              group: g.key,
              pid: p.pid,
              bytes,
              children: category === V8_TAG ? isolateNodes(`${cid}/p:${p.pid}`, heaps.filter((h) => h.pid === p.pid), bytes) : [],
            }))
            .sort(byBytes),
        };
      });
      root.children.push({ id: gid, label: g.label, kind: 'group', group: g.key, bytes: children.reduce((s, c) => s + c.bytes, 0), children: children.sort(byBytes) });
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
        note: list.length > 1 ? `${list.length} processes` : '',
        kind: 'role',
        bytes: list.reduce((s, p) => s + p.footprint, 0),
        children: list.map((p) => processNode(rid, p, heaps)).sort(byBytes),
      });
    }
  }
  root.children.sort(byBytes);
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
    trees: options.trees || [],
    listed: Boolean(options.trees),
    every: options.every || 5,
    auto: false,
    a: null,
    b: null,
    mark: null,
    pivot: 'role',
    open: [''],
    tables: true,
    busy: 0,
    message: null,
    now: options.now || 0,
    json: options.json || null,
    top: options.top || 4,
    effects: [],
    quit: false,
  };
}

const here = (s) => s.screens[s.screens.length - 1];
const patchHere = (s, patch) => ({ ...s, screens: [...s.screens.slice(0, -1), { ...here(s), ...patch }] });
const push = (s, screen) => ({ ...s, screens: [...s.screens, screen], message: null });
const ask = (s, effect) => ({ ...s, effects: [...s.effects, effect] });
const quit = (s) => ask({ ...s, quit: true }, { kind: 'quit' });
const pop = (s) => {
  if (s.screens.length === 1) return quit(s);
  const leaving = here(s);
  let next = { ...s, screens: s.screens.slice(0, -1), message: null };
  if (leaving.name === 'compare') next = { ...next, b: null };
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

const slotOf = (t) => ({ pid: t.pid, kind: t.kind, name: t.name, label: t.label || '', sample: null, at: null, gone: false });
const treeForPid = (s, pid) => s.trees.find((t) => t.pid === pid) || { pid, kind: 'pid', name: `pid ${pid}`, label: '' };
const choices = (s) => (here(s).forCompare && s.a ? s.trees.filter((t) => t.pid !== s.a.pid) : s.trees);

function sample(s, slot) {
  return { ...ask(s, { kind: 'sample', slot, pid: s[slot].pid }), busy: s.busy + 1 };
}

function resample(s) {
  if (!s.a || s.busy) return s;
  let next = sample(s, 'a');
  if (here(s).name === 'compare' && s.b) next = sample(next, 'b');
  return next;
}

function openTree(s, t) {
  if (here(s).name === 'trees' && here(s).forCompare && s.a) {
    const next = { ...s, b: slotOf(t), screens: [...s.screens.slice(0, -1), { name: 'compare', sel: 0 }], message: null };
    return sample(next, 'b');
  }
  const next = push({ ...s, a: slotOf(t), b: null, mark: null, auto: false, open: [''] }, { name: 'tree', sel: '' });
  return sample(next, 'a');
}

function save(s) {
  if (!s.a || !s.a.sample) return s;
  const samples = { [s.a.name]: [s.a.sample] };
  const commands = { [s.a.name]: `the tree below ${s.a.pid}, at ${clock(s.a.at)}` };
  if (s.mark) {
    const name = `${s.a.name} at the mark`;
    samples[name] = [s.mark.sample];
    commands[name] = `the tree below ${s.a.pid}, at ${clock(s.mark.at)}`;
  }
  if (s.b && s.b.sample) {
    samples[s.b.name] = [s.b.sample];
    commands[s.b.name] = `the tree below ${s.b.pid}, at ${clock(s.b.at)}`;
  }
  const result = { ...scalpel.resultOf(samples, commands, { top: s.top }), taken: new Date(s.a.at).toISOString() };
  const file = s.json || `scalpel-${s.a.name.replace(/[^\w.-]+/g, '-')}-${stamp(s.a.at)}.json`;
  return ask(s, { kind: 'save', file, result });
}

/** The keys every screen of a tree understands: sample, auto, its interval, mark, unmark, save. */
function actionKey(s, key) {
  if (!s.a) return null;
  switch (key) {
    case 'r':
      return resample(s);
    case 'a':
      if (s.a.gone) return { ...s, message: `${s.a.name} is gone: nothing to refresh` };
      return { ...s, auto: !s.auto, message: s.auto ? 'auto refresh off' : `a sample every ${s.every} s` };
    case '+':
    case '=':
    case '-': {
      const i = EVERY.indexOf(s.every);
      const every = EVERY[clamp((i < 0 ? 2 : i) + (key === '-' ? -1 : 1), 0, EVERY.length - 1)];
      return { ...s, every, message: `a sample every ${every} s${s.auto ? '' : ' once auto refresh is on (a)'}` };
    }
    case 'm':
      if (!s.a.sample) return s;
      return { ...s, mark: { sample: s.a.sample, at: s.a.at }, message: `marked at ${clock(s.a.at)}: the differences are against this sample` };
    case 'u':
      return s.mark ? { ...s, mark: null, message: 'mark cleared' } : s;
    case 's':
      return save(s);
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
    case 'r':
      return { ...ask(s, { kind: 'list' }), message: null };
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
  return x && x.sample ? buildTree(x.sample, s.pivot, x.name) : null;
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
    case 't':
      return { ...s, tables: !s.tables };
    case 'h':
      return push(s, { name: 'heaps', sel: 0 });
    case 'i': {
      const node = row.node.pid ? row.node : row.node.kind === 'role' && row.node.children.length === 1 ? row.node.children[0] : null;
      if (!node) return { ...s, message: 'i opens a process: select one, or a line below one' };
      return push(s, { name: 'process', pid: node.pid, sel: 0 });
    }
    case 'c':
      return ask(push(s, { name: 'trees', sel: 0, typing: null, forCompare: true }), { kind: 'list' });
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
  return 0;
}

function onKey(s, key) {
  if (key === 'ctrl-c') return quit(s);
  switch (here(s).name) {
    case 'trees':
      return treesKey(s, key);
    case 'tree':
      return treeKey(s, key);
    case 'process':
    case 'heaps':
      return scrollKey(s, key, rowCount(s));
    case 'compare':
      if (BACK.has(key) || key === 'left') return pop(s);
      return actionKey(s, key) || s;
    default:
      return s;
  }
}

function onSample(s, e) {
  const x = s[e.slot];
  const next = { ...s, busy: Math.max(0, s.busy - 1) };
  if (!x || x.pid !== e.pid) return next;
  if (e.sample.processes.length === 0) {
    const message = `pid ${e.pid}: nothing to read (gone, or footprint may not read it)`;
    if (x.sample) return { ...next, [e.slot]: { ...x, gone: true }, auto: false, message: `${x.name} is gone: its last sample (${clock(x.at)}) is shown` };
    if (e.slot === 'a') return ask({ ...next, a: null, mark: null, auto: false, screens: [{ ...next.screens[0], typing: null }], message }, { kind: 'list' });
    return { ...next, b: null, screens: next.screens.filter((sc) => sc.name !== 'compare'), message };
  }
  return { ...next, [e.slot]: { ...x, sample: e.sample, at: e.at, gone: false } };
}

function onEvent(s, e) {
  switch (e.type) {
    case 'trees': {
      const next = { ...s, trees: e.trees, listed: true };
      const screen = here(next);
      return screen.name === 'trees' ? patchHere(next, { sel: clamp(screen.sel, 0, choices(next).length) }) : next;
    }
    case 'sample':
      return onSample(s, e);
    case 'tick': {
      const next = { ...s, now: e.now };
      const due = next.auto && next.a && next.a.sample && !next.a.gone && !next.busy && e.now - next.a.at >= next.every * 1000;
      return due ? resample(next) : next;
    }
    case 'saved':
      return { ...s, message: `saved ${e.file}` };
    case 'error':
      return { ...s, busy: e.effect === 'sample' ? Math.max(0, s.busy - 1) : s.busy, message: e.message };
    case 'open':
      return Number.isInteger(e.pid) && e.pid > 0 ? openTree({ ...s, screens: s.screens.map((sc) => (sc.name === 'trees' ? { ...sc, typing: null } : sc)) }, treeForPid(s, e.pid)) : s;
    case 'pick': {
      const t = choices(s)[e.index];
      return here(s).name === 'trees' && t ? openTree(s, t) : s;
    }
    case 'select':
      return here(s).name === 'tree' ? patchHere(s, { sel: e.id }) : patchHere(s, { sel: e.index ?? 0 });
    case 'toggle': {
      if (here(s).name !== 'tree') return s;
      const row = treeOf(s) && flatten(treeOf(s), s.open).find((r) => r.node.id === e.id);
      if (!row) return s;
      const next = patchHere(s, { sel: e.id });
      return row.node.children.length ? { ...next, open: row.open ? closed(s.open, row.node) : opened(s.open, row.node) } : next;
    }
    case 'process':
      return here(s).name === 'tree' && s.a && s.a.sample ? push(s, { name: 'process', pid: e.pid, sel: 0 }) : s;
    case 'back': {
      // (A breadcrumb: back to that screen.)
      let next = s;
      while (next.screens.length > Math.max(1, e.depth + 1)) next = pop(next);
      return next;
    }
    case 'key':
      return onKey(s, e.key);
    default:
      return s;
  }
}

/** The model: a key (a string) or an event (an object) applied to a state, a new state returned. */
function update(state, input) {
  return typeof input === 'string' ? onKey(state, input) : onEvent(state, input || {});
}

// ---- what is on screen ----

const signedMB = (bytes) => {
  const v = MB(bytes);
  if (Math.abs(v) < 0.05) return '0.0';
  return `${v > 0 ? '+' : '−'}${Math.abs(v).toFixed(1)}`;
};

function crumbs(s) {
  const out = [];
  for (const screen of s.screens) {
    if (screen.name === 'trees') out.push(screen.forCompare ? `compare ${s.a ? s.a.name : ''} with…` : 'running trees');
    else if (screen.name === 'tree') out.push(s.a ? s.a.name : 'tree');
    else if (screen.name === 'process') {
      const p = s.a && s.a.sample && s.a.sample.processes.find((x) => x.pid === screen.pid);
      out.push(p ? `${p.role} ${p.pid}` : `pid ${screen.pid}`);
    } else if (screen.name === 'heaps') out.push('V8 heaps');
    else if (screen.name === 'compare') out.push(`with ${s.b ? s.b.name : '…'}`);
  }
  return out;
}

function keysOf(s) {
  const screen = here(s);
  const sampling = [['r', 'sample'], ['a', s.auto ? 'auto off' : 'auto'], ['+ −', `every ${s.every} s`], ['m', 'mark'], ...(s.mark ? [['u', 'unmark']] : []), ['s', 'save']];
  switch (screen.name) {
    case 'trees':
      if (screen.typing !== null && screen.typing !== undefined) return [['0-9', 'pid'], ['⏎', 'open'], ['esc', 'cancel']];
      return [['↑↓', 'move'], ['⏎', 'open'], ['1-9', 'open #'], ['p', 'type a pid'], ['r', 'list again'], ['q', screen.forCompare ? 'back' : 'quit']];
    case 'tree':
      return [['↑↓', 'move'], ['⏎ →', 'open'], ['←', 'close'], ['e', 'open all'], ['1-9', 'open #'], ['g', s.pivot === 'role' ? 'by group' : 'by role'], ['i', 'process'], ['h', 'V8 heaps'], ['t', s.tables ? 'hide tables' : 'tables'], ['c', 'compare'], ...sampling, ['q', 'back']];
    case 'process':
    case 'heaps':
      return [['↑↓', 'scroll'], ...sampling, ['q', 'back']];
    case 'compare':
      return [['r', 'sample both'], ['s', 'save'], ['q', 'back']];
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
    items: choices(s).map((t, index) => ({ index, n: index + 1, kind: t.kind, kindLabel: KIND_LABELS[t.kind] || t.kind, pid: t.pid, name: t.name, label: t.label, processes: t.processes, rss: MB(t.rss), selected: screen.sel === index })),
    promptSelected: screen.sel === choices(s).length,
  };
}

/** A summary's groups, each with its MB and share, in GROUPS' order (so that a group keeps its colour). */
function groupsOf(r) {
  return scalpel.GROUPS.filter((g) => r.groups[g.key] >= 0.05).map((g) => ({ key: g.key, label: g.label, mb: r.groups[g.key], share: r.footprint ? r.groups[g.key] / r.footprint : 0 }));
}

function roleTable(r) {
  const used = scalpel.GROUPS.filter((g) => r.groups[g.key] >= 0.5);
  const roles = Object.entries(r.roles).sort((a, b) => b[1].footprint - a[1].footprint);
  return {
    groups: used.map(({ key, label }) => ({ key, label })),
    rows: roles.map(([role, v]) => ({ role, count: v.count, total: v.footprint, values: used.map((g) => v.groups[g.key]) })),
    all: { role: 'all', count: r.processes, total: r.footprint, values: used.map((g) => r.groups[g.key]) },
  };
}

function treeView(s) {
  const screen = here(s);
  const a = s.a;
  if (!a || !a.sample) return { name: a ? a.name : '', loading: true };
  const root = buildTree(a.sample, s.pivot, a.name);
  const rows = flatten(root, s.open);
  const mark = s.mark ? bytesById(buildTree(s.mark.sample, s.pivot, a.name)) : null;
  const sel = Math.max(0, rows.findIndex((r) => r.node.id === screen.sel));
  const summary = scalpel.summarize([a.sample], s.top);
  const out = {
    name: a.name,
    pid: a.pid,
    kind: a.kind,
    label: a.label,
    gone: a.gone,
    pivot: s.pivot,
    total: MB(root.bytes),
    processes: a.sample.processes.length,
    groups: groupsOf(summary),
    tables: s.tables,
    table: roleTable(summary),
    caseLines: scalpel.renderCase(a.name, summary).split('\n'),
    heaps: a.sample.heaps.length,
    rows: rows.map((r, i) => ({
      id: r.node.id,
      depth: r.depth,
      label: r.node.label,
      note: r.node.note || '',
      kind: r.node.kind,
      group: r.node.group || null,
      pid: r.node.pid || null,
      mb: MB(r.node.bytes),
      share: root.bytes ? r.node.bytes / root.bytes : 0,
      delta: mark ? MB(r.node.bytes - (mark.get(r.node.id) || 0)) : null,
      isNew: mark ? !mark.has(r.node.id) : false,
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
    lines[0] = `since the mark (${clock(s.mark.at)}), MB:`;
    out.since = {
      at: clock(s.mark.at),
      total: summary.footprint - before.footprint,
      groups: scalpel.GROUPS.filter((g) => summary.groups[g.key] >= 0.05 || before.groups[g.key] >= 0.05).map((g) => ({ key: g.key, label: g.label, delta: summary.groups[g.key] - before.groups[g.key] })),
      lines,
    };
  }
  return out;
}

function heapIsolates(heaps, roleOfPid) {
  return heaps.map((h) => ({
    who: `${roleOfPid.get(h.pid) || 'process'} ${h.pid}`,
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
    label: p.label,
    footprint: MB(p.footprint),
    groups: scalpel.GROUPS.filter((g) => p.groups[g.key] > 0)
      .map((g) => ({ key: g.key, label: g.label, mb: MB(p.groups[g.key]), share: p.footprint ? p.groups[g.key] / p.footprint : 0 }))
      .sort((x, y) => y.mb - x.mb),
    marked: Boolean(was),
    rows: categories.map((c, i) => ({
      category: c.category,
      name: scalpel.nameOf(c.category),
      group: scalpel.groupOf(c.category),
      groupLabel: GROUP_LABEL[scalpel.groupOf(c.category)],
      dirty: MB(c.dirty),
      share: p.footprint ? c.dirty / p.footprint : 0,
      clean: MB(c.clean),
      reclaimable: MB(c.reclaimable),
      regions: c.regions,
      delta: was ? MB(c.dirty - (was.get(c.category) || 0)) : null,
      selected: i === screen.sel,
    })),
    heaps: heapIsolates(heaps, roleOfPid),
  };
}

function heapsView(s) {
  const a = s.a;
  if (!a || !a.sample) return { isolates: [], hint: HEAPS_HINT, lines: [] };
  const roleOfPid = new Map(a.sample.processes.map((x) => [x.pid, x.role]));
  const text = scalpel.renderHeaps(a.name, { heaps: a.sample.heaps }, roleOfPid);
  return { isolates: heapIsolates(a.sample.heaps, roleOfPid), hint: a.sample.heaps.length ? null : HEAPS_HINT, lines: text ? text.split('\n') : [], sel: here(s).sel };
}

function compareView(s) {
  const { a, b } = s;
  if (!a || !b || !a.sample || !b.sample) return { names: [a ? a.name : '', b ? b.name : ''], loading: true };
  const ra = scalpel.summarize([a.sample], s.top);
  const rb = scalpel.summarize([b.sample], s.top);
  const row = (label, x, y, key = null) => ({ key, label, a: x, b: y, delta: y - x, pct: x >= 0.5 ? ((y - x) / x) * 100 : null });
  const rows = scalpel.GROUPS.filter((g) => ra.groups[g.key] >= 0.5 || rb.groups[g.key] >= 0.5).map((g) => row(g.label, ra.groups[g.key], rb.groups[g.key], g.key));
  const roles = [...new Set([...Object.keys(ra.roles), ...Object.keys(rb.roles)])]
    .map((role) => row(role, ra.roles[role] ? ra.roles[role].footprint : 0, rb.roles[role] ? rb.roles[role].footprint : 0))
    .sort((x, y) => Math.max(y.a, y.b) - Math.max(x.a, x.b));
  return {
    names: [a.name, b.name],
    processes: [ra.processes, rb.processes],
    rows,
    roles,
    total: row('total', ra.footprint, rb.footprint),
    lines: [...scalpel.renderCase(a.name, ra).split('\n'), '', ...scalpel.renderCase(b.name, rb).split('\n'), '', ...scalpel.renderSideBySide({ [a.name]: ra, [b.name]: rb }).split('\n')],
  };
}

/** What is on screen, as plain data (the window's page draws it; renderText writes it for a terminal). */
function view(s) {
  const screen = here(s);
  const v = {
    screen: screen.name,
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
  };
  if (screen.name === 'trees') v.trees = treesView(s);
  else if (screen.name === 'tree') v.tree = treeView(s);
  else if (screen.name === 'process') v.process = processView(s);
  else if (screen.name === 'heaps') v.heaps = heapsView(s);
  else if (screen.name === 'compare') v.compare = compareView(s);
  return v;
}

// ---- the terminal ----

const LABEL = 46;
const BAR = 20;
const EIGHTHS = ['', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];

/** A bar `width` characters long at its fullest, in eighths of a character. */
function bar(share, width = BAR) {
  const eighths = Math.round(clamp(share, 0, 1) * width * 8);
  return `${'█'.repeat(Math.floor(eighths / 8))}${EIGHTHS[eighths % 8]}`.padEnd(width);
}
const fit = (text, width) => (text.length > width ? `${text.slice(0, width - 1)}…` : text.padEnd(width));
const pct = (share) => `${(share * 100).toFixed(1)}%`;
const mb1 = (mb) => mb.toFixed(1);

function statusText(st, screen) {
  if (screen === 'trees') return '';
  const bits = [];
  if (st.busy) bits.push('sampling…');
  else if (st.at) bits.push(`sampled ${st.at}`);
  if (st.gone) bits.push('GONE');
  if (st.auto) bits.push(`auto ${st.every} s`);
  if (st.mark) bits.push(`mark ${st.mark}`);
  return bits.join(' · ');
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
  if (t.forCompare !== null) body.push(`compare ${t.forCompare} with:`, '');
  body.push(`     ${'kind'.padEnd(17)} ${'pid'.padStart(6)} ${'procs'.padStart(5)} ${'RSS MB'.padStart(8)}   what`);
  for (const item of t.items) {
    if (item.selected) selected = body.length;
    const what = [item.name.replace(new RegExp(` ${item.pid}$`), ''), item.label].filter(Boolean).join(' · ');
    body.push(mark(item.selected, `${String(item.n <= 9 ? item.n : ' ').padStart(2)} ${item.kindLabel.padEnd(17)} ${String(item.pid).padStart(6)} ${String(item.processes).padStart(5)} ${mb1(item.rss).padStart(8)}   ${what}`));
  }
  if (!t.items.length) body.push(t.listed ? '   nothing running worth dissecting (unbound-electron, VS Code, FrogLight, Electron, Chromium): type a pid' : '   listing…');
  if (t.promptSelected) selected = body.length;
  body.push(mark(t.promptSelected, t.typing !== null ? ` … pid: ${t.typing}▏` : ' … type a pid'));
  body.push('', '   RSS counts shared pages in each process: a quick guide; the footprint is read when a tree is opened.');
  return { body, selected };
}

function treeBody(t, cols) {
  if (t.loading) return { body: [`  sampling ${t.name}…`], selected: -1 };
  const body = [];
  if (t.tables) {
    body.push(...t.caseLines, '');
    body.push(...wrapKeys(t.groups.map((g) => [g.label, `${mb1(g.mb)} (${pct(g.share)})`]), (cols || 120) - 4), '');
    if (t.since) body.push(...t.since.lines, '');
  }
  const label = Math.max(24, Math.min(LABEL, (cols || 120) - 2 - 1 - 9 - 7 - 2 - BAR - (t.since ? 9 : 0) - 1));
  body.push(`  ${fit(`${t.pivot === 'role' ? 'by role' : 'by group'}: what`, label)} ${'MB'.padStart(9)} ${'share'.padStart(6)}  ${''.padEnd(BAR)}${t.since ? '  Δ mark'.padStart(9) : ''}`);
  let selected = -1;
  for (const r of t.rows) {
    if (r.selected) selected = body.length;
    const twisty = r.leaf ? ' ' : r.open ? '▾' : '▸';
    const text = `${'  '.repeat(r.depth)}${twisty} ${r.shortcut && r.shortcut <= 9 ? `${r.shortcut} ` : ''}${r.label}${r.note ? `  ${r.note}` : ''}`;
    const delta = t.since ? (r.isNew ? 'new' : Math.abs(r.delta) < 0.05 ? '·' : `${r.delta > 0 ? '+' : '−'}${Math.abs(r.delta).toFixed(1)}`).padStart(9) : '';
    body.push(mark(r.selected, `${fit(text, label)} ${mb1(r.mb).padStart(9)} ${pct(r.share).padStart(6)}  ${bar(r.share)}${delta}`));
  }
  if (t.gone) body.push('', '  this tree is gone: its last sample is shown');
  return { body, selected };
}

function processBody(p) {
  if (p.gone) return { body: [`  pid ${p.pid} is not in the last sample any more`], selected: -1 };
  const body = [`${p.pid} ${p.label} (${p.role}): ${mb1(p.footprint)} MB footprint, ${p.rows.length} categories`, `  ${p.groups.map((g) => `${g.label} ${mb1(g.mb)}`).join(' · ')}`, ''];
  body.push(`  ${'category'.padEnd(40)} ${'group'.padEnd(12)} ${'dirty'.padStart(8)} ${'share'.padStart(6)} ${'clean'.padStart(8)} ${'reclaim'.padStart(8)} ${'regions'.padStart(7)}${p.marked ? '  Δ mark'.padStart(9) : ''}`);
  let selected = -1;
  for (const r of p.rows) {
    if (r.selected) selected = body.length;
    const delta = p.marked ? (Math.abs(r.delta) < 0.05 ? '·' : `${r.delta > 0 ? '+' : '−'}${Math.abs(r.delta).toFixed(1)}`).padStart(9) : '';
    body.push(mark(r.selected, `${fit(r.name, 40)} ${r.groupLabel.padEnd(12)} ${mb1(r.dirty).padStart(8)} ${pct(r.share).padStart(6)} ${mb1(r.clean).padStart(8)} ${mb1(r.reclaimable).padStart(8)} ${String(r.regions).padStart(7)}${delta}`));
  }
  if (p.heaps.length) {
    body.push('', 'its V8 heaps, in memory (live), MB:');
    for (const h of p.heaps) body.push(`  ${fit(h.name, 30)} ${mb1(h.physical).padStart(7)} (${mb1(h.used)}): ${h.spaces.map((sp) => `${sp.name} ${mb1(sp.physical)}`).join(' · ')}`);
  }
  return { body, selected };
}

function heapsBody(h) {
  if (h.hint) return { body: [`  ${h.hint}`], selected: -1 };
  const body = [];
  let selected = -1;
  let n = 0;
  for (const iso of h.isolates) {
    if (n++ === h.sel) selected = body.length;
    body.push(mark(n - 1 === h.sel, `${fit(`${iso.who} · ${iso.name}`, 44)} ${mb1(iso.physical).padStart(8)} MB  (${mb1(iso.used)} live)`));
    for (const sp of iso.spaces) {
      if (n++ === h.sel) selected = body.length;
      body.push(mark(n - 1 === h.sel, `    ${fit(sp.name, 40)} ${mb1(sp.physical).padStart(8)} MB  (${mb1(sp.used)} live)  ${bar(iso.physical ? sp.physical / iso.physical : 0, 12)}`));
    }
  }
  return { body, selected };
}

/**
 * A view as a terminal's lines: a title and status, the screen's body, the keys. With `height`, the body is cut to fit
 * around its selected line; with `cols`, every line is cut to the width. A selected line starts with '› '.
 */
function renderText(v, { height = 0, cols = 0 } = {}) {
  const status = statusText(v.status, v.screen);
  const head = [`scalpel › ${v.crumbs.join(' › ')}${status ? `   ${status}` : ''}`];
  if (v.message) head.push(`  ${v.message}`);
  head.push('');
  let part = { body: [], selected: -1 };
  if (v.trees) part = treesBody(v.trees);
  else if (v.tree) part = treeBody(v.tree, cols);
  else if (v.process) part = processBody(v.process);
  else if (v.heaps) part = heapsBody(v.heaps);
  else if (v.compare) part = { body: v.compare.loading ? [`  sampling ${v.compare.names[1]}…`] : v.compare.lines, selected: -1 };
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

// ---- doing what the model asks ----

const runAsync = (file, args) =>
  new Promise((resolve) => {
    execFile(file, args, { encoding: 'utf8', maxBuffer: 1 << 26 }, (error, stdout) => resolve(typeof stdout === 'string' ? stdout : ''));
  });

async function listTrees(self = 0) {
  return findTrees(await runAsync('/bin/ps', ['-axww', '-o', 'pid=,ppid=,rss=,command=']), self);
}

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
    case 'sample':
      scalpel.collectAsync(effect.pid).then((s) => dispatch({ type: 'sample', slot: effect.slot, pid: effect.pid, sample: s, at: Date.now() }), failed('sample'));
      break;
    case 'save': {
      const text = `${JSON.stringify(effect.result, null, 2)}\n`;
      const file = path.resolve(cwd, effect.file);
      Promise.resolve(write ? write(file, text) : fs.promises.writeFile(file, text)).then((written) => written !== false && dispatch({ type: 'saved', file: typeof written === 'string' ? written : file }), failed('save'));
      break;
    }
    default:
      break;
  }
}

/** The terminal's key names, from readline's keypress. */
function keyName(str, key = {}) {
  if (key.ctrl && key.name === 'c') return 'ctrl-c';
  const names = { up: 'up', down: 'down', left: 'left', right: 'right', return: 'enter', enter: 'enter', escape: 'escape', backspace: 'backspace', delete: 'backspace', pageup: 'pageup', pagedown: 'pagedown', home: 'home', end: 'end', space: 'space' };
  if (key.name && names[key.name] && !key.ctrl && !key.meta) return names[key.name];
  return str || key.name || '';
}

/** Options of the interface: --menu (the terminal) or --window, --pid, --every, --json, --top. */
function parseMenu(argv) {
  const o = { window: null, pid: null, every: 5, json: null, top: 4 };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--menu') o.window = false;
    else if (a === '--window') o.window = true;
    else if (a === '--pid' || a === '--every' || a === '--top') {
      const n = Number(argv[++i]);
      if (!Number.isFinite(n) || n <= 0 || (a !== '--every' && !Number.isInteger(n))) throw new Error(`${a} needs a positive number`);
      o[a.slice(2)] = n;
    } else if (a === '--json') {
      if (i + 1 >= argv.length) throw new Error('--json needs a file');
      o.json = argv[++i];
    } else throw new Error(`unknown option ${a} (the interface takes --menu, --window, --pid, --every, --json, --top)`);
  }
  return o;
}

/** The interface in this terminal, in raw mode, until q; the terminal given back as it was, on Ctrl-C too. */
function runTerminal(options = {}) {
  const readline = require('node:readline');
  const { stdin, stdout } = process;
  if (!stdin.isTTY || !stdout.isTTY) throw new Error('the menu needs a terminal: run it in one, or use --pid or --case');
  let state = initial({ every: options.every, json: options.json, top: options.top, now: Date.now() });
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
  });
}

/**
 * The interface in a LilyFrame window: tools/scalpel-window on unbound-electron, its output here. Its page needs only
 * IPC and contextBridge, so a JS bridge older than unbound-electron opens it as well: the bridge check is off unless
 * UNBOUND_ELECTRON_BRIDGE_CHECK says otherwise.
 */
function openWindow(options = {}, argv = []) {
  const { spawn } = require('node:child_process');
  const launcher = path.join(__dirname, '..', 'bin', 'unbound-electron.js');
  const args = argv.filter((a) => a !== '--window');
  const env = { UNBOUND_ELECTRON_QUIET: '1', UNBOUND_ELECTRON_BRIDGE_CHECK: '0', ...process.env };
  const child = spawn(process.execPath, [launcher, path.join(__dirname, 'scalpel-window'), ...args], { stdio: 'inherit', env });
  return new Promise((resolve) => child.on('exit', (code) => resolve((process.exitCode = code || 0))));
}

/** Whether a LilyFrame window can open here: FrogLight, the engine (macOS) and the JS bridge found. */
function windowMissing() {
  const { froglightPath, enginePath, bridgePath } = require('../lib/froglight.cjs');
  return [!froglightPath() && 'FrogLight', process.platform === 'darwin' && !enginePath() && 'the engine', !bridgePath() && 'the JS bridge'].filter(Boolean);
}

module.exports = {
  EVERY,
  findTrees,
  bundleOf,
  buildTree,
  flatten,
  bytesById,
  initial,
  update,
  view,
  renderText,
  bar,
  clock,
  keyName,
  parseMenu,
  perform,
  listTrees,
  runTerminal,
  openWindow,
  windowMissing,
};
