'use strict';
// scalpel v2's shared part (one project for every target, LILYFRAME_ONE_PROJECT_PLAN.md §5 "shared/"): what a pane's
// view says, put in words and figures for the window's logic (scalpel-window-v2/logic.flet), which only lays it out.
// The model (scalpel-ui.cjs) and the process reading (scalpel-proc.cjs) stay where they are, the "server": the window
// asks them through two texts only, an action going in (`inputOf`) and a shaped view coming out (`shape`), so that the
// transport between them can be the local one (unbound-electron's IPC, today) or a remote one (HTTP or a WebSocket, for
// the web) without either side changing.
//
// A shaped text is lines (`\n`), each a record: its kind, then its fields, separated by tabs. A field never holds a tab
// or a line break (they become spaces): the logic splits without unescaping. Every word is already in the view's
// language and every figure formatted (megabytes, shares, colours' CSS variables): the logic writes no number.
//
// The records: see `shape` (a pane's view), `tilesText` (the panes' places), `langText` (the window's words) and the
// README of scalpel-window-v2.
const i18n = require('./scalpel-i18n.cjs');
const tiles = require('./scalpel-tiles.cjs');

/** A field: no tab, no line break, no carriage return (spaces in their place); null and undefined empty. */
const f = (v) => String(v ?? '').replace(/[\t\n\r]/g, ' ');
/** A record: its kind and its fields. */
const rec = (...parts) => parts.map(f).join('\t');
const b = (v) => (v ? '1' : '0');

const mb = (v) => (v >= 100 ? v.toFixed(0) : v.toFixed(1));
const mb1 = (v) => v.toFixed(1);
const pct = (share) => `${(share * 100).toFixed(1)}%`;
const width = (share, digits) => `${(Math.min(1, Math.max(0, share)) * 100).toFixed(digits)}%`;
const color = (group) => (group ? `var(--g-${group})` : 'var(--accent)');
const kindColor = (kind) => `var(--k-${kind === 'unbound-electron' ? 'unbound' : kind})`;
const PARTS = ['native', 'js', 'dom', 'graphics', 'files', 'stacks', 'tables', 'code', 'other'];
const tagClass = (t) => (t === 'native' ? 'native' : t === 'self' ? 'self' : /bridge/.test(t) ? 'bridge' : '');

/** A difference as v1's delta() draws it: [class, text] ('' when none). */
function delta(v, isNew) {
  if (isNew) return ['delta up', i18n.tr('new')];
  if (v === null || v === undefined) return ['', ''];
  if (Math.abs(v) < 0.05) return ['faint', '·'];
  return [`delta ${v > 0 ? 'up' : 'down'}`, `${v > 0 ? '+' : '−'}${Math.abs(v).toFixed(1)}`];
}
function deltaOf(r) {
  if (r.deltaText === null || r.deltaText === undefined) return ['', ''];
  if (r.isNew) return ['delta up', i18n.tr('new')];
  if (r.deltaText === '·') return ['faint', '·'];
  return [`delta ${r.delta > 0 ? 'up' : 'down'}`, r.deltaText];
}

/** A small graph's record: its slots' heights (CSS), 'e' empty, 'n' not measured. */
function spark(sp, slots = 24) {
  const heights = sp ? sp.heights.slice(-slots) : [];
  const out = Array(slots - heights.length).fill('e');
  for (const h of heights) out.push(h === null ? 'n' : `${Math.max(6, h * 100).toFixed(1)}%`);
  return [out.join(' '), sp ? i18n.tr('drawn from {low} to {high}; now {last}', sp) : ''];
}

/** A text with one {n} split around it: [before, n, after] (the logic puts the number in bold). */
function around(text, n) {
  const at = text.indexOf('\u0000');
  return at < 0 ? [text, '', ''] : [text.slice(0, at), String(n), text.slice(at + 1)];
}

const HINT_KEYS = { '↑': 'up', '↓': 'down', '←': 'left', '→': 'right', '⏎': 'enter', esc: 'escape', space: 'space', '−': '-' };

