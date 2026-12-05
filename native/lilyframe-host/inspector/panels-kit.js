// What the Network, Application, Sources and Performance panels share (docs/inspector.md, "Panels"): sizes and times
// written as DevTools writes them, code shown with its lines and colours, a JSON value as a tree that opens, splitters,
// and buttons that ask a second click before they destroy anything. Built on `__inspector` (inspector.js).
(() => {
  'use strict';
  const I = globalThis.__inspector;
  const { $, esc } = I;

  // Sizes as DevTools writes them (1 kB = 1000 B).
  function bytes(n) {
    if (!(n > 0)) return '0 B';
    if (n < 1000) return `${Math.round(n)} B`;
    if (n < 1e6) return `${(n / 1e3).toFixed(n < 1e4 ? 1 : 0)} kB`;
    return `${(n / 1e6).toFixed(n < 1e7 ? 1 : 0)} MB`;
  }

  function ms(n) {
    if (!(n >= 0)) return '';
    if (n < 1000) return `${Math.round(n)} ms`;
    return `${(n / 1000).toFixed(n < 10000 ? 2 : 1)} s`;
  }

  // A wall-clock time with its milliseconds, as DevTools stamps a socket's messages.
  function clock(wall) {
    const d = new Date(wall);
    if (Number.isNaN(d.getTime())) return '';
    const p = (v, w) => String(v).padStart(w || 2, '0');
    return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}.${p(d.getMilliseconds(), 3)}`;
  }

  // ---- Code, coloured.

  function langOf(mime, path) {
    const m = String(mime || '').toLowerCase();
    const ext = (String(path || '').match(/\.([a-z0-9]+)(?:[?#].*)?$/i) || [])[1] || '';
    if (/json/.test(m) || ext === 'json' || ext === 'map') return 'json';
    if (/javascript|ecmascript/.test(m) || /^(m?js|cjs|ts|tsx|jsx)$/.test(ext)) return 'js';
    if (/css/.test(m) || ext === 'css') return 'css';
    if (/html|xml|svg/.test(m) || /^(html?|xml|svg|xhtml)$/.test(ext)) return 'html';
    return 'text';
  }

  const JS_WORDS = new Set(('const let var function return if else for while do break continue new class extends super this import ' +
    'export from default async await try catch finally throw typeof instanceof in of switch case yield delete void static get set').split(' '));
  const JS_LITERALS = new Set(['null', 'undefined', 'true', 'false', 'NaN', 'Infinity']);

  // The text as [class, text] pieces (class '' for plain text); a page's <style> and <script> bodies in their own
  // language, as DevTools colours them.
  function tokens(text, lang) {
    if (lang !== 'html') return pieces(text, lang);
    const out = [];
    const re = /(<(style|script)\b[^>]*>)([\s\S]*?)(?=<\/\2\s*>|$)/gi;
    let at = 0;
    let m;
    while ((m = re.exec(text))) {
      const body = m.index + m[1].length;
      out.push(...pieces(text.slice(at, body), 'html'));
      out.push(...pieces(m[3], embedded(m[2], m[1])));
      at = body + m[3].length;
      if (m[0].length === 0) re.lastIndex++;
    }
    out.push(...pieces(text.slice(at), 'html'));
    return out;
  }

  // The language of a <style>'s or <script>'s body: a script's type says it (JSON, a template, a module).
  function embedded(tag, open) {
    if (tag.toLowerCase() === 'style') return 'css';
    const type = (open.match(/\btype\s*=\s*["']?([^"'\s>]+)/i) || [])[1];
    if (!type || /^(module|text\/javascript|application\/javascript|text\/ecmascript)$/i.test(type)) return 'js';
    return /json/i.test(type) ? 'json' : 'text';
  }

  // One pass over the text in one language.
  function pieces(text, lang) {
    if (!text) return [];
    const out = [];
    let re;
    if (lang === 'js') re = /(\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$))|("(?:[^"\\\n]|\\.)*"?|'(?:[^'\\\n]|\\.)*'?|`(?:[^`\\]|\\[\s\S])*`?)|(\b0[xX][\da-fA-F]+\b|\b\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?\b)|([A-Za-z_$][\w$]*)/g;
    else if (lang === 'css') re = /(\/\*[\s\S]*?(?:\*\/|$))|("(?:[^"\\\n]|\\.)*"?|'(?:[^'\\\n]|\\.)*'?)|(#[\da-fA-F]{3,8}\b|-?\b(?:\d+(?:\.\d+)?|\.\d+)(?:px|em|rem|%|s|ms|vh|vw|deg|fr|ch|ex|pt)?\b)|(@[\w-]+|--?[A-Za-z_][\w-]*(?=\s*:)|\b[a-z-]+(?=\s*:[^:{};]*[;}]))/g;
    else if (lang === 'html') re = /(<!--[\s\S]*?(?:-->|$))|(<\/?[A-Za-z][\w:-]*|\/?>)|(\s[A-Za-z_:][\w:.-]*(?==))|("[^"]*"|'[^']*')/g;
    else if (lang === 'json') re = /("(?:[^"\\\n]|\\.)*"(?=\s*:))|("(?:[^"\\\n]|\\.)*"?)|(-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b)|(\btrue\b|\bfalse\b|\bnull\b)/g;
    else return [['', text]];
    let at = 0;
    let m;
    while ((m = re.exec(text))) {
      if (m.index > at) out.push(['', text.slice(at, m.index)]);
      let cls = '';
      if (lang === 'js') {
        if (m[1]) cls = 't-c';
        else if (m[2]) cls = 't-s';
        else if (m[3]) cls = 't-n';
        else if (JS_WORDS.has(m[4])) cls = 't-k';
        else if (JS_LITERALS.has(m[4])) cls = 't-l';
        else if (/^\s*\(/.test(text.slice(re.lastIndex, re.lastIndex + 8))) cls = 't-f';
      } else if (lang === 'css') {
        cls = m[1] ? 't-c' : m[2] ? 't-s' : m[3] ? 't-n' : 't-p';
      } else if (lang === 'html') {
        cls = m[1] ? 't-c' : m[2] ? 't-t' : m[3] ? 't-a' : 't-s';
      } else {
        cls = m[1] ? 't-p' : m[2] ? 't-s' : m[3] ? 't-n' : 't-l';
      }
      out.push([cls, m[0]]);
      at = re.lastIndex;
      if (m[0].length === 0) re.lastIndex++;
    }
    if (at < text.length) out.push(['', text.slice(at)]);
    return out;
  }

  // The text as lines of HTML (at most `max`), a piece that runs over several lines closed and opened again on each.
  function codeLines(text, lang, max) {
    const lines = [];
    let line = '';
    const limit = max || Infinity;
    for (const [cls, piece] of tokens(text, lang)) {
      const parts = piece.split('\n');
      for (let i = 0; i < parts.length; i++) {
        if (i > 0) {
          lines.push(line);
          line = '';
          if (lines.length >= limit) return lines;
        }
        if (parts[i]) line += cls ? `<span class="${cls}">${esc(parts[i])}</span>` : esc(parts[i]);
      }
    }
    lines.push(line);
    return lines;
  }

  // A code view: numbers in a gutter, the lines beside them; the first `max` lines (or the first `first`, when more),
  // the rest behind a button, `max` at a time.
  function codeView(element, text, opts) {
    const o = Object.assign({ lang: 'text', max: 2000, first: 0 }, opts || {});
    const total = text ? text.split('\n').length : 0;
    let shown = 0;
    element.innerHTML = '<div class="code"><div class="gutter"></div><div class="lines"></div></div>';
    const gutter = $('.gutter', element);
    // (The gutter as wide as the last line's number from the start, so showing more lines does not move the text; a
    // span, so the gutter's line divs stay indexed by line.)
    if (total) gutter.innerHTML = `<span style="display:block;height:0;overflow:hidden">${total}</span>`;
    const linesEl = $('.lines', element);
    // Each further piece is coloured from the start of the text, so a comment opened above still colours it.
    function more() {
      const upto = Math.min(total, shown + (shown === 0 ? Math.max(o.max, o.first) : o.max));
      // Only the text up to the last line shown is read (a big file is not coloured whole for its first lines).
      let end = 0;
      for (let i = 0; i < upto && end >= 0; i++) end = text.indexOf('\n', end + (i ? 1 : 0));
      const prefix = end < 0 || upto >= total ? text : text.slice(0, end);
      const lines = codeLines(prefix, o.lang, upto).slice(shown, upto);
      let g = '';
      let l = '';
      for (let i = 0; i < lines.length; i++) {
        g += `<div>${shown + i + 1}</div>`;
        l += `<div class="ln">${lines[i] || ' '}</div>`;
      }
      gutter.insertAdjacentHTML('beforeend', g);
      linesEl.insertAdjacentHTML('beforeend', l);
      shown = upto;
      const old = $('.more-lines', element);
      if (old) old.remove();
      if (shown < total) {
        const b = document.createElement('button');
        b.className = 'more-lines';
        b.textContent = `Show ${Math.min(o.max, total - shown)} more lines (${total - shown} left)`;
        b.addEventListener('click', more);
        element.appendChild(b);
      }
    }
    more();
    return { total };
  }

  // ---- A JSON value as a tree that opens, as DevTools' Preview.

  function summary(v, depth) {
    if (v === null) return '<span class="t-l">null</span>';
    switch (typeof v) {
      case 'string': return `<span class="t-s">"${esc(v.length > 100 ? v.slice(0, 100) + '…' : v)}"</span>`;
      case 'number': return `<span class="t-n">${v}</span>`;
      case 'boolean': return `<span class="t-l">${v}</span>`;
    }
    if (depth > 0) return Array.isArray(v) ? `Array(${v.length})` : '{…}';
    if (Array.isArray(v)) {
      const items = v.slice(0, 6).map((x) => summary(x, depth + 1)).join(', ');
      return `<span class="dim">(${v.length})</span> [${items}${v.length > 6 ? ', …' : ''}]`;
    }
    const keys = Object.keys(v);
    const items = keys.slice(0, 5).map((k) => `<span class="jk">${esc(k)}</span>: ${summary(v[k], depth + 1)}`).join(', ');
    return `{${items}${keys.length > 5 ? ', …' : ''}}`;
  }

  function jsonTree(element, value) {
    element.innerHTML = '';
    element.classList.add('jtree');
    const values = [];
    function row(key, v, depth) {
      const open = v !== null && typeof v === 'object' && (Array.isArray(v) ? v.length : Object.keys(v).length) > 0;
      const i = values.push(v) - 1;
      const k = key === null ? '' : `<span class="jk">${esc(key)}</span><span class="punct">:\u00a0</span>`;
      return `<div class="jrow${open ? ' can' : ''}" data-i="${i}" style="padding-left:${8 + depth * 14}px" data-depth="${depth}">` +
        `<span class="tw">${open ? '<svg viewBox="0 0 10 10" width="8" height="8"><path d="M3 2l4 3-4 3z" fill="currentColor"/></svg>' : ''}</span>${k}<span class="jv">${summary(v, 0)}</span></div>`;
    }
    function children(v, depth) {
      const keys = Array.isArray(v) ? v.map((_, i) => String(i)) : Object.keys(v);
      let html = keys.slice(0, 500).map((k) => row(k, v[k], depth)).join('');
      if (keys.length > 500) html += `<div class="jrow dim" style="padding-left:${22 + depth * 14}px">… ${keys.length - 500} more</div>`;
      return `<div class="jkids">${html}</div>`;
    }
    function toggle(r) {
      if (!r.classList.contains('can')) return;
      const kids = r.nextElementSibling;
      if (r.classList.contains('open')) {
        r.classList.remove('open');
        if (kids && kids.classList.contains('jkids')) kids.remove();
      } else {
        r.classList.add('open');
        r.insertAdjacentHTML('afterend', children(values[Number(r.dataset.i)], Number(r.dataset.depth) + 1));
      }
    }
    element.innerHTML = row(null, value, 0);
    element.addEventListener('click', (e) => {
      const r = e.target.closest('.jrow');
      if (r) toggle(r);
    });
    const top = $('.jrow', element);
    if (top) toggle(top);
  }

  // ---- A splitter: dragging it sizes `pane` (its flex basis), remembered under `pref`.

  function splitter(handle, pane, opts) {
    const o = Object.assign({ axis: 'x', min: 120, max: 0.8, invert: false }, opts || {});
    const saved = o.pref && I.prefs[o.pref];
    if (saved > 0) pane.style.flex = `0 0 ${saved}px`;
    let drag = null;
    handle.addEventListener('mousedown', (e) => {
      const r = pane.getBoundingClientRect();
      drag = { start: o.axis === 'x' ? e.clientX : e.clientY, size: o.axis === 'x' ? r.width : r.height };
      handle.classList.add('drag');
      e.preventDefault();
    });
    document.addEventListener('mousemove', (e) => {
      if (!drag) return;
      const parent = pane.parentElement.getBoundingClientRect();
      const total = o.axis === 'x' ? parent.width : parent.height;
      let d = (o.axis === 'x' ? e.clientX : e.clientY) - drag.start;
      if (o.invert) d = -d;
      const size = Math.max(o.min, Math.min(total * o.max, drag.size + d));
      pane.style.flex = `0 0 ${size}px`;
    });
    document.addEventListener('mouseup', () => {
      if (!drag) return;
      drag = null;
      handle.classList.remove('drag');
      if (o.pref) I.remember(o.pref, Math.round(o.axis === 'x' ? pane.getBoundingClientRect().width : pane.getBoundingClientRect().height));
    });
  }

  // ---- A button that destroys asks a second click first: it turns red and says so, for a moment.

  function armed(button, action) {
    const label = button.innerHTML;
    let timer = 0;
    button.addEventListener('click', () => {
      if (button.classList.contains('armed')) {
        clearTimeout(timer);
        button.classList.remove('armed');
        button.innerHTML = label;
        action();
        return;
      }
      button.classList.add('armed');
      button.innerHTML = esc(button.dataset.confirm || 'Click again');
      timer = setTimeout(() => { button.classList.remove('armed'); button.innerHTML = label; }, 2600);
    });
  }

  // ---- A search field: the box lights while it is typed in, Escape empties it.

  function searchField(id, placeholder) {
    return `<div class="searchbox pbox"><svg viewBox="0 0 16 16" width="13" height="13"><circle cx="7" cy="7" r="4.5" fill="none" stroke="#8b93a1" stroke-width="1.4"/><path d="M10.5 10.5L14 14" stroke="#8b93a1" stroke-width="1.4"/></svg><input id="${id}" placeholder="${esc(placeholder)}" spellcheck="false"></div>`;
  }

  function wireSearch(input, changed) {
    const box = input.closest('.searchbox');
    input.addEventListener('focus', () => box.classList.add('focus'));
    input.addEventListener('blur', () => box.classList.remove('focus'));
    input.addEventListener('input', () => changed(input.value));
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && input.value) { input.value = ''; changed(''); e.stopPropagation(); }
    });
    box.addEventListener('mousedown', (e) => { if (e.target !== input) { e.preventDefault(); input.focus(); } });
  }

  // ---- What a panel shows when it has nothing to show.

  function emptyState(icon, title, hint) {
    return `<div class="empty-state"><div class="es-icon">${icon}</div><div class="es-title">${esc(title)}</div>${hint ? `<div class="es-hint">${hint}</div>` : ''}</div>`;
  }

  // ---- Calls made again and again while a panel is shown, never two at once.

  function every(msInterval, f, when) {
    let busy = false;
    const tick = async () => {
      if (busy || (when && !when())) return;
      busy = true;
      try { await f(); } catch (e) { /* the next one may do */ }
      busy = false;
    };
    setInterval(tick, msInterval);
    return tick;
  }

  // The toolbar's icons (16 × 16, the bar's stroke).
  const path = (d, extra) => `<svg viewBox="0 0 16 16" width="15" height="15"><path d="${d}" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>${extra || ''}</svg>`;
  const icons = {
    refresh: path('M13 8a5 5 0 11-1.6-3.7M13 2.5v3h-3'),
    clear: path('M4 4l8 8', '<circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.4"/>'),
    add: path('M8 3v10M3 8h10'),
    remove: path('M3.5 4.5h9M6.5 4.5V3h3v1.5M5 4.5l.6 8.5h4.8l.6-8.5'),
    close: path('M4.5 4.5l7 7M11.5 4.5l-7 7'),
    prev: path('M10 3.5L5.5 8l4.5 4.5'),
    next: path('M6 3.5l4.5 4.5L6 12.5'),
    pause: path('M5.5 3.5v9M10.5 3.5v9'),
    play: '<svg viewBox="0 0 16 16" width="15" height="15"><path d="M5 3.5l7.5 4.5L5 12.5z" fill="currentColor"/></svg>',
    download: path('M8 2.5v8M4.75 7.25L8 10.5l3.25-3.25M3 13.5h10'),
    file: path('M9.25 1.75H4.5c-.7 0-1.25.55-1.25 1.25v10c0 .7.55 1.25 1.25 1.25h7c.7 0 1.25-.55 1.25-1.25V5.25zM9.25 1.75v3.5h3.5'),
  };

  Object.defineProperty(globalThis, '__panelsKit', {
    value: Object.freeze({ bytes, ms, clock, langOf, tokens, codeLines, codeView, jsonTree, splitter, armed, searchField, wireSearch, emptyState, every, icons }),
  });
})();
