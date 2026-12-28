// The Network panel (docs/inspector.md, "Network"): what the page loads (its document's files, read from the site) and
// what its scripts ask for (fetch, XMLHttpRequest, WebSocket, recorded in the page's world), as DevTools lists them:
// a table with a waterfall, filters by type and text, and a request's headers, payload, preview, response or messages.
(() => {
  'use strict';
  const I = globalThis.__inspector;
  const K = globalThis.__panelsKit;
  const { $, $$, esc, rpc } = I;
  const root = $('#network');

  // The types, as DevTools' filter bar names them; a record's kind falls in one.
  const TYPES = [
    ['all', 'All'], ['fetch', 'Fetch/XHR'], ['document', 'Doc'], ['stylesheet', 'CSS'], ['script', 'JS'],
    ['font', 'Font'], ['image', 'Img'], ['media', 'Media'], ['websocket', 'WS'], ['other', 'Other'],
  ];
  // A request that went wrong, as DevTools reddens it: it failed, or the server answered with an error (4xx, 5xx).
  const bad = (r) => r.state === 'failed' || r.status >= 400;
  const typeOf = (r) => {
    if (r.kind === 'fetch' || r.kind === 'xhr') return 'fetch';
    if (['document', 'stylesheet', 'script', 'font', 'image', 'media', 'websocket'].includes(r.kind)) return r.kind;
    return 'other';
  };

  // A document's file is no request: the host read it from the site as it compiled the page, and lists it from the DOM.
  const COMPILED = 'Read from the site\'s folder as the page was compiled: no request was made';
  // A page from the web's: the browser asked for it, and gave the page its file.
  const ASKED = 'Asked by the browser for the page, which was given its file: its headers and its times are not kept here';

  const net = {
    records: new Map(), // id → record
    order: [], // ids, first seen first
    epoch: null,
    seq: 0,
    recording: true,
    scripts: false,
    selected: null,
    tab: 'headers',
    filter: '',
    types: new Set(['all']),
    sort: null, // { key, dir }
    bodies: new Map(), // id → { state, body } (the record's state when it was read)
    started: false,
  };

  root.innerHTML = `
    <div class="ptool">
      <button id="net-record" class="tool rec" title="Stop recording network log (Cmd+E)"><span class="dot"></span></button>
      <button id="net-clear" class="tool" title="Clear network log">${K.icons.clear}</button>
      <span class="divider"></span>
      ${K.searchField('net-filter', 'Filter')}
      <div id="net-types" class="chips">${TYPES.map(([k, l]) => `<button data-type="${k}"${k === 'all' ? ' class="on"' : ''}>${l}</button>`).join('')}</div>
    </div>
    <div class="net-body">
      <div class="net-list">
        <div class="grid-head" id="net-head">
          <div class="c c-name" data-sort="name">Name</div>
          <div class="c c-status" data-sort="status">Status</div>
          <div class="c c-type" data-sort="type">Type</div>
          <div class="c c-init" data-sort="initiator">Initiator</div>
          <div class="c c-size num" data-sort="size">Size</div>
          <div class="c c-time num" data-sort="time">Time</div>
          <div class="c c-fall" data-sort="start">Waterfall</div>
        </div>
        <div class="grid-body" id="net-rows" tabindex="0"></div>
      </div>
      <div class="vsplit" id="net-split"></div>
      <div class="net-detail" id="net-detail">
        <div class="detail-head">
          <button id="net-close" class="tool" title="Close (Escape)">${K.icons.close}</button>
          <nav id="net-tabs" class="tabstrip tabs"></nav>
          <div class="grow"></div>
          <button id="net-open-source" class="tool" title="Open in the Sources panel">${K.icons.file}</button>
        </div>
        <div class="detail-body" id="net-pane"></div>
      </div>
    </div>
    <div class="pstatus" id="net-summary"></div>`;

  const rows = $('#net-rows');
  const detail = $('#net-detail');
  K.splitter($('#net-split'), detail, { axis: 'x', min: 260, max: 0.8, invert: true, pref: 'netDetail' });

  // ---- Reading the log.

  async function poll() {
    let r;
    try { r = await rpc('network.list', { since: net.seq, epoch: net.epoch === null ? undefined : net.epoch }); } catch (e) { return; }
    let changed = false;
    if (r.full || r.epoch !== net.epoch) {
      net.records.clear();
      net.order = [];
      net.bodies.clear();
      changed = true;
    }
    net.epoch = r.epoch;
    net.seq = r.seq;
    for (const rec of r.records || []) {
      if (!net.records.has(rec.id)) net.order.push(rec.id);
      net.records.set(rec.id, rec);
      changed = true;
    }
    if (net.recording !== r.recording || net.scripts !== r.scripts) changed = true;
    net.recording = r.recording;
    net.scripts = r.scripts;
    const failures = net.order.reduce((n, id) => n + (bad(net.records.get(id)) ? 1 : 0), 0);
    const pill = $('#network-count');
    pill.textContent = failures ? String(failures) : '';
    pill.title = failures ? `${failures} request${failures === 1 ? '' : 's'} went wrong` : '';
    // A pending request's bar grows while it waits.
    const pending = net.order.some((id) => /pending|loading|open/.test(net.records.get(id).state));
    if (changed || pending) {
      if (I.view === 'network') render();
      if (changed && net.selected && net.records.has(net.selected) && I.view === 'network') renderDetail(false);
    }
  }

  const visible = () => I.view === 'network';
  const pollNow = K.every(500, poll, visible);
  // The failures' count on the pill, while another panel is shown.
  K.every(2500, poll, () => !visible() && I.has('network'));

  // ---- The table.

  function nameOf(url) {
    if (/^data:/.test(url)) return url.slice(0, 40) + (url.length > 40 ? '…' : '');
    try {
      const u = new URL(url);
      const parts = u.pathname.split('/').filter(Boolean);
      let name = parts.length ? decodeURIComponent(parts[parts.length - 1]) : u.host || url;
      if (u.search) name += u.search;
      return name;
    } catch (e) {
      return url;
    }
  }

  function typeLabel(r) {
    if (r.kind === 'image') {
      const sub = String(r.mime || '').split('/')[1];
      return sub ? sub.replace('+xml', '') : 'image';
    }
    return r.kind || 'other';
  }

  function statusText(r) {
    if (r.state === 'pending' || r.state === 'loading') return '<span class="dim">(pending)</span>';
    if (r.state === 'failed') return `<span class="bad">${r.status ? esc(r.status) : '(failed)'}</span>`;
    if (!r.status) return `<span class="dim">${esc(r.statusText || '—')}</span>`;
    return `<span class="${r.status >= 400 ? 'bad' : ''}">${esc(r.status)}</span>`;
  }

  // "app.js:12" from a stack line ("load (file:///site/app.js:12:5)").
  function initiatorOf(r) {
    const text = String(r.initiator || '');
    const m = text.match(/(\S+?):(\d+)(?::\d+)?\)?$/);
    if (!m) return { label: text, url: null, line: 0 };
    const url = m[1].replace(/^\(/, '').replace(/^.*?\((?=\w+:)/, '');
    return { label: `${nameOf(url)}:${m[2]}`, url, line: Number(m[2]) };
  }

  const KIND_ICON = {
    document: ['#7cb7ff', 'M9.25 1.75H4.5c-.7 0-1.25.55-1.25 1.25v10c0 .7.55 1.25 1.25 1.25h7c.7 0 1.25-.55 1.25-1.25V5.25zM9.25 1.75v3.5h3.5M5.5 8.5h5M5.5 11h3.5'],
    stylesheet: ['#c3a6ff', 'M9.25 1.75H4.5c-.7 0-1.25.55-1.25 1.25v10c0 .7.55 1.25 1.25 1.25h7c.7 0 1.25-.55 1.25-1.25V5.25zM9.25 1.75v3.5h3.5M6.5 8l-.5 4.5M9 8l-.5 4.5M5.25 9.5h4.5M5 11h4.5'],
    script: ['#f2c65c', 'M9.25 1.75H4.5c-.7 0-1.25.55-1.25 1.25v10c0 .7.55 1.25 1.25 1.25h7c.7 0 1.25-.55 1.25-1.25V5.25zM9.25 1.75v3.5h3.5M6.75 8.25L5.25 9.75l1.5 1.5M9.25 8.25l1.5 1.5-1.5 1.5'],
    image: ['#6fdc97', 'M2.75 3.75c0-.55.45-1 1-1h8.5c.55 0 1 .45 1 1v8.5c0 .55-.45 1-1 1h-8.5c-.55 0-1-.45-1-1zM2.75 11l3-3 2.5 2.5 1.75-1.75 3.25 3.25M10 6.25h.01'],
    font: ['#9ba2ae', 'M3 13L7 3h2l4 10M4.75 9.25h6.5'],
    media: ['#ff9ad5', 'M2.75 3.75c0-.55.45-1 1-1h8.5c.55 0 1 .45 1 1v8.5c0 .55-.45 1-1 1h-8.5c-.55 0-1-.45-1-1zM6.5 5.75v4.5L10.25 8z'],
    fetch: ['#6fd3f5', 'M5.5 2.75c-1.4 0-2 .6-2 1.9v1.7c0 .9-.5 1.4-1.25 1.65.75.25 1.25.75 1.25 1.65v1.7c0 1.3.6 1.9 2 1.9M10.5 2.75c1.4 0 2 .6 2 1.9v1.7c0 .9.5 1.4 1.25 1.65-.75.25-1.25.75-1.25 1.65v1.7c0 1.3-.6 1.9-2 1.9'],
    websocket: ['#ffb27a', 'M2.5 6h9l-2.5-2.5M13.5 10h-9l2.5 2.5'],
    other: ['#9ba2ae', 'M9.25 1.75H4.5c-.7 0-1.25.55-1.25 1.25v10c0 .7.55 1.25 1.25 1.25h7c.7 0 1.25-.55 1.25-1.25V5.25zM9.25 1.75v3.5h3.5'],
  };
  function kindIcon(r) {
    const [color, d] = KIND_ICON[typeOf(r)] || KIND_ICON.other;
    return `<svg class="ki" viewBox="0 0 16 16" width="14" height="14"><path d="${d}" fill="none" stroke="${r.state === 'failed' ? 'var(--err)' : color}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  }

  function shown() {
    const words = net.filter.trim().toLowerCase().split(/\s+/).filter(Boolean);
    let list = net.order.map((id) => net.records.get(id)).filter((r) => {
      if (!net.types.has('all') && !net.types.has(typeOf(r))) return false;
      const url = r.url.toLowerCase();
      return words.every((w) => (w[0] === '-' && w.length > 1 ? !url.includes(w.slice(1)) : url.includes(w)));
    });
    if (net.sort) {
      const { key, dir } = net.sort;
      const value = (r) => {
        switch (key) {
          case 'name': return nameOf(r.url).toLowerCase();
          case 'status': return r.status || (r.state === 'failed' ? 999 : 0);
          case 'type': return typeLabel(r);
          case 'initiator': return initiatorOf(r).label;
          case 'size': return r.size || 0;
          case 'time': return r.end > r.start ? r.end - r.start : -1;
          default: return r.start || 0;
        }
      };
      list = list.slice().sort((a, b) => {
        const x = value(a);
        const y = value(b);
        return (x < y ? -1 : x > y ? 1 : 0) * dir;
      });
    }
    return list;
  }

  // The time the waterfall spans: from the first timed request to the last end (or start, still pending).
  function span(list) {
    let t0 = Infinity;
    let t1 = -Infinity;
    for (const r of list) {
      if (!(r.start > 0)) continue;
      t0 = Math.min(t0, r.start);
      t1 = Math.max(t1, r.end || r.start, r.start);
    }
    return t0 === Infinity ? null : { t0, t1: Math.max(t1, t0 + 1) };
  }

  function render() {
    const list = shown();
    const s = span(list);
    root.classList.toggle('untimed', !s);
    root.classList.toggle('has-detail', !!(net.selected && net.records.has(net.selected)));
    const rec = $('#net-record');
    rec.classList.toggle('on', net.recording);
    rec.disabled = !net.scripts;
    rec.title = !net.scripts ? 'The page runs no scripts: only the files its document loads are listed'
      : net.recording ? 'Stop recording network log (Cmd+E)' : 'Record network log (Cmd+E)';
    if (!net.order.length || !list.length) {
      const icon = '<svg viewBox="0 0 16 16" width="34" height="34"><path d="M5 13V3M2.75 5.25L5 3l2.25 2.25M11 3v10M8.75 10.75L11 13l2.25-2.25" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/></svg>';
      rows.innerHTML = net.order.length
        ? K.emptyState(icon, 'No request matches', 'Change the filter or the type to see the others.')
        : net.recording
          ? K.emptyState(icon, 'Recording network activity…', 'Perform a request, or open the page with <b>--inspect</b> to see what it loads as it starts.')
          : K.emptyState(icon, 'Not recording', 'Press the record button or <b>Cmd+E</b> to record what the page asks for.');
    } else {
      let html = '';
      for (const r of list.slice(0, 1000)) {
        const t = r.end > r.start && r.start > 0 ? K.ms(r.end - r.start) : r.start > 0 ? '<span class="dim">pending</span>'
          : r.document ? `<span class="dim" title="${r.web ? ASKED : COMPILED}">${r.web ? '(page)' : '(compiled)'}</span>` : '<span class="dim">—</span>';
        const init = initiatorOf(r);
        let fall = '';
        if (s && r.start > 0) {
          const left = ((r.start - s.t0) / (s.t1 - s.t0)) * 100;
          const end = r.end > r.start ? r.end : s.t1;
          const width = Math.max(0.6, ((end - r.start) / (s.t1 - s.t0)) * 100);
          fall = `<span class="wbar k-${typeOf(r)}${bad(r) ? ' failed' : ''}${r.end > r.start ? '' : ' waiting'}" style="left:${left.toFixed(2)}%;width:${Math.min(width, 100 - left).toFixed(2)}%"></span>`;
        }
        const initCell = init.url
          ? `<span class="link" data-src="${esc(init.url)}" data-line="${init.line}" title="${esc(r.initiator)}">${esc(init.label)}</span>`
          : `<span class="dim" title="${esc(r.initiator || '')}">${esc(init.label || (r.document ? 'Parser' : 'Other'))}</span>`;
        html += `<div class="grid-row${r.id === net.selected ? ' sel' : ''}${bad(r) ? ' failed' : ''}" data-id="${esc(r.id)}">` +
          `<div class="c c-name" title="${esc(r.url)}">${kindIcon(r)}<span class="nm">${esc(nameOf(r.url))}</span></div>` +
          `<div class="c c-status">${statusText(r)}</div>` +
          `<div class="c c-type">${esc(typeLabel(r))}</div>` +
          `<div class="c c-init">${initCell}</div>` +
          `<div class="c c-size num">${r.state === 'failed' && !r.size ? '<span class="dim">0 B</span>' : K.bytes(r.size)}</div>` +
          `<div class="c c-time num">${t}</div>` +
          `<div class="c c-fall"><span class="track">${fall}</span></div></div>`;
      }
      rows.innerHTML = html;
    }
    // The sort shown on its header.
    for (const c of $$('#net-head .c')) {
      c.classList.toggle('sorted', !!net.sort && c.dataset.sort === net.sort.key);
      c.classList.toggle('desc', !!net.sort && net.sort.dir < 0);
    }
    const total = net.order.length;
    const size = list.reduce((n, r) => n + (r.size || 0), 0);
    const parts = [list.length === total ? `<b>${total}</b> request${total === 1 ? '' : 's'}` : `<b>${list.length}</b> / ${total} requests`, `<b>${K.bytes(size)}</b> resources`];
    if (s) parts.push(`Finish: <b>${K.ms(s.t1 - s.t0)}</b>`);
    if (!net.scripts) parts.push('<span class="dim">the page runs no scripts: its document\'s files only</span>');
    else if (!net.recording) parts.push('<span class="warn-text">recording stopped</span>');
    $('#net-summary').innerHTML = parts.join('<span class="sep">│</span>');
  }

  // ---- A request's detail.

  function tabsFor(r) {
    const tabs = [['headers', 'Headers']];
    if (r.requestBody) tabs.push(['payload', 'Payload']);
    if (r.kind === 'websocket') tabs.push(['messages', 'Messages']);
    else tabs.push(['preview', 'Preview'], ['response', 'Response']);
    tabs.push(['timing', 'Timing']);
    return tabs;
  }

  function renderDetail(fresh) {
    const r = net.records.get(net.selected);
    if (!r) return;
    const tabs = tabsFor(r);
    if (!tabs.some(([k]) => k === net.tab)) net.tab = 'headers';
    const nav = $('#net-tabs');
    nav.innerHTML = tabs.map(([k, l]) => `<button data-tab="${k}"${k === net.tab ? ' class="on"' : ''}>${l}</button>`).join('') + '<span class="ink"></span>';
    setTimeout(() => I.placeInk(nav), 0);
    $('#net-open-source').style.display = r.document && /^file:/.test(r.url) && r.state !== 'failed' && I.has('sources') ? '' : 'none';
    const pane = $('#net-pane');
    // A refresh of the same request keeps what is open (a JSON tree opened, the scroll) unless it changed.
    if (!fresh && pane.dataset.for === r.id + '|' + net.tab + '|' + r.state + '|' + (r.frameCount || 0)) return;
    pane.dataset.for = r.id + '|' + net.tab + '|' + r.state + '|' + (r.frameCount || 0);
    if (fresh) pane.scrollTop = 0;
    switch (net.tab) {
      case 'headers': pane.innerHTML = headers(r); break;
      case 'payload': payload(pane, r); break;
      case 'timing': pane.innerHTML = timing(r); break;
      default: body(pane, r).catch(I.fail);
    }
  }

  function kv(pairs) {
    if (!pairs.length) return '<div class="kv-none">None</div>';
    return pairs.map(([k, v]) => `<div class="kv"><span class="k">${esc(k)}</span><span class="v">${v}</span></div>`).join('');
  }

  function section(title, inner, count) {
    return `<div class="sect open"><div class="sect-head"><span class="tw"><svg viewBox="0 0 10 10" width="8" height="8"><path d="M3 2l4 3-4 3z" fill="currentColor"/></svg></span>${esc(title)}${count !== undefined ? `<span class="dim"> (${count})</span>` : ''}</div><div class="sect-body">${inner}</div></div>`;
  }

  function headers(r) {
    const dot = r.state === 'failed' || r.status >= 400 ? 'bad' : !r.status ? 'idle' : r.status >= 300 && r.status < 400 ? 'redirect' : 'good';
    const status = r.state === 'pending' || r.state === 'loading' ? '<span class="dim">(pending)</span>'
      : `<span class="sdot ${dot}"></span>${esc(r.status || '')} ${esc(r.statusText || '')}`;
    const general = [
      ['Request URL', `<span class="sel-text">${esc(r.url)}</span>`],
      r.web ? ['Loaded', '<span class="prose">With the page, by the browser</span>'] : r.document ? ['Loaded', '<span class="prose">From the site\'s folder, as the page was compiled: no request was made</span>'] : ['Request Method', esc(r.method || 'GET')],
      ['Status Code', status],
      ['Type', esc(r.kind)],
    ];
    if (r.mime) general.push(['Content Type', esc(r.mime)]);
    if (r.initiator) general.push(['Initiator', esc(r.initiator)]);
    else if (r.document) general.push(['Initiator', 'The document (parser)']);
    if (r.error) general.push(['Error', `<span class="bad">${esc(r.error)}</span>`]);
    if (r.redirected) general.push(['Redirected', 'yes']);
    if (r.closeCode) general.push(['Close Code', esc(r.closeCode)]);
    const escPairs = (list) => (list || []).map(([k, v]) => [k, esc(v)]);
    let html = section('General', kv(general));
    if (!r.document) {
      html += section('Response Headers', kv(escPairs(r.responseHeaders)), (r.responseHeaders || []).length);
      html += section('Request Headers', kv(escPairs(r.requestHeaders)), (r.requestHeaders || []).length);
    } else {
      html += `<div class="note">${r.web ? `${ASKED}.` : 'Read from the site\'s folder as the page was compiled: a file has no headers.'}</div>`;
    }
    return html;
  }

  function payload(pane, r) {
    const text = String(r.requestBody || '');
    let parsed = null;
    try { parsed = JSON.parse(text); } catch (e) { /* not JSON */ }
    if (parsed !== null && typeof parsed === 'object') {
      pane.innerHTML = '<div class="pad-title">Request Payload</div><div class="jt-host"></div>';
      K.jsonTree($('.jt-host', pane), parsed);
      return;
    }
    // A form's fields, one a line.
    if (/^[\w.%+-]+=[^&]*(&[\w.%+-]+=[^&]*)*$/.test(text)) {
      const pairs = text.split('&').map((p) => {
        const at = p.indexOf('=');
        const d = (x) => { try { return decodeURIComponent(x.replace(/\+/g, ' ')); } catch (e) { return x; } };
        return [d(p.slice(0, at)), esc(d(p.slice(at + 1)))];
      });
      pane.innerHTML = section('Form Data', kv(pairs), pairs.length);
      return;
    }
    pane.innerHTML = '<div class="pad-title">Request Payload</div><div class="code-host"></div>';
    K.codeView($('.code-host', pane), text, { lang: 'text' });
  }

  function timing(r) {
    if (!(r.start > 0)) return '<div class="note">The document\'s files are read as the page is compiled, before it runs: they have no timing.</div>';
    const end = r.end > r.start ? r.end : null;
    const rows2 = [
      ['Started at', esc(K.clock(r.wall))],
      ['Since the page started', esc(K.ms(r.start))],
      ['Duration', end ? `<b>${esc(K.ms(end - r.start))}</b>` : '<span class="dim">still waiting</span>'],
    ];
    const s = span(net.order.map((id) => net.records.get(id)));
    let bar = '';
    if (s) {
      const left = ((r.start - s.t0) / (s.t1 - s.t0)) * 100;
      const width = Math.max(0.8, (((end || s.t1) - r.start) / (s.t1 - s.t0)) * 100);
      bar = `<div class="timing-track"><span class="wbar k-${typeOf(r)}" style="left:${left.toFixed(2)}%;width:${Math.min(width, 100 - left).toFixed(2)}%"></span></div><div class="timing-scale"><span>0</span><span>${esc(K.ms(s.t1 - s.t0))}</span></div>`;
    }
    return section('Timing', kv(rows2) + bar);
  }

  async function body(pane, r) {
    const key = r.id;
    let cached = net.bodies.get(key);
    if (!cached || cached.state !== r.state || (r.kind === 'websocket' && cached.frames !== r.frameCount)) {
      pane.innerHTML = '<div class="loading"><span></span><span></span><span></span></div>';
      try {
        const b = await rpc('network.body', { request: r.id });
        cached = { state: r.state, frames: r.frameCount, body: b };
      } catch (e) {
        cached = { state: r.state, frames: r.frameCount, error: e.message };
      }
      net.bodies.set(key, cached);
      if (net.selected !== key) return;
    }
    if (cached.error) { pane.innerHTML = `<div class="note bad">${esc(cached.error)}</div>`; return; }
    const b = cached.body;
    if (net.tab === 'messages') { pane.innerHTML = messages(r, b.frames || []); return; }
    const mime = b.mime || r.mime || '';
    if (b.base64 && /^image\//.test(mime)) {
      pane.innerHTML = `<div class="img-preview"><div class="checker"><img src="data:${esc(mime)};base64,${b.base64}" alt=""></div><div class="img-caption">${esc(K.bytes(b.size || r.size))} · ${esc(mime)}</div></div>`;
      const img = $('img', pane);
      img.addEventListener('load', () => {
        if (img.naturalWidth) $('.img-caption', pane).textContent = `${img.naturalWidth} × ${img.naturalHeight} · ${K.bytes(b.size || r.size)} · ${mime}`;
      });
      return;
    }
    if (b.none || (!b.text && !b.base64)) {
      pane.innerHTML = `<div class="note">${b.binary ? `A binary file of ${esc(K.bytes(b.size))}: not shown.` : 'This request has no response data available.'}</div>`;
      return;
    }
    const text = b.text !== undefined ? b.text : atobSafe(b.base64);
    const cut = b.truncated ? `<div class="note">Only the first ${esc(K.bytes(text.length))} of ${esc(K.bytes(b.size || r.size))} were kept.</div>` : '';
    if (net.tab === 'preview') {
      let parsed;
      try { parsed = JSON.parse(text); } catch (e) { parsed = undefined; }
      if (parsed !== undefined && parsed !== null && typeof parsed === 'object') {
        pane.innerHTML = cut + '<div class="jt-host"></div>';
        K.jsonTree($('.jt-host', pane), parsed);
        return;
      }
    }
    pane.innerHTML = cut + '<div class="code-host"></div>';
    K.codeView($('.code-host', pane), text, { lang: K.langOf(mime, r.url) });
  }

  function atobSafe(b64) {
    try { return atob(b64); } catch (e) { return ''; }
  }

  function messages(r, frames) {
    if (!frames.length) return '<div class="note">No message yet.</div>';
    const head = '<div class="grid-head frames"><div class="c c-dir"></div><div class="c c-data">Data</div><div class="c c-len num">Length</div><div class="c c-at num">Time</div></div>';
    const up = '<svg viewBox="0 0 16 16" width="12" height="12"><path d="M8 13V3M4 7l4-4 4 4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    const down = '<svg viewBox="0 0 16 16" width="12" height="12"><path d="M8 3v10M4 9l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    const list = frames.map((f) => `<div class="grid-row frame ${f.dir}"><div class="c c-dir">${f.dir === 'out' ? up : down}</div>` +
      `<div class="c c-data">${f.binary ? '<span class="dim">Binary message</span>' : esc(f.text)}</div>` +
      `<div class="c c-len num">${esc(f.size)}</div><div class="c c-at num">${esc(K.clock(r.wall + (f.t - r.start)))}</div></div>`).join('');
    return head + `<div class="frames-body">${list}</div>`;
  }

  // ---- Input.

  function select(id) {
    net.selected = id;
    render();
    if (id) renderDetail(true);
  }

  rows.addEventListener('click', (e) => {
    const link = e.target.closest('.link');
    if (link) {
      e.stopPropagation();
      I.showView('sources');
      I.emit('source.reveal', { url: link.dataset.src, line: Number(link.dataset.line) });
      return;
    }
    const row = e.target.closest('.grid-row');
    if (row) select(row.dataset.id);
  });

  rows.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const list = shown();
    const at = list.findIndex((r) => r.id === net.selected);
    const next = list[Math.max(0, Math.min(list.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (next) {
      select(next.id);
      const row = $(`.grid-row[data-id="${CSS.escape ? CSS.escape(next.id) : next.id}"]`, rows);
      if (row && row.scrollIntoView) row.scrollIntoView({ block: 'nearest' });
    }
  });

  $('#net-head').addEventListener('click', (e) => {
    const c = e.target.closest('.c');
    if (!c || !c.dataset.sort) return;
    const key = c.dataset.sort;
    if (!net.sort || net.sort.key !== key) net.sort = { key, dir: 1 };
    else if (net.sort.dir > 0) net.sort = { key, dir: -1 };
    else net.sort = null;
    render();
  });

  $('#net-tabs').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    net.tab = b.dataset.tab;
    I.remember('netTab', net.tab);
    renderDetail(true);
  });

  $('#net-pane').addEventListener('click', (e) => {
    const h = e.target.closest('.sect-head');
    if (h) h.parentElement.classList.toggle('open');
  });

  $('#net-close').addEventListener('click', () => select(null));
  $('#net-open-source').addEventListener('click', () => {
    const r = net.records.get(net.selected);
    if (!r) return;
    I.showView('sources');
    I.emit('source.reveal', { url: r.url, line: 0 });
  });

  $('#net-types').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    const t = b.dataset.type;
    // As in DevTools: a click picks one type, Cmd+click adds or removes one.
    if (t === 'all') net.types = new Set(['all']);
    else if (e.metaKey || e.ctrlKey) {
      net.types.delete('all');
      if (net.types.has(t)) net.types.delete(t); else net.types.add(t);
      if (!net.types.size) net.types.add('all');
    } else net.types = new Set([t]);
    for (const c of $$('#net-types button')) c.classList.toggle('on', net.types.has(c.dataset.type));
    render();
  });

  K.wireSearch($('#net-filter'), (v) => { net.filter = v; render(); });

  async function record(on) {
    try {
      const r = await rpc('network.record', { on });
      net.recording = r.recording;
      render();
    } catch (e) { I.fail(e); }
  }
  $('#net-record').addEventListener('click', () => record(!net.recording));

  $('#net-clear').addEventListener('click', async () => {
    try {
      const r = await rpc('network.clear');
      net.records.clear();
      net.order = [];
      net.bodies.clear();
      net.selected = null;
      net.epoch = r.epoch;
      net.seq = 0;
      render();
    } catch (e) { I.fail(e); }
  });

  document.addEventListener('keydown', (e) => {
    if (!visible()) return;
    const mod = e.metaKey || e.ctrlKey;
    if (mod && !e.shiftKey && (e.key === 'e' || e.key === 'E') && net.scripts) { e.preventDefault(); record(!net.recording).catch(I.fail); }
    else if (e.key === 'Escape' && net.selected && !(e.target && e.target.tagName === 'INPUT')) select(null);
    else if (mod && !e.shiftKey && (e.key === 'f' || e.key === 'F')) {
      // Cmd+F filters the requests here, as DevTools does in its Network panel (the Elements' search otherwise).
      e.preventDefault();
      e.stopImmediatePropagation();
      $('#net-filter').focus();
    }
  }, true);

  I.on('view', ({ view }) => {
    if (view !== 'network') return;
    render();
    pollNow();
    setTimeout(() => I.placeInk($('#net-tabs')), 0);
  });

  I.on('hello', () => {
    if (I.prefs.netTab) net.tab = I.prefs.netTab;
    if (I.has('network')) poll().catch(I.fail);
  });
})();