/** The toolbar's records (v1's drawTools): `tool key label on disabled class kbd title tag`, `stepper text`, `seg …`, `gap grow`, `note text`, `save title`. */
function toolsOf(v) {
  const tr = i18n.tr;
  const t = [];
  const tool = (key, label, { on = false, disabled = false, cls = '', kbd = key, title = '', tag = '' } = {}) => t.push(rec('tool', key, label, b(on), b(disabled), cls, kbd, title, tag));
  const save = () => t.push(rec('save', tr('Save JSON')));
  const offers = (key) => v.keys.some(([k]) => k === key);
  const unboundChip = (on) => tool('x', tr('Unbound'), { disabled: !on, title: tr('Start it again on unbound-electron, beside itself (experimental)'), tag: tr('exp') });
  const unboundTool = (on) => tool('x', tr('Run on unbound-electron'), { disabled: !on, tag: tr('experimental') });
  const seg = (pivot, measure) => t.push(rec('seg', pivot === 'role' ? '' : 'g', b(pivot === 'role'), tr('By role'), pivot === 'group' ? '' : 'g', b(pivot === 'group'), measure === 'memory' ? tr('By group') : tr('By part')));
  if (v.screen === 'trees') {
    tool('r', tr('List again'));
    tool('s', v.trees.forCompare === null ? tr('Pick processes') : tr('Pick processes to compare'));
    const sel = v.trees.items.find((it) => it.selected);
    if (v.trees.forCompare === null) unboundTool(sel && sel.unbound);
  } else if (v.screen === 'pick') {
    const p = v.pick;
    const n = p.picked.count;
    const what = n ? (p.forCompare !== null ? tr('Compare with the {n} picked', { n }) : tr('Open the {n} picked', { n })) : p.forCompare !== null ? tr('Compare with this one') : tr('Open this one');
    tool('enter', what, { disabled: !(n || p.rows.length), cls: 'primary', kbd: '⏎' });
    const all = p.rows.length > 0 && p.rows.every((r) => r.ticked);
    tool('a', all ? tr('Untick all shown') : tr('Tick all shown'), { disabled: !p.rows.length });
    tool('r', tr('List again'));
  } else if (v.screen === 'unbound') {
    const u = v.unbound;
    t.push(rec('note', tr('Starting an Electron app again on unbound-electron, beside itself')));
    t.push(rec('gap', '1'));
    if (u.settings.changed) tool('0', tr('Defaults'));
    const onText = u.settings.texts.some((x) => x.selected);
    tool(onText ? 'x' : 'enter', tr('Start on unbound-electron'), { disabled: !u.ready, cls: 'primary', kbd: onText ? 'x' : '⏎' });
  } else if (v.screen === 'split') {
    const st = v.status;
    const a = v.split.panes[0].tree;
    tool('r', tr('Sample both'));
    tool('a', tr('Auto'), { on: st.auto });
    save();
    t.push(rec('gap', ''));
    if (!a.loading) seg(a.pivot, a.measure);
    tool('w', tr('Table'));
  } else {
    const st = v.status;
    tool('r', v.screen === 'compare' ? tr('Sample both') : tr('Sample'));
    if (v.screen === 'compare' && v.compare.unbound) tool('a', tr('Auto'), { on: st.auto });
    if (v.screen === 'compare' && offers('w')) tool('w', tr('Split view'));
    if (v.screen !== 'compare') {
      tool('a', tr('Auto'), { on: st.auto, disabled: st.gone });
      t.push(rec('stepper', `${st.every} s`));
      tool('m', st.mark ? tr('Mark again') : tr('Mark'));
      if (st.mark) tool('u', tr('Unmark'));
    }
    if (v.screen === 'tree' && v.tree && !v.tree.loading) {
      const sel = v.tree.rows.find((r) => r.selected);
      tool('i', tr('Process'), { disabled: !(sel && (sel.pid || sel.kind === 'role')) });
      tool('h', tr('V8 heaps'), { disabled: !v.tree.heaps });
      if (v.tree.framesOffered) tool('f', tr('Frames'));
      tool('c', tr('Compare'));
      if (v.tree.unbound) unboundChip(!st.gone);
    }
    save();
    if (v.screen === 'tree' && v.tree && !v.tree.loading) {
      t.push(rec('gap', ''));
      seg(v.tree.pivot, v.tree.measure);
      if (v.tree.measure === 'memory') tool('t', tr('Tables'), { on: v.tree.tables });
    }
  }
  return t;
}

