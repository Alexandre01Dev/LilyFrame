// The Application panel (docs/inspector.md, "Application"): what the page keeps (local and session storage, cookies,
// IndexedDB), read and changed in the page's world as DevTools' Application panel does: a tree on the left, a table
// of keys and values on the right, edited in place, and the value under the table.
(() => {
  'use strict';
  const I = globalThis.__inspector;
  const K = globalThis.__panelsKit;
  const { $, $$, esc, rpc } = I;
  const root = $('#application');

  const AREAS = { local: 'Local storage', session: 'Session storage', cookies: 'Cookies' };
  const icon = (d, color) => `<svg viewBox="0 0 16 16" width="14" height="14"><path d="${d}" fill="none" stroke="${color || 'currentColor'}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  const ICONS = {
    overview: icon('M2.5 10.5a5.5 5.5 0 0111 0M8 10.5l2.5-3', '#7c9cff'),
    local: icon('M2.75 3.75h10.5v8.5H2.75zM2.75 6.75h10.5M6.75 6.75v5.5', '#f2c65c'),
    session: icon('M2.75 3.75h10.5v8.5H2.75zM2.75 6.75h10.5M6.75 6.75v5.5', '#6fd3f5'),
    cookies: icon('M13.25 8.5A5.25 5.25 0 117.5 2.75a2 2 0 002.5 2.5 2 2 0 003.25 3.25zM6 6.5h.01M5.5 10h.01M9 9.5h.01', '#ffb27a'),
    idb: icon('M2.75 4c0-1.1 2.35-2 5.25-2s5.25.9 5.25 2-2.35 2-5.25 2-5.25-.9-5.25-2zM2.75 4v8c0 1.1 2.35 2 5.25 2s5.25-.9 5.25-2V4M2.75 8c0 1.1 2.35 2 5.25 2s5.25-.9 5.25-2', '#c3a6ff'),
    db: icon('M3.75 4.5c0-.97 1.9-1.75 4.25-1.75s4.25.78 4.25 1.75-1.9 1.75-4.25 1.75S3.75 5.47 3.75 4.5zM3.75 4.5v7c0 .97 1.9 1.75 4.25 1.75s4.25-.78 4.25-1.75v-7', '#c3a6ff'),
    store: icon('M2.75 3.75h10.5v8.5H2.75zM2.75 6.75h10.5M2.75 9.5h10.5', '#9ba2ae'),
  };
  // Where the panel is, for a database or a store: their names escaped (a name may hold a colon).
  const idbAt = (db, store) => `idb:${encodeURIComponent(db)}${store === undefined ? '' : ':' + encodeURIComponent(store)}`;
  const parseAt = (at) => at.split(':').slice(1).map(decodeURIComponent);
  const TWISTY = '<svg viewBox="0 0 10 10" width="8" height="8"><path d="M3 2l4 3-4 3z" fill="currentColor"/></svg>';

  const app = {
    at: 'overview', // overview | local | session | cookies | idb | idb:<db> | idb:<db>:<store>
    items: [],
    bytes: 0,
    selected: null, // the key selected in the table
    filter: '',
    databases: null, // [{ name, version, stores: [...] }]
    idbOpen: true,
    open: new Set(), // databases opened in the tree
    page: { offset: 0, limit: 50, total: 0, rows: [], keyPath: null },
    usage: null,
  };

  root.innerHTML = `
    <aside class="app-side" id="app-side"></aside>
    <div class="vsplit" id="app-split"></div>
    <section class="app-main" id="app-main"></section>`;
  K.splitter($('#app-split'), $('#app-side'), { axis: 'x', min: 150, max: 0.5, pref: 'appSide' });

  const side = $('#app-side');
  const main = $('#app-main');

  // ---- IndexedDB answers later: a ticket, asked for until it is done.

  async function idb(args) {
    const { ticket } = await rpc('idb.start', args);
    const deadline = Date.now() + 15000;
    for (;;) {
      await new Promise((resolve) => setTimeout(resolve, 40));
      const r = await rpc('idb.result', { ticket });
      if (r.done) {
        if (r.error) throw new Error(r.error);
        return r.value;
      }
      if (Date.now() > deadline) throw new Error('IndexedDB did not answer');
    }
  }

  // ---- The tree.

  function renderSide() {
    const row = (at, label, ic, depth, extra) => `<div class="srow${app.at === at ? ' sel' : ''}" data-at="${esc(at)}" style="padding-left:${10 + depth * 14}px">${extra || '<span class="tw"></span>'}${ic}<span class="nm">${esc(label)}</span></div>`;
    const tw = (open) => `<span class="tw can${open ? ' open' : ''}">${TWISTY}</span>`;
    let html = '<div class="side-title">Application</div>';
    html += row('overview', 'Storage', ICONS.overview, 0);
    html += '<div class="side-title">Storage</div>';
    html += row('local', AREAS.local, ICONS.local, 0);
    html += row('session', AREAS.session, ICONS.session, 0);
    html += row('idb', 'IndexedDB', ICONS.idb, 0, tw(app.idbOpen));
    if (app.idbOpen && app.databases) {
      for (const db of app.databases) {
        const open = app.open.has(db.name);
        html += row(idbAt(db.name), db.name, ICONS.db, 1, db.stores.length ? tw(open) : null);
        if (open) for (const s of db.stores) html += row(idbAt(db.name, s.name), s.name, ICONS.store, 2);
      }
    }
    html += row('cookies', AREAS.cookies, ICONS.cookies, 0);
    side.innerHTML = html;
  }

  side.addEventListener('click', (e) => {
    const r = e.target.closest('.srow');
    if (!r) return;
    const at = r.dataset.at;
    if (e.target.closest('.tw.can')) {
      if (at === 'idb') app.idbOpen = !app.idbOpen;
      else {
        const [name] = parseAt(at);
        if (app.open.has(name)) app.open.delete(name); else app.open.add(name);
      }
      renderSide();
      return;
    }
    go(at).catch(I.fail);
  });

  async function go(at) {
    app.at = at;
    app.selected = null;
    app.page.offset = 0;
    I.remember('appAt', at);
    if (at.startsWith('idb:')) {
      const [name] = parseAt(at);
      app.open.add(name);
      app.idbOpen = true;
    }
    renderSide();
    await show();
  }

  // ---- The right side.

  async function show() {
    const at = app.at;
    if (at === 'overview') return overview();
    if (AREAS[at]) return area(at);
    if (at === 'idb') return databases();
    if (app.databases === null) await loadDatabases();
    const [db, store] = parseAt(at);
    if (store === undefined) return database(db);
    return entries(db, store);
  }

  async function overview() {
    main.innerHTML = '<div class="loading"><span></span><span></span><span></span></div>';
    let u;
    try { u = await rpc('storage.usage'); } catch (e) { main.innerHTML = `<div class="note bad">${esc(e.message)}</div>`; return; }
    app.usage = u;
    if (app.databases === null && u.indexedDB) loadDatabases().catch(I.fail);
    const parts = [['local', '#f2c65c'], ['session', '#6fd3f5'], ['cookies', '#ffb27a']];
    const total = parts.reduce((n, [k]) => n + ((u.usage[k] && u.usage[k].bytes) || 0), 0);
    const bar = total ? parts.map(([k, c]) => {
      const b = (u.usage[k] && u.usage[k].bytes) || 0;
      return b ? `<span style="flex:${b} 1 0;background:${c}"></span>` : '';
    }).join('') : '<span class="none"></span>';
    const legend = parts.map(([k, c]) => {
      const x = u.usage[k] || { count: 0, bytes: 0 };
      return `<div class="legend-row" data-at="${k}"><span class="sw" style="background:${c}"></span><span class="nm">${AREAS[k]}</span><span class="dim">${x.count} item${x.count === 1 ? '' : 's'}</span><span class="b">${K.bytes(x.bytes)}</span></div>`;
    }).join('');
    const dbs = app.databases ? `${app.databases.length} database${app.databases.length === 1 ? '' : 's'}` : u.indexedDB ? 'reading…' : 'not available';
    main.innerHTML = `
      <div class="overview">
        <div class="ov-title">Storage</div>
        <div class="ov-sub">What this page keeps, in this browser.</div>
        <div class="ov-total"><b>${K.bytes(total)}</b> <span class="dim">in storage and cookies</span></div>
        <div class="usage-bar">${bar}</div>
        <div class="legend">${legend}<div class="legend-row" data-at="idb"><span class="sw" style="background:#c3a6ff"></span><span class="nm">IndexedDB</span><span class="dim" id="ov-dbs">${esc(dbs)}</span><span class="b"></span></div></div>
        <div class="ov-actions">
          <button id="ov-clear" class="button danger" data-confirm="Click again to clear everything">${K.icons.remove}<span>Clear site data</span></button>
          <span class="dim">Local and session storage, cookies and every IndexedDB database.</span>
        </div>
      </div>`;
    $$('.legend-row', main).forEach((r) => r.addEventListener('click', () => go(r.dataset.at)));
    K.armed($('#ov-clear'), clearSite);
  }

  async function clearSite() {
    try {
      for (const kind of ['local', 'session', 'cookies']) await rpc('storage.clear', { kind });
      if (app.usage && app.usage.indexedDB) await idb({ action: 'deleteAll' });
      app.databases = null;
      I.toast('Site data cleared');
      await loadDatabases();
      await overview();
    } catch (e) { I.fail(e); }
  }

  async function loadDatabases() {
    try {
      const r = await idb({ action: 'list' });
      app.databases = r.databases || [];
    } catch (e) {
      app.databases = [];
    }
    renderSide();
    const dbs = $('#ov-dbs');
    if (dbs) dbs.textContent = `${app.databases.length} database${app.databases.length === 1 ? '' : 's'}`;
  }

  // Local storage, session storage, cookies: a table of keys and values, the selected value below.
  async function area(kind) {
    let r;
    try { r = await rpc('storage.list', { kind }); } catch (e) { main.innerHTML = `<div class="note bad">${esc(e.message)}</div>`; return; }
    app.items = r.items || [];
    app.bytes = r.bytes || 0;
    const keyName = kind === 'cookies' ? 'Name' : 'Key';
    if (!$('#app-grid', main) || main.dataset.kind !== kind) {
      main.dataset.kind = kind;
      main.innerHTML = `
        <div class="ptool">
          <button id="app-refresh" class="tool" title="Refresh">${K.icons.refresh}</button>
          ${K.searchField('app-filter', 'Filter')}
          <span class="divider"></span>
          <button id="app-add" class="tool" title="Add an entry">${K.icons.add}</button>
          <button id="app-del" class="tool" title="Delete the selected entry (Delete)" disabled>${K.icons.close}</button>
          <button id="app-clear" class="tool" title="Clear all" data-confirm="Clear all?">${K.icons.clear}</button>
          <div class="grow"></div>
          <span id="app-count" class="dim small"></span>
        </div>
        <div class="app-table">
          <div class="grid-head"><div class="c c-key">${keyName}</div><div class="c c-val">Value</div></div>
          <div class="grid-body" id="app-grid" tabindex="0"></div>
        </div>
        <div class="hsplit" id="app-hsplit"></div>
        <div class="app-preview" id="app-preview"></div>`;
      K.splitter($('#app-hsplit'), $('#app-preview'), { axis: 'y', min: 60, max: 0.7, invert: true, pref: 'appPreview' });
      K.wireSearch($('#app-filter'), (v) => { app.filter = v; renderItems(); });
      $('#app-filter').value = app.filter;
      $('#app-refresh').addEventListener('click', () => area(kind));
      $('#app-add').addEventListener('click', () => addEntry(kind));
      $('#app-del').addEventListener('click', () => removeEntry(kind, app.selected));
      K.armed($('#app-clear'), async () => {
        try { await rpc('storage.clear', { kind }); await area(kind); } catch (e) { I.fail(e); }
      });
      const grid = $('#app-grid');
      grid.addEventListener('click', (e) => {
        const row = e.target.closest('.grid-row');
        if (!row || e.target.closest('input')) return;
        app.selected = row.dataset.key;
        renderItems();
      });
      grid.addEventListener('dblclick', (e) => {
        const cell = e.target.closest('.c');
        const row = e.target.closest('.grid-row');
        if (!cell || !row) return;
        editCell(kind, row.dataset.key, cell.classList.contains('c-key') ? 'key' : 'value', cell);
      });
      grid.addEventListener('keydown', (e) => {
        if (e.target.closest('input')) return;
        if ((e.key === 'Delete' || e.key === 'Backspace') && app.selected !== null) { e.preventDefault(); removeEntry(kind, app.selected).catch(I.fail); }
        else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          const list = visibleItems();
          const at = list.findIndex((i) => i.key === app.selected);
          const next = list[Math.max(0, Math.min(list.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))];
          if (next) { app.selected = next.key; renderItems(); }
        } else if (e.key === 'Enter' && app.selected !== null) {
          e.preventDefault();
          const row = $$('.grid-row', grid).find((r) => r.dataset.key === app.selected);
          if (row) editCell(kind, app.selected, 'value', $('.c-val', row));
        }
      });
    }
    renderItems();
  }

  function visibleItems() {
    const f = app.filter.trim().toLowerCase();
    return f ? app.items.filter((i) => i.key.toLowerCase().includes(f) || i.value.toLowerCase().includes(f)) : app.items;
  }

  function renderItems() {
    const grid = $('#app-grid');
    if (!grid) return;
    const list = visibleItems();
    if (!list.length) {
      grid.innerHTML = K.emptyState(ICONS[main.dataset.kind] || '', app.items.length ? 'Nothing matches' : 'No entries',
        app.items.length ? 'Change the filter to see the others.' : 'The page keeps nothing here yet. <b>+</b> adds an entry.');
    } else {
      grid.innerHTML = list.map((i) => `<div class="grid-row${i.key === app.selected ? ' sel' : ''}" data-key="${esc(i.key)}">` +
        `<div class="c c-key">${esc(i.key)}</div><div class="c c-val">${esc(i.value.length > 300 ? i.value.slice(0, 300) + '…' : i.value)}</div></div>`).join('');
    }
    $('#app-count').textContent = `${app.items.length} item${app.items.length === 1 ? '' : 's'} · ${K.bytes(app.bytes)}`;
    $('#app-del').disabled = app.selected === null;
    preview(app.items.find((i) => i.key === app.selected));
  }

  function preview(item) {
    const p = $('#app-preview');
    if (!p) return;
    if (!item) { p.innerHTML = '<div class="pv-empty">Select a value to preview it</div>'; return; }
    let parsed;
    try { parsed = JSON.parse(item.value); } catch (e) { parsed = undefined; }
    const head = `<div class="pv-head"><span class="nm">${esc(item.key)}</span><span class="dim">${K.bytes(item.size)}${item.truncated ? ' · only its start is shown' : ''}</span></div>`;
    if (parsed !== undefined && parsed !== null && typeof parsed === 'object') {
      p.innerHTML = head + '<div class="jt-host"></div>';
      K.jsonTree($('.jt-host', p), parsed);
    } else {
      p.innerHTML = head + `<div class="pv-text">${esc(item.value)}</div>`;
    }
  }

  // A cell edited in place: Enter keeps it, Escape leaves it. A key renamed takes its value along.
  function editCell(kind, key, which, cell) {
    const item = app.items.find((i) => i.key === key);
    if (!item || item.truncated) { if (item) I.toast('This value is too long to edit here'); return; }
    const input = document.createElement('input');
    input.className = 'edit cell-edit';
    input.value = which === 'key' ? item.key : item.value;
    input.spellcheck = false;
    cell.innerHTML = '';
    cell.appendChild(input);
    input.focus();
    input.select();
    let done = false;
    const finish = async (ok) => {
      if (done) return;
      done = true;
      const v = input.value;
      if (ok && v !== (which === 'key' ? item.key : item.value)) {
        if (which === 'key' && !v) { renderItems(); return; }
        try {
          if (which === 'key') await rpc('storage.set', { kind, key: v, value: item.value, old: item.key });
          else await rpc('storage.set', { kind, key: item.key, value: v });
          app.selected = which === 'key' ? v : item.key;
        } catch (e) { I.fail(e); }
        await area(kind);
      } else renderItems();
    };
    input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') { e.preventDefault(); finish(true).catch(I.fail); }
      if (e.key === 'Escape') { e.preventDefault(); finish(false).catch(I.fail); }
      if (e.key === 'Tab' && which === 'key') {
        e.preventDefault();
        finish(true).catch(I.fail);
      }
    });
    input.addEventListener('blur', () => finish(true));
  }

  async function addEntry(kind) {
    let key = 'key';
    for (let n = 1; app.items.some((i) => i.key === key); n++) key = `key${n}`;
    try {
      await rpc('storage.set', { kind, key, value: '' });
      app.selected = key;
      await area(kind);
      const row = $$('#app-grid .grid-row').find((r) => r.dataset.key === key);
      if (row) editCell(kind, key, 'key', $('.c-key', row));
    } catch (e) { I.fail(e); }
  }

  async function removeEntry(kind, key) {
    if (key === null) return;
    const list = visibleItems();
    const at = list.findIndex((i) => i.key === key);
    try {
      await rpc('storage.remove', { kind, key });
      const next = list[at + 1] || list[at - 1];
      app.selected = next ? next.key : null;
      await area(kind);
    } catch (e) { I.fail(e); }
  }

  // ---- IndexedDB.

  async function databases() {
    main.dataset.kind = '';
    main.innerHTML = '<div class="loading"><span></span><span></span><span></span></div>';
    await loadDatabases();
    const list = app.databases || [];
    main.innerHTML = `
      <div class="ptool"><button id="idb-refresh" class="tool" title="Refresh">${K.icons.refresh}</button><span class="ptitle">IndexedDB</span></div>
      <div class="cards">${list.length ? list.map((d) => `<div class="card" data-at="${esc(idbAt(d.name))}">${ICONS.db}<div><div class="nm">${esc(d.name)}</div><div class="dim">version ${esc(d.version)} · ${d.stores.length} object store${d.stores.length === 1 ? '' : 's'}${d.error ? ` · <span class="bad">${esc(d.error)}</span>` : ''}</div></div></div>`).join('')
        : K.emptyState(ICONS.idb, 'No database', 'The page has opened no IndexedDB database.')}</div>`;
    $('#idb-refresh').addEventListener('click', databases);
    $$('.card', main).forEach((c) => c.addEventListener('click', () => go(c.dataset.at)));
  }

  function database(name) {
    main.dataset.kind = '';
    const db = (app.databases || []).find((d) => d.name === name);
    if (!db) { main.innerHTML = '<div class="note">This database is gone.</div>'; return; }
    const stores = db.stores.map((s) => `<div class="grid-row" data-at="${esc(idbAt(name, s.name))}"><div class="c c-key">${ICONS.store}<span class="nm">${esc(s.name)}</span></div>` +
      `<div class="c c-kp">${esc(s.keyPath === null ? '(out-of-line)' : JSON.stringify(s.keyPath))}</div><div class="c c-ai">${s.autoIncrement ? 'yes' : 'no'}</div>` +
      `<div class="c c-ix">${esc(s.indexes.join(', ') || '—')}</div><div class="c c-cnt num">${s.count}</div></div>`).join('');
    main.innerHTML = `
      <div class="ptool"><span class="ptitle">${ICONS.db}${esc(name)}</span><span class="dim small">version ${esc(db.version)}</span><div class="grow"></div>
        <button id="idb-drop" class="button danger small" data-confirm="Click again to delete">${K.icons.remove}<span>Delete database</span></button></div>
      <div class="app-table">
        <div class="grid-head"><div class="c c-key">Object store</div><div class="c c-kp">Key path</div><div class="c c-ai">Auto increment</div><div class="c c-ix">Indexes</div><div class="c c-cnt num">Entries</div></div>
        <div class="grid-body">${stores || K.emptyState(ICONS.store, 'No object store', '')}</div>
      </div>`;
    $$('.grid-row', main).forEach((r) => r.addEventListener('click', () => go(r.dataset.at)));
    K.armed($('#idb-drop'), async () => {
      try {
        await idb({ action: 'delete', db: name });
        I.toast(`${name} deleted`);
        await loadDatabases();
        await go('idb');
      } catch (e) { I.fail(e); }
    });
  }

  async function entries(db, store) {
    main.dataset.kind = '';
    if (!$('#idb-grid', main) || main.dataset.store !== `${db}:${store}`) {
      main.dataset.store = `${db}:${store}`;
      main.innerHTML = `
        <div class="ptool">
          <button id="idb-refresh" class="tool" title="Refresh">${K.icons.refresh}</button>
          <span class="divider"></span>
          <button id="idb-prev" class="tool" title="Previous page">${K.icons.prev}</button>
          <span id="idb-range" class="dim small range"></span>
          <button id="idb-next" class="tool" title="Next page">${K.icons.next}</button>
          <span class="divider"></span>
          <button id="idb-del" class="tool" title="Delete the selected entry (Delete)" disabled>${K.icons.close}</button>
          <button id="idb-clear" class="tool" title="Clear the object store" data-confirm="Clear the store?">${K.icons.clear}</button>
          <div class="grow"></div>
          <span class="dim small">${esc(db)} › ${esc(store)}</span>
        </div>
        <div class="app-table">
          <div class="grid-head"><div class="c c-n num">#</div><div class="c c-key">Key</div><div class="c c-val">Value</div></div>
          <div class="grid-body" id="idb-grid" tabindex="0"></div>
        </div>
        <div class="hsplit" id="app-hsplit"></div>
        <div class="app-preview" id="app-preview"></div>`;
      K.splitter($('#app-hsplit'), $('#app-preview'), { axis: 'y', min: 60, max: 0.7, invert: true, pref: 'appPreview' });
      $('#idb-refresh').addEventListener('click', () => entries(db, store));
      $('#idb-prev').addEventListener('click', () => { app.page.offset = Math.max(0, app.page.offset - app.page.limit); entries(db, store).catch(I.fail); });
      $('#idb-next').addEventListener('click', () => { app.page.offset += app.page.limit; entries(db, store).catch(I.fail); });
      $('#idb-del').addEventListener('click', () => deleteEntry(db, store));
      K.armed($('#idb-clear'), async () => {
        try { await idb({ action: 'clear', db, store }); app.page.offset = 0; await Promise.all([entries(db, store), loadDatabases()]); } catch (e) { I.fail(e); }
      });
      const grid = $('#idb-grid');
      grid.addEventListener('click', (e) => {
        const row = e.target.closest('.grid-row');
        if (!row) return;
        app.selected = Number(row.dataset.i);
        renderEntries();
      });
      grid.addEventListener('keydown', (e) => {
        if ((e.key === 'Delete' || e.key === 'Backspace') && app.selected !== null) { e.preventDefault(); deleteEntry(db, store).catch(I.fail); }
        else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          const n = app.page.rows.length;
          if (!n) return;
          app.selected = Math.max(0, Math.min(n - 1, (app.selected === null ? -1 : app.selected) + (e.key === 'ArrowDown' ? 1 : -1)));
          renderEntries();
        }
      });
      $('#idb-grid').innerHTML = '<div class="loading"><span></span><span></span><span></span></div>';
    }
    try {
      const r = await idb({ action: 'entries', db, store, offset: app.page.offset, limit: app.page.limit });
      Object.assign(app.page, { rows: r.rows || [], total: r.total || 0, keyPath: r.keyPath });
    } catch (e) {
      $('#idb-grid').innerHTML = `<div class="note bad">${esc(e.message)}</div>`;
      return;
    }
    if (app.selected !== null && app.selected >= app.page.rows.length) app.selected = null;
    renderEntries();
  }

  function renderEntries() {
    const grid = $('#idb-grid');
    if (!grid) return;
    const { rows, offset, total, limit } = app.page;
    grid.innerHTML = rows.length
      ? rows.map((r, i) => `<div class="grid-row${i === app.selected ? ' sel' : ''}" data-i="${i}"><div class="c c-n num">${offset + i}</div><div class="c c-key">${esc(r.key)}</div><div class="c c-val">${esc(r.value)}</div></div>`).join('')
      : K.emptyState(ICONS.store, 'No entries', 'This object store is empty.');
    $('#idb-range').textContent = total ? `${offset + 1}–${Math.min(total, offset + rows.length)} of ${total}` : '0 of 0';
    $('#idb-prev').disabled = offset === 0;
    $('#idb-next').disabled = offset + limit >= total;
    $('#idb-del').disabled = app.selected === null;
    const r = app.selected === null ? null : rows[app.selected];
    const p = $('#app-preview');
    if (!r) { p.innerHTML = '<div class="pv-empty">Select an entry to preview it</div>'; return; }
    const head = `<div class="pv-head"><span class="nm">${esc(r.key)}</span></div>`;
    if (r.tree && typeof r.tree === 'object') {
      p.innerHTML = head + '<div class="jt-host"></div>';
      K.jsonTree($('.jt-host', p), r.tree);
    } else {
      p.innerHTML = head + `<div class="pv-text mono">${esc(r.value)}</div>`;
    }
  }

  async function deleteEntry(db, store) {
    const r = app.selected === null ? null : app.page.rows[app.selected];
    if (!r) return;
    try {
      await idb({ action: 'deleteEntry', db, store, key: r.primaryKey });
      await Promise.all([entries(db, store), loadDatabases()]);
    } catch (e) { I.fail(e); }
  }

  I.on('view', ({ view }) => {
    if (view !== 'application') return;
    renderSide();
    show().catch(I.fail);
  });

  I.on('hello', () => {
    if (!I.has('storage')) return;
    if (typeof I.prefs.appAt === 'string') app.at = I.prefs.appAt;
    if (I.view === 'application') { renderSide(); show().catch(I.fail); }
  });
})();
