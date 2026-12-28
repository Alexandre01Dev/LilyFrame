// The inspector's UI (docs/inspector.md). It knows nothing of its host: it sends the protocol's requests and draws
// the answers. In FrogLight the host takes the requests from `__lilyInspectorOutbox` and hands the answers and its
// events to `__lilyInspectorReceive`, once a frame.
(() => {
  'use strict';

  // The transport.

  const outbox = [];
  const waiting = new Map();
  const handlers = new Map();
  // (From anywhere: the UI started again on another page does not take an answer to the one before for its own.)
  let nextId = 1 + Math.floor(Math.random() * 1e9);

  function rpc(op, args) {
    const id = nextId++;
    outbox.push(Object.assign({ id, op }, args || {}));
    return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
  }

  function on(event, f) {
    if (!handlers.has(event)) handlers.set(event, []);
    handlers.get(event).push(f);
  }

  function emit(event, data) {
    for (const f of handlers.get(event) || []) {
      try { f(data); } catch (e) { console.error(e); }
    }
  }

  Object.defineProperty(globalThis, '__lilyInspectorOutbox', {
    value: () => {
      if (!outbox.length) return '';
      const text = JSON.stringify(outbox);
      outbox.length = 0;
      return text;
    },
  });

  Object.defineProperty(globalThis, '__lilyInspectorReceive', {
    value: (text) => { // NOSONAR: the host reads the call's answer as a string; this one has nothing to say
      let list;
      try { list = JSON.parse(text); } catch (e) { return ''; }
      for (const m of Array.isArray(list) ? list : [list]) {
        if (m.event) { emit(m.event, m); continue; }
        const w = waiting.get(m.id);
        if (!w) continue;
        waiting.delete(m.id);
        if ('error' in m) w.reject(new Error(m.error)); else w.resolve(m.result);
      }
      return '';
    },
  });

  // Helpers.

  const $ = (sel, root) => (root || document).querySelector(sel);
  const $$ = (sel, root) => Array.from((root || document).querySelectorAll(sel));
  const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const num = (v) => (Math.round(v * 100) / 100).toString();
  const group = (n) => String(Math.round(n)).replace(/\B(?=(\d{3})+(?!\d))/g, ' ');

  let toastTimer = 0;
  function toast(message) {
    let t = $('.toast');
    if (!t) {
      t = document.createElement('div');
      t.className = 'toast';
      document.body.appendChild(t);
    }
    t.textContent = message;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => t.remove(), 3500);
  }

  const fail = (e) => toast(e && e.message ? e.message : String(e));

  // State.

  const state = {
    kind: 'page',
    // A retained document an application draws itself (hello.document): read-only, without style sheets.
    document: false,
    features: [],
    rootId: null,
    nodes: new Map(), // id → { row, children: [ids] | null, parent, depth }
    expanded: new Set(),
    selected: null,
    description: null,
    filter: '',
    styleFilter: '',
    computedFilter: '',
    offClasses: new Map(), // node → Set of classes switched off here, to switch back on
    tab: 'styles',
    view: 'elements',
    paint: null,
    consoleFrom: 0,
    consoleErrors: 0,
    history: [],
    historyAt: 0,
    changes: [],
    dock: 'right',
    // The side it was docked at before it went to a window of its own (where Cmd+Shift+D brings it back).
    docked: 'right',
    found: new Set(),
  };

  const has = (f) => state.features.includes(f);

  // What the inspector remembers from one opening to the next: the side pane's tab, the panel, the splitter, the dock
  // side. The host keeps it when it can ("prefs": it outlives this page and follows the inspector into its own
  // window); else this page's storage, which may be missing or refused: then nothing is remembered.
  const PREFS = 'lily-inspector';
  const prefs = (() => {
    try { return JSON.parse(localStorage.getItem(PREFS) || '{}') || {}; } catch (e) { return {}; }
  })();
  function remember(key, value) {
    if (prefs[key] === value) return;
    prefs[key] = value;
    if (has('prefs')) { rpc('prefs.set', { key, value }).catch(() => { /* not remembered */ }); return; }
    try { localStorage.setItem(PREFS, JSON.stringify(prefs)); } catch (e) { /* not remembered */ }
  }

  // The sliding line under the tab shown (both strips). Placed once the layout has measured the tabs; until then, the
  // tab's own border shows the same line.
  function placeInk(nav) {
    const ink = nav && $('.ink', nav);
    const on = nav && $('button.on', nav);
    if (!ink || !on) return;
    const a = on.getBoundingClientRect();
    const b = nav.getBoundingClientRect();
    if (!a.width) return;
    ink.style.left = `${a.left - b.left + nav.scrollLeft}px`;
    ink.style.width = `${a.width}px`;
    nav.classList.add('has-ink');
  }
  function placeInks() {
    fitViews();
    placeInk($('#views'));
    placeInk($('#tabs'));
    for (const nav of $$('.view.on .tabstrip')) placeInk(nav);
  }

  // When the bar has no room for every panel's name, the panels not shown keep only their icon (their name in the
  // tooltip), as DevTools folds its panels into ». Measured with the names first: the bar may have grown since.
  function fitViews() {
    const bar = $('.bar');
    const nav = $('#views');
    if (!bar || !nav) return;
    // Measured by the bar's last piece, past its right edge or not (what overflows a flex row is not in scrollWidth
    // everywhere).
    const over = () => {
      const last = bar.lastElementChild;
      return !!last && last.getBoundingClientRect().right > bar.getBoundingClientRect().right + 1;
    };
    nav.classList.remove('compact', 'tight');
    if (over()) nav.classList.add('compact');
    if (over()) nav.classList.add('tight');
  }

  // The tree.

  const tree = $('#tree');

  function store(parent, rows) {
    const depth = parent === null ? 0 : (state.nodes.get(parent) ? state.nodes.get(parent).depth + 1 : 0);
    const ids = [];
    for (const row of rows) {
      const old = state.nodes.get(row.node);
      state.nodes.set(row.node, { row, children: old ? old.children : null, parent, depth });
      ids.push(row.node);
    }
    if (parent !== null) {
      const p = state.nodes.get(parent);
      if (p) p.children = ids;
    }
    return ids;
  }

  async function loadChildren(id) {
    const rows = await rpc('tree.children', { node: id });
    return store(id, rows);
  }

  async function loadRoot() {
    const root = await rpc('tree.root');
    state.rootId = root.node;
    state.nodes.set(root.node, { row: { node: root.node, kind: 'document', children: root.children.length }, children: null, parent: null, depth: -1 });
    store(root.node, root.children);
    // The document's element and its body open, as a browser's inspector opens them.
    for (const id of state.nodes.get(root.node).children) {
      const n = state.nodes.get(id);
      if (n.row.kind === 'element' && n.row.children > 0) {
        state.expanded.add(id);
        const kids = await loadChildren(id);
        for (const k of kids) {
          const c = state.nodes.get(k);
          if (c.row.tag === 'body') state.bodyId = k;
          if (c.row.tag === 'body' && c.row.children > 0) {
            state.expanded.add(k);
            await loadChildren(k);
          }
        }
      }
    }
  }

  function visibleRows() {
    const out = [];
    const walk = (id) => {
      const n = state.nodes.get(id);
      if (!n || !n.children) return;
      for (const c of n.children) {
        out.push(c);
        if (state.expanded.has(c)) walk(c);
      }
    };
    if (state.rootId) walk(state.rootId);
    return out;
  }

  function attrsMarkup(attrs) {
    let s = '';
    for (const [k, v] of attrs || []) {
      // (What the host marks the document with for its own styles: not the page's, left out of the tree.)
      if (k.startsWith('data-lily-')) continue;
      s += ` <span class="an">${esc(k)}</span>`;
      if (v !== '') s += `<span class="punct">="</span><span class="av">${esc(v)}</span><span class="punct">"</span>`;
    }
    return s;
  }

  function matches(row) {
    const f = state.filter.trim().toLowerCase();
    if (!f || row.kind !== 'element') return false;
    if ((row.tag || '').toLowerCase() === f.replace(/^</, '')) return true;
    for (const [k, v] of row.attrs || []) {
      if (k === 'id' && ('#' + v).toLowerCase() === f) return true;
      if (k === 'class' && v.split(/\s+/).some((c) => ('.' + c).toLowerCase() === f || c.toLowerCase() === f)) return true;
    }
    return false;
  }

  const EYE = '<svg viewBox="0 0 16 16" width="13" height="13"><path d="M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="8" cy="8" r="2" fill="currentColor"/><path d="M3 13L13 3" stroke="currentColor" stroke-width="1.2"/></svg>';
  const BIN = '<svg viewBox="0 0 16 16" width="13" height="13"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>';

  function rowMarkup(id) {
    const n = state.nodes.get(id);
    const r = n.row;
    const pad = 4 + n.depth * 14;
    const sel = id === state.selected ? ' sel' : '';
    const gone = r.shown === false ? ' gone' : '';
    const match = state.found.has(id) ? ' match' : '';
    let twisty = '<span class="twisty"></span>';
    if (r.children > 0) twisty = `<span class="twisty" data-twisty>${state.expanded.has(id) ? '▼' : '▶'}</span>`;
    let markup;
    if (r.kind === 'text') {
      markup = `<span class="punct">"</span><span class="txt">${esc(r.text)}</span><span class="punct">"</span>`;
    } else {
      const tag = esc(r.tag || '');
      markup = `<span class="punct">&lt;</span><span class="tagname">${tag}</span>${attrsMarkup(r.attrs)}<span class="punct">&gt;</span>`;
      if (r.text !== undefined) markup += `<span class="txt">${esc(r.text)}</span>`;
      if (r.children > 0 && !state.expanded.has(id)) markup += '<span class="punct">…</span>';
      if (r.children === 0 || !state.expanded.has(id)) markup += `<span class="punct">&lt;/</span><span class="tagname">${tag}</span><span class="punct">&gt;</span>`;
    }
    const tools = has('edit') && r.kind === 'element'
      ? `<span class="row-tools"><button data-hide title="Hide (H)">${EYE}</button><button data-remove title="Remove (Delete)">${BIN}</button></span>`
      : '';
    return `<div class="row${sel}${gone}${match}" data-node="${id}" style="padding-left:${pad}px">${twisty}<span class="markup">${markup}</span>${tools}</div>`;
  }

  function renderTree() {
    const rows = visibleRows();
    if (!rows.length) {
      tree.innerHTML = `<div class="empty">${state.rootId ? 'The page is empty.' : 'Waiting for the page…'}</div>`;
      return;
    }
    tree.innerHTML = rows.map(rowMarkup).join('');
  }

  function markSelected() {
    for (const r of $$('.row.sel', tree)) r.classList.remove('sel');
    const r = state.selected && tree.querySelector(`.row[data-node="${state.selected}"]`);
    if (r) r.classList.add('sel');
  }

  function scrollToRow(id) {
    const rows = visibleRows();
    const at = rows.indexOf(id);
    if (at < 0) return;
    const top = 4 + at * 20;
    if (top < tree.scrollTop + 20 || top > tree.scrollTop + tree.clientHeight - 40) {
      tree.scrollTop = Math.max(0, top - tree.clientHeight / 3);
    }
  }

  async function reveal(id) {
    const path = await rpc('tree.path', { node: id });
    for (const a of path.slice(0, -1)) {
      if (a === state.rootId) continue;
      const n = state.nodes.get(a);
      if (!n || !n.children) await loadChildren(a);
      state.expanded.add(a);
    }
    if (!state.nodes.has(id)) {
      const parent = path[path.length - 2];
      if (parent) await loadChildren(parent);
    }
    renderTree();
    scrollToRow(id);
  }

  async function toggle(id) {
    if (state.expanded.has(id)) {
      state.expanded.delete(id);
    } else {
      state.expanded.add(id);
      const n = state.nodes.get(id);
      if (!n.children) await loadChildren(id);
    }
    renderTree();
  }

  async function refreshTree() {
    // The open nodes read again, in order, what is no longer there forgotten.
    if (!state.rootId) return;
    const root = await rpc('tree.root');
    store(root.node, root.children);
    const walk = async (id) => {
      const n = state.nodes.get(id);
      if (!n || !n.children) return;
      for (const c of n.children) {
        if (state.expanded.has(c)) {
          await loadChildren(c);
          await walk(c);
        }
      }
    };
    await walk(state.rootId);
    renderTree();
  }

  // Selection.

  async function select(id, options) {
    state.selected = id;
    markSelected();
    emit('selected', { node: id });
    if (!id) {
      state.description = null;
      renderSide();
      return;
    }
    if (options && options.reveal) await reveal(id);
    try {
      await rpc('node.select', { node: id });
      state.description = await rpc('node.describe', { node: id });
    } catch (e) {
      state.description = null;
      fail(e);
    }
    renderCrumbs().catch(fail);
    renderSide();
    emit('described', { node: id, description: state.description });
  }

  async function renderCrumbs() {
    const c = $('#crumbs');
    if (!state.selected) { c.innerHTML = ''; return; }
    let path;
    try { path = await rpc('tree.path', { node: state.selected }); } catch (e) { return; }
    const parts = [];
    for (const id of path) {
      const n = state.nodes.get(id);
      if (!n || n.row.kind !== 'element') continue;
      const r = n.row;
      let hash = '';
      let dots = '';
      for (const [k, v] of r.attrs || []) {
        if (k === 'id' && v) hash = '#' + v;
        if (k === 'class' && v.trim()) dots = '.' + v.trim().split(/\s+/).slice(0, 2).join('.');
      }
      const label = `${esc(r.tag)}${hash ? `<span class="ci">${esc(hash)}</span>` : ''}${dots ? `<span class="cc">${esc(dots)}</span>` : ''}`;
      parts.push(`<button data-node="${id}" class="${id === state.selected ? 'last' : ''}" title="${esc(r.tag + hash + dots)}">${label}</button>`);
    }
    c.innerHTML = parts.join('<span class="sep">›</span>');
    c.scrollLeft = c.scrollWidth;
  }

  // The side panes.

  const COLOR = /#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)|hsla?\([^)]*\)|\b(?:red|green|blue|black|white|gray|grey|orange|yellow|purple|pink|transparent)\b/;

  function valueMarkup(v) {
    const m = COLOR.exec(v);
    const swatch = m ? `<span class="swatch" style="background:${esc(m[0])}"></span>` : '';
    return swatch + esc(v);
  }

  function boxModel(b) {
    if (!b) return '';
    const side = (v) => (v ? num(v) : '–');
    const ring = (cls, label, v, inner) =>
      `<div class="bm ${cls}"><span class="label">${label}</span><span class="t">${side(v[1])}</span><span class="b">${side(v[3])}</span><span class="l">${side(v[0])}</span><span class="r">${side(v[2])}</span>${inner}</div>`;
    const cw = b.width - b.border[0] - b.border[2] - b.padding[0] - b.padding[2];
    const ch = b.height - b.border[1] - b.border[3] - b.padding[1] - b.padding[3];
    const content = `<div class="bm content">${num(Math.max(0, cw))} × ${num(Math.max(0, ch))}</div>`;
    return `<div class="boxmodel">${ring('margin', 'margin', b.margin, ring('border', 'border', b.border, ring('padding', 'padding', b.padding, content)))}</div>`;
  }

  function stylesPane(el) {
    const d = state.description;
    if (!d) { el.innerHTML = '<div class="empty">Select an element to see its rules.</div>'; return; }
    // A core node has no rules, tag or not (a document's nodes are tagged with their role).
    if (!d.rules || (!d.rules.length && (d.tag === undefined || state.kind === 'core'))) {
      const kept = state.document ? 'A document keeps' : 'A bundle keeps';
      el.innerHTML = `<div class="empty">${state.kind === 'core' ? kept + ' no style sheets: see Computed and Layout.' : 'A text node has no rules.'}</div>`;
      return;
    }
    const editable = d.editable && has('edit');
    let html = `<div class="filter-line"><input class="search" id="style-filter" placeholder="Filter properties" value="${esc(state.styleFilter)}" spellcheck="false"></div>`;
    if (d.classes !== undefined && d.tag) {
      const off = state.offClasses.get(d.node) || new Set();
      html += '<div class="classes">';
      for (const c of d.classes) html += `<button class="chip" data-class="${esc(c)}" title="Switch .${esc(c)} off">.${esc(c)}</button>`;
      for (const c of off) if (!d.classes.includes(c)) html += `<button class="chip off" data-class="${esc(c)}" title="Switch .${esc(c)} back on">.${esc(c)}</button>`;
      if (editable) html += '<input class="chip-input" id="add-class" placeholder="+ class" spellcheck="false">';
      html += '</div>';
    }
    const f = state.styleFilter.trim().toLowerCase();
    for (const rule of d.rules) {
      const ua = rule.origin === 'user-agent';
      const decls = rule.declarations.filter((x) => !f || x.property.includes(f) || x.value.toLowerCase().includes(f));
      if (f && !decls.length) continue;
      const where = ua ? 'browser defaults' : rule.origin === 'inline' ? '' : rule.sheet;
      html += `<div class="rule${ua ? ' ua' : ''}" data-rule="${esc(rule.rule)}">`;
      html += `<div class="rule-head"><span class="selector">${esc(rule.selectors)} <span class="punct">{</span></span><span class="where" title="${esc(rule.sheet)}">${esc(where)}</span></div>`;
      for (const c of rule.conditions || []) html += `<div class="cond">${esc(c)}</div>`;
      html += '<div class="decls">';
      for (const x of decls) {
        const cls = (x.overridden ? ' over' : '') + (x.disabled ? ' off' : '') + (x.edited ? ' edited' : '');
        html += `<div class="decl${cls}" data-decl="${x.index}"><span class="check${x.disabled ? '' : ' on'}"${editable && !ua ? ' data-check' : ''}></span>`;
        html += `<span class="prop"${editable && !ua ? ' data-edit' : ''}>${esc(x.property)}</span><span class="punct">:&nbsp;</span>`;
        html += `<span class="val"${editable && !ua ? ' data-edit' : ''}>${valueMarkup(x.value)}${x.important ? ' <span class="imp">!important</span>' : ''}</span></div>`;
      }
      html += '</div>';
      if (editable && !ua) html += '<button class="add" data-add>+ add a declaration</button>';
      html += '<div class="punct" style="padding:0 10px 5px">}</div></div>';
    }
    el.innerHTML = html;
  }

  function computedPane(el) {
    const d = state.description;
    if (!d) { el.innerHTML = '<div class="empty">Select an element.</div>'; return; }
    let html = boxModel(d.box);
    html += `<div class="filter-line"><input class="search" id="computed-filter" placeholder="Filter" value="${esc(state.computedFilter)}" spellcheck="false"></div><div class="computed">`;
    const f = state.computedFilter.trim().toLowerCase();
    const keys = Object.keys(d.computed || {}).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    for (const k of keys) {
      const c = d.computed[k];
      if (f && !k.includes(f) && !String(c.value).toLowerCase().includes(f)) continue;
      html += `<div class="line"><span class="prop">${esc(k)}</span><span class="val">${valueMarkup(c.value)}</span><span class="from" title="${esc(c.from)}">${esc(c.from)}</span></div>`;
    }
    if (!keys.length) html += '<div class="empty">No values.</div>';
    el.innerHTML = html + '</div>';
  }

  function layoutPane(el) {
    const d = state.description;
    if (!d) { el.innerHTML = '<div class="empty">Select an element.</div>'; return; }
    if (!d.layout) { el.innerHTML = '<div class="empty">Not laid out: no box (display: none, or not in the page).</div>'; return; }
    const l = d.layout;
    const b = d.box;
    let html = boxModel(b);
    const flags = [
      ['clips', l.clips], ['scrolls', l.scrolls], ['stacking context', l.stacking], ['transformed', l.transformed],
      ['filter', l.filter], ['mask', l.mask], ['clip-path', l.clipPath], ['backdrop', l.backdrop], ['fixed', b && b.fixed], ['inline', b && b.inline],
    ];
    html += '<div class="section-title">Layout</div><div class="facts">';
    const fact = (k, v) => { html += `<span class="k">${esc(k)}</span><span class="v">${v}</span>`; };
    fact('display', esc(l.display));
    fact('position', esc(l.position));
    fact('overflow', esc(l.overflow));
    if (l.zIndex !== undefined) fact('z-index', esc(l.zIndex));
    if (l.opacity !== undefined) fact('opacity', esc(l.opacity));
    if (l.blend !== undefined) fact('blend mode', esc(l.blend));
    if (l.shadows !== undefined) fact('shadows', esc(l.shadows));
    if (l.grid) for (const [k, v] of Object.entries(l.grid)) fact('grid ' + k, esc(v));
    fact('children', esc(l.children) + (l.items && l.items.length ? ` <span class="comment">(${l.items.length} laid out)</span>` : ''));
    if (b) {
      fact('border box', `${num(b.rect[2])} × ${num(b.rect[3])} at ${num(b.rect[0])}, ${num(b.rect[1])}`);
      fact('client', `${num(b.client[0])} × ${num(b.client[1])}`);
      if (b.scrolls || b.scroll[0] > b.client[0] || b.scroll[1] > b.client[1]) fact('scroll', `${num(b.scroll[0])} × ${num(b.scroll[1])}, at ${num(b.scroll[2])}, ${num(b.scroll[3])}`);
    }
    html += '</div><div class="section-title" style="padding-top:12px">Flags</div><div style="padding:0 12px">';
    for (const [k, v] of flags) html += `<span class="flag${v ? ' yes' : ''}">${esc(k)}</span>`;
    html += '</div>';
    el.innerHTML = html;
  }

  function paintPane(el) {
    let html = '<div class="paint-head"><button class="button" id="paint-pick">Pick a pixel</button>';
    const p = state.paint;
    if (p) html += `<span>${p.items.length} draw item${p.items.length === 1 ? '' : 's'} at ${num(p.x)}, ${num(p.y)}, the topmost first</span>`;
    html += '</div>';
    if (!p) {
      html += `<div class="empty">Pick a pixel of the ${state.document ? 'document' : 'page'}: every rectangle, glyph, image and layer drawn over it, with the element that drew it.</div>`;
    } else {
      for (const it of p.items) {
        const rgba = it.rgba || '#00000000';
        const css = '#' + rgba.slice(1);
        const who = it.node ? `<span class="who" data-node="${it.node}">${esc(it.label || it.node)}</span>` : `<span class="comment">${esc(it.label || 'no element')}</span>`;
        const meta = [`rect ${it.rect.map(num).join(', ')}`];
        if (it.clip) meta.push(`clip ${it.clip.map(num).join(', ')}`);
        if (it.matrix) meta.push(`matrix ${it.matrix.map(num).join(' ')}`);
        if (it.radius) meta.push(`radius ${num(it.radius)}`);
        if (it.layers) meta.push(`in ${it.layers} layer${it.layers > 1 ? 's' : ''}`);
        if (it.texture) meta.push(`texture ${it.texture}`);
        html += `<div class="item" data-rect="${it.rect.join(',')}"><span class="sw" style="background:${css}"></span><span class="kindname">${esc(it.kind)}</span>${who}<span class="meta">${esc(rgba)} · ${esc(meta.join(' · '))}</span></div>`;
      }
    }
    el.innerHTML = html;
  }

  const panes = { styles: stylesPane, computed: computedPane, layout: layoutPane, paint: paintPane };
  const plugins = new Map();

  function renderSide() {
    const el = $(`.pane[data-pane="${state.tab}"]`);
    if (!el) return;
    const plugin = plugins.get(state.tab);
    if (plugin) {
      try { plugin.render(el, api); } catch (e) { el.innerHTML = `<div class="empty">${esc(plugin.title)} failed: ${esc(e.message || e)}</div>`; }
      return;
    }
    panes[state.tab](el);
  }

  function showTab(tab) {
    if (!$(`#tabs button[data-tab="${tab}"]`)) return;
    state.tab = tab;
    for (const b of $$('#tabs button')) b.classList.toggle('on', b.dataset.tab === tab);
    for (const p of $$('.pane')) p.classList.toggle('on', p.dataset.pane === tab);
    placeInk($('#tabs'));
    remember('tab', tab);
    renderSide();
  }

  // The panels the page offers (no console without scripts), in their order.
  const views = () => $$('#views button').filter((b) => b.style.display !== 'none').map((b) => b.dataset.view);

  function showView(view) {
    if (!views().includes(view)) return;
    const previous = state.view;
    state.view = view;
    for (const b of $$('#views button')) b.classList.toggle('on', b.dataset.view === view);
    for (const v of $$('.view')) v.classList.toggle('on', v.id === view);
    placeInk($('#views'));
    remember('view', view);
    if (view === 'console') { $('#console-input').focus(); readConsole().catch(fail); }
    if (view === 'elements') tree.focus();
    if (previous !== view) emit('view', { view, previous });
  }

  // Changes.

  async function changed() {
    try {
      state.changes = await rpc('changes');
    } catch (e) { return; }
    const n = state.changes.length;
    $('#undo').disabled = n === 0;
    $('#change-count').textContent = n ? String(n) : '';
    $('#change-list').innerHTML = n
      ? state.changes.map((c, i) => `<li><span class="n">${i + 1}</span><span>${esc(c)}</span></li>`).join('')
      : '<li class="empty" style="border:0">No changes.</li>';
  }

  let refreshTimer = 0;
  function refreshSoon() {
    // After the host has shown the change (the page compiled again at its next frame).
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(async () => {
      await refreshTree();
      if (state.selected) {
        if (state.nodes.has(state.selected) || state.selected === state.rootId) await select(state.selected);
        else await select(null);
      }
      await changed();
    }, 30);
  }

  async function change(op, args) {
    try {
      const r = await rpc(op, Object.assign({ node: state.selected }, args));
      refreshSoon();
      return r;
    } catch (e) {
      fail(e);
      return null;
    }
  }

  async function undo() {
    try { await rpc('undo'); refreshSoon(); } catch (e) { fail(e); }
  }

  // Editing a declaration in place.

  function editDeclaration(declEl) {
    const ruleEl = declEl.closest('.rule');
    const index = Number(declEl.dataset.decl);
    const prop = declEl.querySelector('.prop').textContent;
    const shown = declEl.querySelector('.val').textContent;
    const value = shown.endsWith('!important') ? shown.slice(0, -'!important'.length).trimEnd() : shown;
    const important = !!declEl.querySelector('.imp');
    openEditor(declEl, `${prop}: ${value}${important ? ' !important' : ''}`, (text) => commitDeclaration(ruleEl.dataset.rule, index, text));
  }

  function openEditor(host, text, commit) {
    const input = document.createElement('input');
    input.className = 'edit';
    input.value = text;
    input.spellcheck = false;
    const saved = host.innerHTML;
    host.innerHTML = '';
    host.appendChild(input);
    input.focus();
    input.select();
    let done = false;
    const finish = (ok) => {
      if (done) return;
      done = true;
      if (ok && input.value.trim() !== text.trim()) commit(input.value);
      else host.innerHTML = saved;
    };
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); finish(true); }
      if (e.key === 'Escape') { e.preventDefault(); finish(false); }
      e.stopPropagation();
    });
    input.addEventListener('blur', () => finish(true));
  }

  function commitDeclaration(rule, index, text) {
    const at = text.indexOf(':');
    const property = (at < 0 ? text : text.slice(0, at)).trim();
    const value = at < 0 ? '' : text.slice(at + 1).trim().replace(/;$/, '');
    if (!property) { renderSide(); return; }
    change('style.set', { rule, decl: index, property, value }).catch(fail);
  }

  // Console.

  async function readConsole() {
    if (!has('console')) return;
    let r;
    try { r = await rpc('console.read', { from: state.consoleFrom }); } catch (e) { return; }
    if (!r.messages.length) return;
    state.consoleFrom = r.next;
    const log = $('#console-log');
    const atEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 4;
    let html = '';
    for (const m of r.messages) {
      const level = m.level === 'error' ? 'error' : m.level === 'warn' ? 'warn' : '';
      if (level === 'error') state.consoleErrors++;
      html += `<div class="msg ${level}"><span class="lv">${level === 'error' ? '✕' : level === 'warn' ? '!' : ''}</span><span>${esc(m.text)}</span></div>`;
    }
    log.insertAdjacentHTML('beforeend', html);
    if (atEnd) log.scrollTop = log.scrollHeight;
    const count = $('#console-count');
    count.textContent = state.consoleErrors ? String(state.consoleErrors) : '';
    count.classList.toggle('err', state.consoleErrors > 0);
  }

  async function evaluate(code) {
    const log = $('#console-log');
    log.insertAdjacentHTML('beforeend', `<div class="msg in"><span class="lv">›</span><span>${esc(code)}</span></div>`);
    try {
      const r = await rpc('console.eval', { code });
      await readConsole();
      log.insertAdjacentHTML('beforeend', `<div class="msg out"><span class="lv">‹</span><span>${esc(r.value)}</span></div>`);
    } catch (e) {
      log.insertAdjacentHTML('beforeend', `<div class="msg error"><span class="lv">✕</span><span>${esc(e.message)}</span></div>`);
    }
    log.scrollTop = log.scrollHeight;
  }

  // Status.

  async function readStats() {
    let s;
    try { s = await rpc('stats'); } catch (e) { return; }
    emit('stats', s);
    $('#s-frame').innerHTML = `<b>${num(s.frameMs)}</b> ms${s.fps ? ` · <b>${Math.round(s.fps)}</b> fps` : ''}`;
    $('#s-nodes').innerHTML = `<b>${group(s.domNodes || s.pageNodes)}</b> nodes`;
    $('#s-items').innerHTML = `<b>${group(s.items)}</b> draws`;
    $('#s-layers').innerHTML = `<b>${s.layers}</b> layers · <b>${s.masks}</b> masks`;
    // (The memory its process reserved, then the graphics memory it uses.)
    const graphics = s.performance && s.performance.graphics;
    $('#s-memory').innerHTML = s.memoryMb ? `<b>${group(s.memoryMb)}</b>${graphics ? ` + <b>${group(graphics / 1048576)}</b>` : ''} MB` : '';
    $('#s-memory').title = graphics ? 'Reserved memory + graphics memory' : 'Reserved memory';
    placeInks();
  }

  // Pick mode.

  let picking = false;
  async function pick(on) {
    try {
      const r = await rpc('overlay.pick', { on });
      picking = r.pick;
      $('#pick').classList.toggle('on', picking);
      const pp = $('#paint-pick');
      if (pp) pp.classList.toggle('on', picking);
    } catch (e) { fail(e); }
  }

  async function paintAt(x, y) {
    try {
      state.paint = await rpc('paint.at', { x, y });
      if (state.tab === 'paint') renderSide();
    } catch (e) { fail(e); }
  }

  // Events from the host.

  on('picked', async (m) => {
    picking = false;
    $('#pick').classList.remove('on');
    showView('elements');
    await select(m.node, { reveal: true });
    tree.focus();
    if (m.x !== undefined) await paintAt(m.x, m.y);
  });

  // Device mode (the page at a device's size, its bar above the page): the button lit while it is on.
  let deviceOn = false;
  function showDevice(m) {
    if (!m) return;
    if (!!m.on !== deviceOn) {
      deviceOn = !!m.on;
      const b = $('#device-mode');
      b.classList.toggle('on', deviceOn);
      b.classList.remove('popped');
      if (deviceOn) setTimeout(() => b.classList.add('popped'), 0);
    }
  }
  function toggleDevice() {
    if (!has('device')) return;
    rpc('device.set', { on: !deviceOn }).then(showDevice).catch(fail);
  }
  on('device', showDevice);

  // Pick mode turned on or off by the host (Cmd+Shift+C or Escape over the page).
  on('pick', (m) => {
    picking = !!m.on;
    $('#pick').classList.toggle('on', picking);
    const pp = $('#paint-pick');
    if (pp) pp.classList.toggle('on', picking);
  });

  on('changed', () => refreshSoon());
  on('agent', (m) => $('#agent').classList.toggle('on', !!m.connected));
  // An agent selected a node: shown here as if it had been picked (the tree opened down to it).
  on('select', async (m) => {
    if (!m.node || m.node === state.selected) return;
    showView('elements');
    await select(m.node, { reveal: true });
  });
  on('docked', (m) => {
    state.dock = m.side;
    if (m.side !== 'window') state.docked = m.side;
    dockIcon();
    // The panes turn (side by side, or one above the other): the splitter as it was left for that way.
    setTimeout(() => { applySplit(); placeInks(); }, 120);
  });

  // The window's pages, when its program gives several (a browser's tabs): the one shown is chosen here, and the
  // program shows it. The list is drawn again only when it changed: an open list stays under the pointer.
  let pagesText = '';
  let pageLate = 0; // (said only when the page's process is long to answer)
  // The program asks for a panel (a browser's Performance command).
  on('show', (m) => showView(m.view));

  on('pages', (m) => {
    const several = m.pages.length > 1 || (m.pages.length === 1 && m.pages[0].id !== m.current);
    $('#page-bar').style.display = several ? '' : 'none';
    clearTimeout(pageLate);
    if (m.waiting) pageLate = setTimeout(() => $('#page-wait').classList.add('on'), 500);
    else $('#page-wait').classList.remove('on');
    const select = $('#page');
    const text = JSON.stringify(m.pages);
    if (text !== pagesText) {
      pagesText = text;
      select.textContent = '';
      for (const p of m.pages) {
        const o = document.createElement('option');
        o.value = String(p.id);
        o.textContent = p.title || p.url || `Page ${p.id}`;
        select.appendChild(o);
      }
    }
    select.value = String(m.current);
    const shown = m.pages.find((p) => p.id === m.current);
    select.title = shown ? (shown.url || shown.title) : '';
  });
  $('#page').addEventListener('change', (e) => rpc('page.select', { page: Number(e.target.value) }).catch(fail));

  // Input.

  tree.addEventListener('click', (e) => {
    const row = e.target.closest('.row');
    if (!row) return;
    const id = row.dataset.node;
    if (e.target.closest('[data-twisty]')) { toggle(id).catch(fail); return; }
    if (e.target.closest('[data-hide]')) { state.selected = id; change('node.hide', { node: id, how: 'display' }).catch(fail); return; }
    if (e.target.closest('[data-remove]')) { change('node.remove', { node: id }).catch(fail); return; }
    select(id).catch(fail);
  });

  tree.addEventListener('dblclick', (e) => {
    const row = e.target.closest('.row');
    if (row && state.nodes.get(row.dataset.node).row.children > 0) toggle(row.dataset.node).catch(fail);
  });

  let hovered = null;
  tree.addEventListener('mousemove', (e) => {
    const row = e.target.closest('.row');
    const id = row ? row.dataset.node : state.selected;
    if (id !== hovered) {
      hovered = id;
      rpc('overlay.highlight', { node: id, quiet: !row }).catch(() => {});
    }
  });

  tree.addEventListener('mouseleave', () => {
    hovered = null;
    rpc('overlay.highlight', { node: state.selected, quiet: true }).catch(() => {});
  });

  tree.addEventListener('keydown', (e) => {
    const rows = visibleRows();
    const at = rows.indexOf(state.selected);
    const id = state.selected;
    const n = id && state.nodes.get(id);
    if (e.key === 'ArrowDown' && at < rows.length - 1) { select(rows[at + 1]).catch(fail); scrollToRow(rows[at + 1]); }
    else if (e.key === 'ArrowUp' && at > 0) { select(rows[at - 1]).catch(fail); scrollToRow(rows[at - 1]); }
    else if (e.key === 'ArrowRight' && n) {
      if (n.row.children > 0 && !state.expanded.has(id)) toggle(id).catch(fail);
      else if (n.children && n.children.length) { select(n.children[0]).catch(fail); scrollToRow(n.children[0]); }
    } else if (e.key === 'ArrowLeft' && n) {
      if (state.expanded.has(id)) toggle(id).catch(fail);
      else if (n.parent && n.parent !== state.rootId) { select(n.parent).catch(fail); scrollToRow(n.parent); }
    } else if ((e.key === 'Home' || e.key === 'End' || e.key === 'PageUp' || e.key === 'PageDown') && rows.length) {
      const page = Math.max(1, Math.floor(tree.clientHeight / 20) - 1);
      const to = e.key === 'Home' ? 0 : e.key === 'End' ? rows.length - 1
        : Math.max(0, Math.min(rows.length - 1, (at < 0 ? 0 : at) + (e.key === 'PageDown' ? page : -page)));
      select(rows[to]).catch(fail);
      scrollToRow(rows[to]);
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && n && has('edit')) change('node.remove', { node: id }).catch(fail);
    else if (e.key === 'h' && n && has('edit')) change('node.hide', { node: id, how: 'visibility' }).catch(fail);
    else return;
    e.preventDefault();
  });

  // The tree's search (Cmd+F): a CSS selector's matches, or else the text in tags, attributes and text, as DevTools'
  // search. Enter steps to the next match (and selects it), Shift+Enter back, Escape clears it.
  const find = { list: [], at: -1, timer: 0, asked: '' };
  const searchbox = $('.searchbox');
  const filterInput = $('#tree-filter');

  function showFound() {
    const count = $('#find-count');
    const text = state.filter.trim();
    count.textContent = !text ? '' : !find.list.length ? 'No match'
      : find.at >= 0 ? `${find.at + 1} of ${find.list.length}` : `${find.list.length} found`;
    count.classList.toggle('none', !!text && !find.list.length);
    searchbox.classList.toggle('has-results', find.list.length > 0);
  }

  async function runFind() {
    clearTimeout(find.timer);
    find.timer = 0;
    const text = state.filter.trim();
    find.asked = text;
    let list = [];
    if (text && has('query')) {
      try { list = (await rpc('node.query', { text, limit: 500 })).nodes.map((n) => n.node); } catch (e) { list = []; }
    } else if (text) {
      list = visibleRows().filter((id) => matches(state.nodes.get(id).row));
    }
    if (find.asked !== state.filter.trim()) return; // A newer search began meanwhile.
    find.list = list;
    find.at = -1;
    state.found = new Set(list);
    showFound();
    renderTree();
  }

  async function findStep(dir) {
    if (find.timer || find.asked !== state.filter.trim()) await runFind();
    if (!find.list.length) return;
    find.at = find.at < 0 ? (dir > 0 ? 0 : find.list.length - 1) : (find.at + dir + find.list.length) % find.list.length;
    showFound();
    await select(find.list[find.at], { reveal: true });
  }

  filterInput.addEventListener('input', () => {
    state.filter = filterInput.value;
    clearTimeout(find.timer);
    find.timer = setTimeout(runFind, 150);
  });

  filterInput.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      findStep(e.shiftKey ? -1 : 1).catch(fail);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      filterInput.value = '';
      state.filter = '';
      runFind().catch(fail);
      tree.focus();
    }
  });

  filterInput.addEventListener('focus', () => searchbox.classList.add('focus'));
  filterInput.addEventListener('blur', () => searchbox.classList.remove('focus'));
  // The whole box is the field: a press anywhere on it but its buttons types in it.
  searchbox.addEventListener('mousedown', (e) => {
    if (e.target.closest('button') || e.target === filterInput) return;
    e.preventDefault();
    filterInput.focus();
  });
  $('#find-next').addEventListener('click', () => findStep(1));
  $('#find-prev').addEventListener('click', () => findStep(-1));

  $('#crumbs').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) select(b.dataset.node, { reveal: true }).catch(fail);
  });

  $('#crumbs').addEventListener('mousemove', (e) => {
    const b = e.target.closest('button');
    if (b) rpc('overlay.highlight', { node: b.dataset.node }).catch(() => {});
  });

  $('#crumbs').addEventListener('mouseleave', () => {
    rpc('overlay.highlight', { node: state.selected, quiet: true }).catch(() => {});
  });

  $('#tabs').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) showTab(b.dataset.tab);
  });

  $('#views').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) showView(b.dataset.view);
  });

  const side = $('#side');

  side.addEventListener('click', (e) => {
    const d = state.description;
    const check = e.target.closest('[data-check]');
    if (check) {
      const decl = check.closest('.decl');
      const rule = decl.closest('.rule').dataset.rule;
      change('style.toggle', { rule, decl: Number(decl.dataset.decl), on: !check.classList.contains('on') }).catch(fail);
      return;
    }
    const edit = e.target.closest('[data-edit]');
    if (edit) { editDeclaration(edit.closest('.decl')); return; }
    const add = e.target.closest('[data-add]');
    if (add) {
      const ruleEl = add.closest('.rule');
      const holder = document.createElement('div');
      holder.className = 'decl';
      ruleEl.querySelector('.decls').appendChild(holder);
      add.remove();
      openEditor(holder, '', (text) => commitDeclaration(ruleEl.dataset.rule, -1, text));
      return;
    }
    const chip = e.target.closest('[data-class]');
    if (chip && d) {
      const name = chip.dataset.class;
      const on = chip.classList.contains('off');
      const off = state.offClasses.get(d.node) || new Set();
      if (on) off.delete(name); else off.add(name);
      state.offClasses.set(d.node, off);
      change('class.toggle', { name, on }).catch(fail);
      return;
    }
    if (e.target.id === 'paint-pick') { pick(!picking).catch(fail); return; }
    const who = e.target.closest('.who');
    if (who) { select(who.dataset.node, { reveal: true }).catch(fail); showTab('styles'); }
  });

  side.addEventListener('keydown', (e) => {
    if (e.target.id === 'add-class' && e.key === 'Enter') {
      const name = e.target.value.trim();
      if (name) change('class.toggle', { name, on: true }).catch(fail);
      e.target.value = '';
    }
  });

  side.addEventListener('input', (e) => {
    if (e.target.id === 'style-filter') { state.styleFilter = e.target.value; keepFocus(() => stylesPane($('.pane[data-pane="styles"]')), 'style-filter'); }
    if (e.target.id === 'computed-filter') { state.computedFilter = e.target.value; keepFocus(() => computedPane($('.pane[data-pane="computed"]')), 'computed-filter'); }
  });

  function keepFocus(render, id) {
    render();
    const input = document.getElementById(id);
    if (input) { input.focus(); input.setSelectionRange(input.value.length, input.value.length); }
  }

  let paintHover = null;
  side.addEventListener('mousemove', (e) => {
    const item = e.target.closest('.item');
    const rect = item ? item.dataset.rect : null;
    if (rect === paintHover) return;
    paintHover = rect;
    rpc('paint.highlight', rect ? { rect: rect.split(',').map(Number) } : {}).catch(() => {});
  });

  $('#pick').addEventListener('click', () => pick(!picking));
  $('#device-mode').addEventListener('click', toggleDevice);
  $('#undo').addEventListener('click', undo);
  $('#undo-all').addEventListener('click', async () => {
    for (let i = 0; i < 500; i++) {
      try { await rpc('undo'); } catch (e) { break; }
    }
    refreshSoon();
  });
  $('#close').addEventListener('click', () => rpc('close').catch(fail));

  const DOCK_ICONS = {
    right: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="9" y="3" width="5" height="10" fill="currentColor"/></svg>',
    bottom: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="2" y="9" width="12" height="4" fill="currentColor"/></svg>',
    window: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M4 5.5H2.6a1.1 1.1 0 00-1.1 1.1v6.3a1.1 1.1 0 001.1 1.1h6.3a1.1 1.1 0 001.1-1.1v-1.4" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="5.5" y="1.5" width="9" height="8.5" rx="1.3" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="6" y="2" width="8" height="2" fill="currentColor"/></svg>',
  };

  function dockIcon() {
    $('#dock').innerHTML = DOCK_ICONS[state.dock] || DOCK_ICONS.right;
    for (const b of $$('#dock-menu button')) {
      if (!b.innerHTML) b.innerHTML = DOCK_ICONS[b.dataset.dock];
      b.classList.toggle('on', b.dataset.dock === state.dock);
    }
  }

  function dockMenu(on) {
    $('#dock-menu').classList.toggle('on', on);
    $('#dock').classList.toggle('on', on);
  }

  function dockTo(side) {
    dockMenu(false);
    if (!side || side === state.dock) return;
    if (state.dock !== 'window') state.docked = state.dock;
    state.dock = side;
    dockIcon();
    remember('dock', side);
    rpc('dock', { side }).catch(fail);
  }

  $('#dock').addEventListener('click', () => dockMenu(!$('#dock-menu').classList.contains('on')));
  $('#dock-menu').addEventListener('click', (e) => {
    const b = e.target.closest('button[data-dock]');
    if (b) dockTo(b.dataset.dock);
  });
  document.addEventListener('mousedown', (e) => {
    if (!e.target.closest || !e.target.closest('.dock-wrap')) dockMenu(false);
  });

  $('#console-input').addEventListener('keydown', (e) => {
    const input = e.target;
    if (e.key === 'Enter' && input.value.trim()) {
      state.history.push(input.value);
      state.historyAt = state.history.length;
      evaluate(input.value).catch(fail);
      input.value = '';
    } else if (e.key === 'ArrowUp' && state.historyAt > 0) {
      input.value = state.history[--state.historyAt];
    } else if (e.key === 'ArrowDown' && state.historyAt < state.history.length) {
      input.value = state.history[++state.historyAt] || '';
    } else return;
    e.preventDefault();
  });

  document.addEventListener('keydown', (e) => {
    const typing = e.target && (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA');
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.shiftKey && (e.key === 'c' || e.key === 'C')) { e.preventDefault(); pick(!picking).catch(fail); }
    // As in DevTools: Cmd+Shift+M shows the page at a device's size, or as it was.
    else if (mod && e.shiftKey && (e.key === 'm' || e.key === 'M')) { e.preventDefault(); toggleDevice(); }
    // As in DevTools: Cmd+Shift+D between a window of its own and the side it was docked at.
    else if (mod && e.shiftKey && (e.key === 'd' || e.key === 'D')) { e.preventDefault(); dockTo(state.dock === 'window' ? state.docked : 'window'); }
    // Cmd+] and Cmd+[ go from panel to panel.
    else if (mod && !e.shiftKey && (e.key === ']' || e.key === '[')) {
      e.preventDefault();
      const v = views();
      showView(v[(v.indexOf(state.view) + (e.key === ']' ? 1 : -1) + v.length) % v.length]);
    }
    else if (mod && !e.shiftKey && (e.key === 'f' || e.key === 'F')) {
      e.preventDefault();
      showView('elements');
      filterInput.focus();
      filterInput.select();
    }
    else if (e.key === 'Escape' && $('#dock-menu').classList.contains('on')) dockMenu(false);
    else if ((e.metaKey || e.ctrlKey) && !e.shiftKey && (e.key === 'z' || e.key === 'Z') && !typing) { e.preventDefault(); undo().catch(fail); }
    else if (e.key === 'Escape' && picking) pick(false).catch(fail);
  });

  // The splitter between the tree and the side panes.

  const split = $('#split');
  let dragging = null;
  split.addEventListener('mousedown', (e) => {
    const pane = $('.tree-pane');
    const wide = wideLayout();
    dragging = { wide, start: wide ? e.clientX : e.clientY, size: wide ? pane.offsetWidth : pane.offsetHeight };
    split.classList.add('drag');
    e.preventDefault();
  });
  document.addEventListener('mousemove', (e) => {
    if (!dragging) return;
    const pane = $('.tree-pane');
    const total = dragging.wide ? $('#elements').offsetWidth : $('#elements').offsetHeight;
    const size = Math.max(80, Math.min(total - 80, dragging.size + (dragging.wide ? e.clientX : e.clientY) - dragging.start));
    pane.style.flex = `0 0 ${size}px`;
  });
  document.addEventListener('mouseup', () => {
    if (!dragging) return;
    split.classList.remove('drag');
    const pane = $('.tree-pane');
    const total = dragging.wide ? $('#elements').offsetWidth : $('#elements').offsetHeight;
    const size = dragging.wide ? pane.offsetWidth : pane.offsetHeight;
    if (total > 0) remember('split', Object.assign({}, prefs.split, { [dragging.wide ? 'row' : 'column']: size / total }));
    dragging = null;
  });

  // Whether the panes sit side by side (inspector.css's `min-width: 760px`), read from the viewport rather than from
  // the computed style: that would lay the page out there and then, a whole layout in the middle of a script.
  function wideLayout() {
    return (window.innerWidth || 0) >= 760;
  }

  function applySplit() {
    const wide = wideLayout();
    const share = prefs.split && prefs.split[wide ? 'row' : 'column'];
    $('.tree-pane').style.flex = share > 0.05 && share < 0.95 ? `0 0 ${Math.round(share * 1000) / 10}%` : '';
  }

  window.addEventListener('resize', placeInks);

  // The panels in files of their own (network.js, application.js, sources.js, performance.js) are built on this: the
  // transport, the helpers, the state, and the panel shown. Not for plugins (their API is `inspector`, below): it may
  // change with the UI.
  Object.defineProperty(globalThis, '__inspector', {
    value: Object.freeze({
      rpc, on, emit, has, $, $$, esc, num, group, toast, fail, state, prefs, remember, showView, placeInk, placeInks,
      get view() { return state.view; },
    }),
  });

  // Plugins: `inspector.addPanel({ id, title, render(element, api) })` (docs/inspector.md, "Plugins and agents").

  const api = {
    rpc,
    on,
    get selection() { return state.selected; },
    get description() { return state.description; },
    select: (node) => select(node, { reveal: true }),
    refresh: refreshSoon,
    escape: esc,
  };

  const PLUGIN_ICON = '<svg viewBox="0 0 16 16" width="12" height="12"><path d="M2.75 5.75h2.5a1.5 1.5 0 113 0h2.5v2.5a1.5 1.5 0 110 3v2.5h-8z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>';

  globalThis.inspector = Object.freeze({
    addPanel(panel) {
      if (!panel || !panel.id || typeof panel.render !== 'function') throw new Error('a panel has an id, a title and render(element, api)');
      const id = 'plugin-' + String(panel.id).replace(/[^\w-]/g, '');
      plugins.set(id, panel);
      const b = document.createElement('button');
      b.dataset.tab = id;
      // Its icon (an SVG's markup, `icon`), or the extensions' puzzle piece, beside its title.
      const icon = typeof panel.icon === 'string' && panel.icon.trim().startsWith('<svg') ? panel.icon : PLUGIN_ICON;
      b.innerHTML = icon + esc(panel.title || panel.id);
      $('#tabs').insertBefore(b, $('#tabs .ink'));
      const p = document.createElement('div');
      p.className = 'pane';
      p.dataset.pane = id;
      $('#side').appendChild(p);
      on('described', () => { if (state.tab === id) renderSide(); });
      if (prefs.tab === id) showTab(id);
      placeInks();
    },
    api,
  });

  // Start.

  async function start() {
    let hello;
    try { hello = await rpc('hello'); } catch (e) { fail(e); return; }
    state.kind = hello.kind;
    state.document = hello.document === true;
    state.features = hello.features || [];
    if (has('prefs') && hello.prefs && typeof hello.prefs === 'object') {
      for (const k of Object.keys(prefs)) delete prefs[k];
      Object.assign(prefs, hello.prefs);
    }
    document.title = 'Inspector — ' + (hello.title || hello.url || hello.host);
    $('#page-kind').textContent = hello.kind === 'core' ? (state.document ? 'document · read-only' : 'bundle · read-only') : has('edit') ? '' : 'read-only';
    // Each panel as the page allows: no console or storage without scripts, no sources without a site.
    const needs = { console: 'console', sources: 'sources', network: 'network', performance: 'performance', application: 'storage' };
    for (const [view, feature] of Object.entries(needs)) {
      const b = $(`#views button[data-view="${view}"]`);
      if (b) b.style.display = has(feature) ? '' : 'none';
    }
    emit('hello', hello);
    $('#agent').classList.toggle('on', (hello.agents || 0) > 0);
    if (has('device')) $('#device-mode').style.display = '';
    showDevice(hello.device);
    dockIcon();
    if (prefs.view && prefs.view !== state.view) showView(prefs.view);
    if (prefs.tab && prefs.tab !== state.tab) showTab(prefs.tab);
    applySplit();
    try { await loadRoot(); } catch (e) { fail(e); }
    renderTree();
    // The body selected, as a browser's inspector opens on it (unless the host selected something already).
    const chosen = hello.selected || state.bodyId;
    if (chosen) await select(chosen, { reveal: true });
    renderSide();
    changed().catch(fail);
    readStats().catch(fail);
    setInterval(readStats, 1000);
    setInterval(() => { if (has('console')) readConsole().catch(fail); }, 700);
    // An element the host had selected already (an agent's, a pick before the UI was ready).
    if (state.view === 'elements') tree.focus();
    // The lines under the tabs, once the layout has measured them.
    for (const ms of [30, 200, 600]) setTimeout(placeInks, ms);
  }

  renderTree();
  start().catch(fail);
})();