/** The footer's hints (v1's drawFoot and drawHint): `hint key shown what` (one key), `hints what` then `hk key shown` / `kb shown` (several). */
function hintsOf(v, toolKeys, single) {
  const out = [];
  const keys = v.keys.filter(([k]) => k !== 'L' && !k.split(' ').every((one) => toolKeys.has(one === '−' ? '-' : one === '⏎' ? 'enter' : one)));
  for (const [k, what] of keys) {
    const parts = k
      .split(' ')
      .flatMap((part) => (/^[↑↓←→]+$/.test(part) ? [...part] : [part]))
      .map((shown) => ({ shown, key: HINT_KEYS[shown] || (shown.length === 1 ? shown : null) }));
    if (parts.length === 1 && parts[0].key) out.push(rec('hint', parts[0].key, k, what));
    else {
      out.push(rec('hints', what));
      for (const x of parts) out.push(x.key ? rec('hk', x.key, x.shown) : rec('kb', x.shown));
    }
  }
  if (!single) {
    const tr = i18n.tr;
    out.push(rec('hints', tr('another pane')), rec('kb', '⌥'), rec('kb', '←↑↓→'));
    out.push(rec('hints', tr('size')), rec('kb', '⌥⇧'), rec('kb', '←↑↓→'));
    out.push(rec('hints', tr('drag to move')), rec('kb', '⌃'));
  }
  return out;
}

/** The trees' list (v1's drawTrees). */
function treesOf(t) {
  const tr = i18n.tr;
  const out = [];
  const none = t.listed ? tr('Nothing running worth dissecting: no unbound-electron, VS Code, FrogLight or Electron app. Type a pid below.') : tr('Listing the processes…');
  const title = t.forCompare !== null ? tr('Compare {name} with…', { name: t.forCompare }) : tr('Running trees');
  const sub = `${tr('Memory: the footprint without GPU memory; in gold, with it (the same RAM on a Mac)')}${t.cpu ? ` · ${tr("CPU: ps's recent average, 100% is one core")}` : ''}`;
  out.push(rec('trees', title, sub, b(t.cpu), none, tr('Or a pid:'), t.typing || '', b(t.promptSelected), tr('Open')));
  for (const it of t.items) {
    const cls = `item${it.selected ? ' sel' : ''}${it.self ? ' self' : ''}${it.unbound ? ' has-go' : ''}`;
    const [pre, n, post] = around(i18n.trn(it.processes, '{n} process', '{n} processes', { n: '\u0000' }), it.processes);
    const memory = it.ram === null || it.ram === undefined ? ['rss', `${mb(it.rss)} MB`, 'RSS', ''] : ['whole', `${mb(it.ram)} MB`, `(${mb(it.total)})`, tr('With GPU memory')];
    out.push(
      rec(
        'item', it.index, cls, it.n <= 9 ? it.n : '', kindColor(it.kind === 'froglight' && !it.native ? 'unbound-electron' : it.kind), it.kindLabel, it.name, it.label, pre, n, post,
        it.cpu === null || it.cpu === undefined ? '–' : `${it.cpu.toFixed(1)}%`, ...memory,
        it.unbound ? tr('Unbound') : '', tr('Start it again on unbound-electron, beside itself (experimental)'), tr('exp'),
      ),
    );
    for (const tag of it.tags || []) out.push(rec('tag', tagClass(tag), tr(tag)));
  }
  return out;
}

