// The Sources panel (docs/inspector.md, "Sources"): the site's files as a tree and the page's inline scripts and
// styles; a file opens in a tab, its lines numbered and coloured (an image shown, a binary file named). The Network
// panel's initiators open their line here.
(() => {
  'use strict';
  const I = globalThis.__inspector;
  const K = globalThis.__panelsKit;
  const { $, $$, esc, rpc } = I;
  const root = $('#sources');

  const src = {
    list: null, // sources.list's answer
    open: [], // [{ key, label, path?, node? }]
    active: null,
    folders: new Set(), // folders opened in the tree
    filter: '',
    cache: new Map(), // key → sources.read's answer
    reveal: null, // { key, line } to show once the file is drawn
    pick: 0, // the match chosen while filtering
  };

  root.innerHTML = `
    <aside class="src-side" id="src-side">
      <div class="ptool">${K.searchField('src-filter', 'Filter files (Cmd+P)')}</div>
      <div class="src-tree" id="src-tree" tabindex="0"></div>
    </aside>
    <div class="vsplit" id="src-split"></div>
    <section class="src-main">
      <nav class="src-tabs" id="src-tabs"></nav>
      <div class="src-view" id="src-view"></div>
      <div class="pstatus" id="src-status"></div>
    </section>`;
  K.splitter($('#src-split'), $('#src-side'), { axis: 'x', min: 150, max: 0.6, pref: 'srcSide' });

  const tree = $('#src-tree');
  const view = $('#src-view');

  const FOLDER = '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M1.75 4.25c0-.55.45-1 1-1h3.5l1.5 1.5h5.5c.55 0 1 .45 1 1v6.5c0 .55-.45 1-1 1h-10.5c-.55 0-1-.45-1-1z" fill="none" stroke="#7c9cff" stroke-width="1.4" stroke-linejoin="round"/></svg>';
  const FOLDER_OPEN = '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M1.75 12.25v-8c0-.55.45-1 1-1h3.5l1.5 1.5h4.5c.55 0 1 .45 1 1v1M1.75 12.25l1.6-4.6c.15-.4.5-.65.95-.65h9.2c.7 0 1.2.7.95 1.35l-1.3 3.4c-.15.4-.5.5-.95.5z" fill="none" stroke="#7c9cff" stroke-width="1.4" stroke-linejoin="round"/></svg>';
  const SITE = '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M2.75 2.75h10.5v10.5H2.75zM2.75 5.75h10.5" fill="none" stroke="#9ba2ae" stroke-width="1.4" stroke-linejoin="round"/></svg>';
  const BRACES = '<svg viewBox="0 0 16 16" width="14" height="14"><path d="M5.5 2.75c-1.4 0-2 .6-2 1.9v1.7c0 .9-.5 1.4-1.25 1.65.75.25 1.25.75 1.25 1.65v1.7c0 1.3.6 1.9 2 1.9M10.5 2.75c1.4 0 2 .6 2 1.9v1.7c0 .9.5 1.4 1.25 1.65-.75.25-1.25.75-1.25 1.65v1.7c0 1.3-.6 1.9-2 1.9" fill="none" stroke="#f2c65c" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  const TWISTY = '<svg viewBox="0 0 10 10" width="8" height="8"><path d="M3 2l4 3-4 3z" fill="currentColor"/></svg>';
  const LANG_COLOR = { js: '#f2c65c', css: '#c3a6ff', html: '#7cb7ff', json: '#6fdc97', text: '#9ba2ae' };
  function fileIcon(mime, path) {
    const image = /^image\//.test(mime);
    const color = image ? '#6fdc97' : LANG_COLOR[K.langOf(mime, path)];
    const d = image
      ? 'M2.75 3.75c0-.55.45-1 1-1h8.5c.55 0 1 .45 1 1v8.5c0 .55-.45 1-1 1h-8.5c-.55 0-1-.45-1-1zM2.75 11l3-3 2.5 2.5 1.75-1.75 3.25 3.25'
      : 'M9.25 1.75H4.5c-.7 0-1.25.55-1.25 1.25v10c0 .7.55 1.25 1.25 1.25h7c.7 0 1.25-.55 1.25-1.25V5.25zM9.25 1.75v3.5h3.5';
    return `<svg viewBox="0 0 16 16" width="14" height="14"><path d="${d}" fill="none" stroke="${color}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  }

  // ---- The tree.

  async function load() {
    try { src.list = await rpc('sources.list'); } catch (e) { tree.innerHTML = `<div class="note bad">${esc(e.message)}</div>`; return; }
    // The page's folder opened, the first time.
    if (!src.folders.size && src.list.page) {
      const parts = src.list.page.split('/');
      src.folders.add('');
      for (let i = 1; i < parts.length; i++) src.folders.add(parts.slice(0, i).join('/'));
      src.folders.add('#inline');
    }
    renderTree();
  }

  function build(files) {
    const top = { dirs: new Map(), files: [] };
    for (const f of files) {
      const parts = f.path.split('/');
      let node = top;
      for (let i = 0; i < parts.length - 1; i++) {
        if (!node.dirs.has(parts[i])) node.dirs.set(parts[i], { dirs: new Map(), files: [] });
        node = node.dirs.get(parts[i]);
      }
      node.files.push(f);
    }
    return top;
  }

  function renderTree() {
    const l = src.list;
    if (!l) return;
    const f = src.filter.trim().toLowerCase();
    let html = '';
    if (f) {
      // Filtering: a flat list of the files whose path holds the text, as Cmd+P lists them.
      const matches = l.files.filter((x) => x.path.toLowerCase().includes(f)).slice(0, 300);
      const inl = (l.inline || []).filter((x) => x.label.toLowerCase().includes(f));
      src.pick = Math.min(src.pick, Math.max(0, matches.length + inl.length - 1));
      let i = 0;
      for (const x of matches) {
        const at = x.path.lastIndexOf('/');
        html += `<div class="srow flat${i++ === src.pick ? ' pick' : ''}" data-key="f:${esc(x.path)}">${fileIcon(x.mime, x.path)}<span class="nm">${esc(x.path.slice(at + 1))}</span><span class="dim">${esc(at > 0 ? x.path.slice(0, at) : '')}</span></div>`;
      }
      for (const x of inl) html += `<div class="srow flat${i++ === src.pick ? ' pick' : ''}" data-key="n:${esc(x.node)}">${BRACES}<span class="nm">${esc(x.label)}</span></div>`;
      if (!i) html = '<div class="pv-empty">No file matches</div>';
      tree.innerHTML = html;
      return;
    }
    const row = (depth, inner, attrs) => `<div class="srow" ${attrs} style="padding-left:${8 + depth * 14}px">${inner}</div>`;
    const tw = (open) => `<span class="tw can${open ? ' open' : ''}">${TWISTY}</span>`;
    function walk(node, prefix, depth) {
      const names = Array.from(node.dirs.keys()).sort((a, b) => a.localeCompare(b));
      for (const name of names) {
        const p = prefix ? `${prefix}/${name}` : name;
        const open = src.folders.has(p);
        html += row(depth, `${tw(open)}${open ? FOLDER_OPEN : FOLDER}<span class="nm">${esc(name)}</span>`, `data-folder="${esc(p)}"`);
        if (open) walk(node.dirs.get(name), p, depth + 1);
      }
      for (const x of node.files) {
        const key = `f:${x.path}`;
        const name = x.path.slice(x.path.lastIndexOf('/') + 1);
        html += row(depth, `<span class="tw"></span>${fileIcon(x.mime, x.path)}<span class="nm${x.path === l.page ? ' page' : ''}">${esc(name)}</span>`,
          `data-key="${esc(key)}" title="${esc(x.path)} · ${K.bytes(x.size)}"`);
      }
    }
    if (l.root !== null && l.root !== undefined) {
      const open = src.folders.has('');
      html += row(0, `${tw(open)}${SITE}<span class="nm">${esc(l.root)}</span>`, 'data-folder=""');
      if (open) walk(build(l.files), '', 1);
      if (l.truncated) html += '<div class="note small">Only the first files of the folder are listed.</div>';
    }
    if ((l.inline || []).length) {
      const open = src.folders.has('#inline');
      html += row(0, `${tw(open)}${BRACES}<span class="nm">Inline in the page</span>`, 'data-folder="#inline"');
      if (open) for (const x of l.inline) html += row(1, `<span class="tw"></span>${BRACES}<span class="nm">${esc(x.label)}</span>`, `data-key="n:${esc(x.node)}" title="${K.bytes(x.size)}"`);
    }
    if (!html) html = K.emptyState(K.icons.file, 'No sources', 'The page has no site folder and no inline script.');
    tree.innerHTML = html;
    markActive();
  }

  function markActive() {
    for (const r of $$('.srow[data-key]', tree)) r.classList.toggle('sel', r.dataset.key === src.active);
  }

  tree.addEventListener('click', (e) => {
    const r = e.target.closest('.srow');
    if (!r) return;
    if (r.dataset.folder !== undefined) {
      const p = r.dataset.folder;
      if (src.folders.has(p)) src.folders.delete(p); else src.folders.add(p);
      renderTree();
      return;
    }
    if (r.dataset.key) openKey(r.dataset.key).catch(I.fail);
  });

  K.wireSearch($('#src-filter'), (v) => { src.filter = v; src.pick = 0; renderTree(); });
  $('#src-filter').addEventListener('keydown', (e) => {
    if (!src.filter) return;
    const rows = $$('.srow[data-key]', tree);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      src.pick = Math.max(0, Math.min(rows.length - 1, src.pick + (e.key === 'ArrowDown' ? 1 : -1)));
      renderTree();
    } else if (e.key === 'Enter' && rows[src.pick]) {
      e.preventDefault();
      openKey(rows[src.pick].dataset.key).catch(I.fail);
    }
  });

  // ---- Open files.

  function labelOf(key) {
    if (key.startsWith('f:')) return key.slice(key.lastIndexOf('/') + 1).replace(/^f:/, '');
    const x = ((src.list && src.list.inline) || []).find((i) => `n:${i.node}` === key);
    return x ? x.label : key;
  }

  async function openKey(key, line) {
    if (!src.open.some((o) => o.key === key)) {
      src.open.push({ key, label: labelOf(key) });
      if (src.open.length > 12) src.open.shift();
    }
    src.active = key;
    src.reveal = line > 0 ? { key, line } : null;
    I.remember('srcOpen', src.open.map((o) => o.key));
    I.remember('srcActive', key);
    renderTabs();
    markActive();
    await renderFile();
  }

  function closeKey(key) {
    const at = src.open.findIndex((o) => o.key === key);
    if (at < 0) return;
    src.open.splice(at, 1);
    if (src.active === key) {
      const next = src.open[at] || src.open[at - 1];
      src.active = next ? next.key : null;
    }
    I.remember('srcOpen', src.open.map((o) => o.key));
    I.remember('srcActive', src.active);
    renderTabs();
    markActive();
    renderFile().catch(I.fail);
  }

  function renderTabs() {
    const nav = $('#src-tabs');
    nav.innerHTML = src.open.map((o) => {
      const mime = o.key.startsWith('n:') ? 'text/javascript' : ((src.list && src.list.files.find((f) => `f:${f.path}` === o.key)) || {}).mime;
      const ic = o.key.startsWith('n:') ? BRACES : fileIcon(mime || '', o.key);
      return `<div class="stab${o.key === src.active ? ' on' : ''}" data-key="${esc(o.key)}" title="${esc(o.key.slice(2))}">${ic}<span>${esc(o.label)}</span><button class="x" title="Close">${K.icons.close}</button></div>`;
    }).join('');
    nav.style.display = src.open.length ? '' : 'none';
  }

  $('#src-tabs').addEventListener('click', (e) => {
    const t = e.target.closest('.stab');
    if (!t) return;
    if (e.target.closest('.x')) { closeKey(t.dataset.key); return; }
    if (t.dataset.key !== src.active) openKey(t.dataset.key).catch(I.fail);
  });

  async function read(key) {
    if (src.cache.has(key)) return src.cache.get(key);
    const args = key.startsWith('f:') ? { path: key.slice(2) } : { node: key.slice(2) };
    const r = await rpc('sources.read', args);
    src.cache.set(key, r);
    return r;
  }

  async function renderFile() {
    const key = src.active;
    const status = $('#src-status');
    status.style.display = key ? '' : 'none';
    if (!key) {
      view.innerHTML = K.emptyState(K.icons.file, 'Open a file', 'Choose one in the tree, or press <b>Cmd+P</b> and type its name.');
      status.innerHTML = '';
      return;
    }
    view.innerHTML = '<div class="loading"><span></span><span></span><span></span></div>';
    let r;
    try { r = await read(key); } catch (e) {
      view.innerHTML = `<div class="note bad">${esc(e.message)}</div>`;
      status.innerHTML = '';
      return;
    }
    if (src.active !== key) return;
    const path = key.slice(2);
    if (r.base64 && /^image\//.test(r.mime)) {
      view.innerHTML = `<div class="img-preview"><div class="checker"><img src="data:${esc(r.mime)};base64,${r.base64}" alt=""></div><div class="img-caption">${esc(path)}</div></div>`;
      const img = $('img', view);
      img.addEventListener('load', () => {
        if (img.naturalWidth) $('.img-caption', view).textContent = `${img.naturalWidth} × ${img.naturalHeight} · ${K.bytes(r.size)}`;
      });
      status.innerHTML = `<b>${K.bytes(r.size)}</b><span class="sep">│</span>${esc(r.mime)}`;
      return;
    }
    if (r.text === undefined) {
      view.innerHTML = `<div class="note">${esc(path)} is a binary file of ${esc(K.bytes(r.size))}: not shown.</div>`;
      status.innerHTML = `<b>${K.bytes(r.size)}</b><span class="sep">│</span>${esc(r.mime)}`;
      return;
    }
    view.innerHTML = '<div class="code-host"></div>';
    const host = $('.code-host', view);
    // 400 lines at a time: every line shown is laid out and kept by the inspector's page (scalpel.flet's 2,995 lines
    // whole took the inspector's window from 91 to over 300 MB with the faces they kept); a line to reveal, and 50 after.
    const reveal = src.reveal && src.reveal.key === key ? src.reveal.line + 50 : 0;
    const { total } = K.codeView(host, r.text, { lang: K.langOf(r.mime, path), max: 400, first: reveal });
    status.innerHTML = `<b>${total}</b> line${total === 1 ? '' : 's'}<span class="sep">│</span><b>${K.bytes(r.size)}</b><span class="sep">│</span>${esc(r.mime)}` +
      (r.truncated ? '<span class="sep">│</span><span class="warn-text">only its start is shown</span>' : '');
    if (src.reveal && src.reveal.key === key) {
      const line = src.reveal.line;
      src.reveal = null;
      const ln = $$('.ln', host)[line - 1];
      const num = $$('.gutter div', host)[line - 1];
      if (ln) {
        ln.classList.add('hl');
        if (num) num.classList.add('hl');
        const y = ln.offsetTop - view.clientHeight / 3;
        view.scrollTop = Math.max(0, y);
      }
    } else view.scrollTop = 0;
  }

  // ---- From the other panels: a file's address (and a line) to show.

  function keyOfUrl(url) {
    const l = src.list;
    if (!l) return null;
    let path = String(url || '');
    if (/^file:/.test(path)) {
      try { path = decodeURIComponent(new URL(path).pathname); } catch (e) { /* as it is */ }
    }
    path = path.replace(/\\/g, '/').split(/[?#]/)[0];
    let best = null;
    for (const f of l.files) {
      if ((path === f.path || path.endsWith('/' + f.path)) && (!best || f.path.length > best.length)) best = f.path;
    }
    return best ? `f:${best}` : null;
  }

  I.on('source.reveal', async ({ url, line }) => {
    if (!src.list) await load();
    const key = keyOfUrl(url);
    if (!key) { I.toast('This file is not one of the site\'s'); return; }
    // Its folders opened, so the tree shows it.
    const parts = key.slice(2).split('/');
    src.folders.add('');
    for (let i = 1; i < parts.length; i++) src.folders.add(parts.slice(0, i).join('/'));
    renderTree();
    openKey(key, line).catch(I.fail);
  });

  document.addEventListener('keydown', (e) => {
    if (I.view !== 'sources') return;
    const mod = e.metaKey || e.ctrlKey;
    if (mod && !e.shiftKey && (e.key === 'p' || e.key === 'P' || e.key === 'f' || e.key === 'F')) {
      e.preventDefault();
      e.stopImmediatePropagation();
      $('#src-filter').focus();
      $('#src-filter').select();
    } else if (mod && e.altKey && (e.key === 'w' || e.key === 'W') && src.active) {
      e.preventDefault();
      closeKey(src.active);
    }
  }, true);

  let first = true;
  I.on('view', async ({ view: v }) => {
    if (v !== 'sources') return;
    await load();
    if (first) {
      first = false;
      // The files left open last time, else the page.
      const keys = Array.isArray(I.prefs.srcOpen) ? I.prefs.srcOpen.filter((k) => typeof k === 'string' && k.startsWith('f:')) : [];
      const known = keys.filter((k) => src.list.files.some((f) => `f:${f.path}` === k));
      src.open = known.map((k) => ({ key: k, label: labelOf(k) }));
      const active = known.includes(I.prefs.srcActive) ? I.prefs.srcActive : known[0] || (src.list.page ? `f:${src.list.page}` : null);
      if (active && !src.open.some((o) => o.key === active)) src.open.push({ key: active, label: labelOf(active) });
      src.active = active;
      renderTabs();
      markActive();
      if (!src.reveal) renderFile().catch(I.fail);
    }
  });
})();