/** A tree's screen (v1's drawTree, measuresBar, summaryCard, sinceCard, roleTableCard, measureCard, framesCard). */
function treeOf(t, lang) {
  const tr = i18n.tr;
  const out = [];
  if (t.loading) {
    out.push(rec('loading', tr('Sampling {name}: one footprint call per process…', { name: t.name })));
    return out;
  }
  const memory = t.measure === 'memory';
  for (const m of t.measures) {
    const cls = `measure${m.selected ? ' on' : ''}${m.measured ? '' : ' off'}${m.whole ? ' with-whole' : ''}`;
    const title = m.measured ? tr('Size the tree by {measure}', { measure: lang === 'de' ? m.label : m.label.toLowerCase() }) : tr('Not measured in this sample: macOS only, and only for your own processes');
    out.push(rec('measure', m.key, cls, title, m.label, m.text, m.whole || '', ...spark(m.spark)));
  }
  if (t.about) out.push(rec('about', t.measures.find((m) => m.selected).label, i18n.colon(), t.about));
  // The summary: its total, what it is, its stack and legend, its trend.
  const procs = i18n.trn(t.processes, '{n} process', '{n} processes');
  const footprint = t.whole === null ? tr('footprint of {procs}', { procs }) : tr('footprint of {procs} without GPU memory; in gold, with it', { procs });
  const what = `${memory ? footprint : procs}${t.label ? ` · ${t.label}` : ''}`;
  const badge = t.tags && t.tags.length ? kindColor(t.kind === 'froglight' && !t.tags.includes('native') && !t.tags.includes('self') ? 'unbound-electron' : t.kind) : '';
  if (memory) {
    out.push(rec('summary', mb1(t.ram), 'MB', t.whole === null || t.whole === undefined ? '' : `(${mb1(t.whole)})`, tr('With GPU memory'), what, badge, t.kindLabel));
    for (const g of t.groups) out.push(rec('stack', width(g.share, 3), color(g.key), g.label));
    for (const g of [...t.groups].sort((x, y) => y.mb - x.mb)) out.push(rec('legend', color(g.key), g.label, mb1(g.mb), pct(g.share)));
  } else {
    const top = t.rows.filter((r) => r.depth === 1);
    out.push(rec('summary', t.totalText, t.unit === 'MB' ? 'MB' : '', '', '', what, badge, t.kindLabel));
    top.forEach((r, i) => out.push(rec('stack', width(r.share, 3), `var(--g-${PARTS[i % PARTS.length]})`, r.label)));
    top.forEach((r, i) => out.push(rec('legend', `var(--g-${PARTS[i % PARTS.length]})`, r.label, r.text, pct(r.share))));
    if (t.machine) out.push(rec('machine', t.machine));
    if (!t.measured) out.push(rec('machine', tr('Not measured in this sample: macOS gives it only for your own processes, and only on macOS.')));
  }
  if (badge) for (const tag of t.tags) out.push(rec('stag', tagClass(tag), tr(tag)));
  if (t.trend) {
    if (!t.trend.spark) out.push(rec('trend', tr('How it went'), '', t.trend.hint));
    else out.push(rec('trend', tr('How it went'), t.trend.spark.last, '', ...spark(t.trend.spark, 60), t.trend.span, `${t.trend.spark.low} – ${t.trend.spark.high}`, tr('now')));
  }
  if (memory && t.since) {
    out.push(rec('since', tr('Since the mark'), t.since.at, tr('total'), ...delta(t.since.total), tr('no group moved by 0.05 MB or more')));
    for (const g of t.since.groups.filter((x) => Math.abs(x.delta) >= 0.05)) out.push(rec('sincegroup', color(g.key), g.label, ...delta(g.delta)));
  }
  if (memory && t.tables) {
    out.push(rec('table', tr('By role and group'), tr('role'), tr('total')));
    for (const g of t.table.groups) out.push(rec('tgroup', color(g.key), g.label));
    for (const r of [...t.table.rows.map((x) => [x, '']), [t.table.all, 'all']]) {
      out.push(rec('trow', r[1], r[0].role, r[0].count, mb(r[0].total)));
      for (const v of r[0].values) out.push(rec('tcell', v < 0.5 ? '·' : mb(v), b(v < 0.5)));
    }
  }
  if (t.windows && t.windows.length) out.push(rec('frames', tr('Frames'), t.windows.length === 1 ? tr('what its FrogLight window says it draws, over the last two seconds') : tr('what its FrogLight windows say they draw, over the last two seconds'), tr('Open')));
  // The rows.
  const marked = t.rows.some((r) => r.deltaText !== null && r.deltaText !== undefined);
  const trends = t.rows.some((r) => r.spark);
  const PALETTE = new Map(t.rows.filter((r) => r.depth === 1).map((r, i) => [r.id, `var(--g-${PARTS[i % PARTS.length]})`]));
  const barColor = (r) => (memory ? color(r.group) : PALETTE.get(r.id) || PALETTE.get(r.id.split('/')[0]) || 'var(--accent)');
  const heading = tr(memory ? (t.pivot === 'role' ? 'By role, process, group and category' : 'By group, category and process') : t.pivot === 'role' ? 'By role, process and part' : 'By part and process');
  out.push(rec('rows', heading, memory ? 'col-mb' : 'col-val', memory ? 'MB' : t.unit, tr('share'), trends ? tr('how it went') : '', marked ? `Δ ${tr('mark')}` : '', memory ? 'col-delta' : 'col-val'));
  for (const r of t.rows) {
    const [dcls, dtext] = memory ? delta(r.delta, r.isNew) : deltaOf(r);
    out.push(
      rec(
        'row', r.id, `row k-${r.kind}${r.selected ? ' sel' : ''}`, r.pid || '', `${r.depth * 18}px`, r.leaf ? '' : r.open ? '▾' : '▸',
        r.shortcut && r.shortcut <= 9 ? r.shortcut : '', r.label, r.note || '', memory ? mb1(r.mb) : r.text, pct(r.share), width(r.share, 2), barColor(r),
        trends ? (r.spark ? spark(r.spark)[0] : '-') : '', r.spark ? spark(r.spark)[1] : '', marked ? dcls : '-', dtext,
      ),
    );
  }
  if (t.gone) out.push(rec('empty', tr('This tree is gone: its last sample is shown.')));
  if (t.picked && t.picked.read < t.picked.asked) out.push(rec('empty', tr('{read} of the {asked} processes picked were read: the others are gone, or footprint may not read them (only your own processes).', t.picked)));
  return out;
}

/**
 * A pane's view as the logic reads it: `view pane seq screen`, `title`, `crumb i text last`, `back depth title`,
 * `pill class text dot`, `message text`, the toolbar's records, the footer's hints (when it has the keys), then its
 * screen's records (`todo screen` for a screen the logic does not lay out yet).
 */
/** The glow behind the bar (v1's drawGlow): one colour from the left, or two, the second's from the right; '' none. */
const tintColor = (name) => (name === 'accent' ? 'var(--accent)' : name === 'warn' ? 'var(--warn)' : kindColor(name || 'pid'));
function glowOf(tint) {
  const colors = (tint || []).map(tintColor);
  if (colors.length > 1) return `linear-gradient(100deg, ${colors[0]} 0%, transparent 46%, transparent 54%, ${colors[1]} 100%)`;
  return colors.length ? `linear-gradient(100deg, ${colors[0]} 0%, transparent 62%)` : '';
}

function shape(pane, v, { seq = 0, single = true } = {}) {
  return i18n.within(v.lang, () => {
    const tr = i18n.tr;
    const out = [rec('view', pane, seq, v.screen)];
    out.push(rec('title', `Scalpel — ${v.crumbs[v.crumbs.length - 1] || tr('running trees')}`));
    out.push(rec('glow', glowOf(v.tint)));
    const n = v.crumbs.length;
    if (n > 1) out.push(rec('back', n - 2, tr('Back to {name} (q)', { name: v.crumbs[n - 2] })));
    v.crumbs.forEach((c, i) => out.push(rec('crumb', i, c, b(i === n - 1))));
    const st = v.status;
    if (st.busy) out.push(rec('pill', 'pill live busy', tr('sampling'), '1'));
    else if (st.at && v.screen !== 'trees') out.push(rec('pill', 'pill', tr('sampled {at}', { at: st.at }), '0'));
    if (st.gone) out.push(rec('pill', 'pill gone', tr('gone'), '0'));
    if (st.auto && v.screen !== 'trees') out.push(rec('pill', 'pill live', tr('every {n} s', { n: st.every }), '1'));
    if (st.mark && v.screen !== 'trees') out.push(rec('pill', 'pill mark', tr('mark {at}', { at: st.mark }), '0'));
    const noted = v.compare && v.compare.unbound && v.compare.unbound.note && v.compare.unbound.note === v.message;
    if (v.message && !noted) out.push(rec('message', v.message));
    // (Whether a test may report this view: not while sampling, nor before the list is read.)
    out.push(rec('settled', b(!st.busy && !(v.trees && !v.trees.listed))));
    const tools = toolsOf(v);
    out.push(...tools);
    // (v1's footer leaves out the keys of every button on the toolbar, data-key: its tools, the save button, the
    // stepper's - and +, the pivot's g.)
    const toolKeys = new Set();
    for (const x of tools) {
      const [kind, ...r] = x.split('\t');
      if (kind === 'tool') toolKeys.add(r[0]);
      else if (kind === 'save') toolKeys.add('s');
      else if (kind === 'stepper') ['-', '+'].forEach((k) => toolKeys.add(k));
      else if (kind === 'seg') [r[0], r[3]].forEach((k) => toolKeys.add(k));
    }
    out.push(...hintsOf(v, toolKeys, single));
    if (v.trees) out.push(...treesOf(v.trees));
    else if (v.tree) out.push(...treeOf(v.tree, v.lang));
    else out.push(rec('todo', v.screen, tr('Not laid out by scalpel v2 yet: open this screen in the v1 window (without --v2).')));
    return out.join('\n');
  });
}

/** The window's words the logic says itself, in a language (`lang code`, `langs code name`…, `w key text`…). */
const WORDS = ['Auto', 'Light', 'Dark', "The window's theme (d)", "The interface's language (L)", 'Split side by side', 'Split one above the other', 'Close this pane', 'Drag to move this pane (or ⌃ and drag anywhere in it)', 'the next one, from the keyboard'];
function langText(lang) {
  return i18n.within(lang, () => [rec('lang', i18n.langOf(lang)), ...i18n.LANGS.map((c) => rec('langs', c, i18n.NAMES[c])), ...WORDS.map((w) => rec('w', w, i18n.tr(w)))].join('\n'));
}

// The panes' places (v1's layoutTiles): in the tiling's box, its gaps in pixels and its shares of the box as CSS
// percentages (calc), so that the page needs no size to place them; the size classes (narrow, compact, tiny, short) from
// the window's size the logic reports (`W` its width, the box's; `H` its height, the box's less the bar and footer, about).
const GAP_OUT = 8;
const GAP_IN = 8;
const BARS = 112;
function tilesText(t, W, H) {
  const out = [rec('tiles', t.focused, b(t.panes.length <= 1), b(W < 600), b(W < 400))];
  const sizeCls = (w, h) => [w < 820 ? 'narrow' : '', w < 600 ? 'compact' : '', w < 400 ? 'tiny' : '', h < 440 ? 'short' : ''].filter(Boolean).join(' ');
  const boxH = H - BARS;
  if (t.panes.length <= 1) {
    for (const id of t.panes) out.push(rec('pane', id, 'left:0px;top:0px;width:100%;height:100%', sizeCls(W, boxH)));
    return out.join('\n');
  }
  const E = 1e-6;
  const n = (v) => +v.toFixed(5);
  // An edge at share `v` of the inner box (the box less GAP_OUT each side), moved half a gap off a neighbour.
  const edge = (v, inward) => `calc(${GAP_OUT + inward}px + ${n(v * 100)}% - ${n(v * 2 * GAP_OUT)}px)`;
  for (const [id, r] of tiles.rects(t.tree)) {
    const l = r.x > E ? GAP_IN / 2 : 0;
    const tp = r.y > E ? GAP_IN / 2 : 0;
    const rt = r.x + r.w < 1 - E ? GAP_IN / 2 : 0;
    const bt = r.y + r.h < 1 - E ? GAP_IN / 2 : 0;
    const w = `calc(${n(r.w * 100)}% - ${n(r.w * 2 * GAP_OUT + l + rt)}px)`;
    const h = `calc(${n(r.h * 100)}% - ${n(r.h * 2 * GAP_OUT + tp + bt)}px)`;
    const px = (share, total) => share * (total - 2 * GAP_OUT);
    out.push(rec('pane', id, `left:${edge(r.x, l)};top:${edge(r.y, tp)};width:${w};height:${h}`, sizeCls(px(r.w, W) - l - rt, px(r.h, boxH) - tp - bt)));
  }
  return out.join('\n');
}

/**
 * The model's input an action of the logic's names (the request half of the contract): `key <name>` a key, `pick <i>`,
 * `measure <key>`, `back <depth>`, `toggle <id>`, `process <pid>`, `unbound <i>`, `open <pid>`, `lang <code>`; null for
 * an action it does not know.
 */
function inputOf(action) {
  const at = action.indexOf(' ');
  const verb = at < 0 ? action : action.slice(0, at);
  const arg = at < 0 ? '' : action.slice(at + 1);
  const int = () => (/^\d+$/.test(arg) ? Number(arg) : null);
  switch (verb) {
    case 'key':
      return arg || null;
    case 'pick':
      return int() === null ? null : { type: 'pick', index: int() };
    case 'unbound':
      return int() === null ? null : { type: 'unbound', index: int() };
    case 'back':
      return int() === null ? null : { type: 'back', depth: int() };
    case 'process':
      return int() === null ? null : { type: 'process', pid: int() };
    case 'open':
      return int() === null || int() === 0 ? null : { type: 'open', pid: int() };
    case 'measure':
      return { type: 'measure', key: arg };
    case 'toggle':
      return { type: 'toggle', id: arg };
    case 'lang':
      return { type: 'lang', lang: arg };
    default:
      return null;
  }
}

module.exports = { shape, langText, tilesText, inputOf, field: f };
