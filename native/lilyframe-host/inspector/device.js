// The device bar (docs/inspector.md, "Device mode"): the device the page is laid out for, its size, the zoom, turned.
// It speaks the inspector's protocol as the inspector's UI does (`device.get`, `device.set`, the `device` event), through
// the same two functions the host calls each frame.
(() => {
  'use strict';

  const outbox = [];
  const waiting = new Map();
  const handlers = new Map();
  let nextId = 1;

  function rpc(op, args) {
    const id = nextId++;
    outbox.push(Object.assign({ id, op }, args || {}));
    return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
  }

  function on(event, f) {
    if (!handlers.has(event)) handlers.set(event, []);
    handlers.get(event).push(f);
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
        if (m.event) {
          for (const f of handlers.get(m.event) || []) {
            try { f(m); } catch (e) { console.error(e); }
          }
          continue;
        }
        const w = waiting.get(m.id);
        if (!w) continue;
        waiting.delete(m.id);
        if ('error' in m) w.reject(new Error(m.error)); else w.resolve(m.result);
      }
      return '';
    },
  });

  const $ = (sel) => document.querySelector(sel);
  const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

  const ICONS = {
    responsive: '<svg viewBox="0 0 16 16" width="14" height="14"><rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M9.5 10.5h2.25V8.25M6.5 5.5H4.25v2.25" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    phone: '<svg viewBox="0 0 16 16" width="14" height="14"><rect x="4.25" y="1.5" width="7.5" height="13" rx="1.75" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M7 12.25h2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>',
    tablet: '<svg viewBox="0 0 16 16" width="14" height="14"><rect x="2.25" y="1.5" width="11.5" height="13" rx="1.75" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M7 12.25h2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>',
    desktop: '<svg viewBox="0 0 16 16" width="14" height="14"><rect x="1.75" y="2.5" width="12.5" height="8.5" rx="1.25" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M5.5 14h5M8 11v3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>',
  };
  const CHECK = '<svg viewBox="0 0 16 16" width="12" height="12"><path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5];

  let state = { on: false, device: 'Responsive', kind: 'responsive', width: 0, height: 0, zoom: 'fit', scale: 1 };
  let presets = [];
  const width = $('#width');
  const height = $('#height');

  const pct = (v) => `${Math.round(v * 100)}%`;
  // A size field as wide as what it holds (monospaced digits), so that the two hug their ×, as "393 × 852".
  const fit = (input) => { input.style.width = `${Math.max(2, input.value.length) * 7.25 + 12}px`; };

  function render() {
    $('#device-name').textContent = state.device;
    $('#device-icon').innerHTML = ICONS[state.kind] || ICONS.responsive;
    if (document.activeElement !== width) width.value = String(Math.round(state.width));
    if (document.activeElement !== height) height.value = String(Math.round(state.height));
    fit(width);
    fit(height);
    $('#zoom-label').textContent = state.zoom === 'fit' ? `Fit · ${pct(state.scale)}` : pct(state.zoom);
    $('#rotate').classList.toggle('turned', !!state.landscape);
    $('#device-icon').classList.toggle('turned', !!state.landscape);
    renderMenus();
  }

  function renderMenus() {
    const row = (attrs, icon, name, size, current) =>
      `<button ${attrs} class="${current ? 'on' : ''}"><span class="mi">${icon}</span><span class="name">${esc(name)}</span>${size ? `<span class="size">${size}</span>` : ''}</button>`;
    let html = row('data-device="Responsive"', ICONS.responsive, 'Responsive', '', state.device === 'Responsive');
    for (const kind of ['phone', 'tablet', 'desktop']) {
      const of = presets.filter((p) => p.kind === kind);
      if (!of.length) continue;
      html += `<div class="sep"></div><div class="head">${kind === 'phone' ? 'Phones' : kind === 'tablet' ? 'Tablets' : 'Desktop'}</div>`;
      for (const p of of) html += row(`data-device="${esc(p.name)}"`, ICONS[kind], p.name, `${p.width} × ${p.height}`, state.device === p.name);
    }
    $('#device-menu').innerHTML = html;
    let zooms = row('data-zoom="fit"', state.zoom === 'fit' ? CHECK : '', 'Fit to window', pct(state.scale), state.zoom === 'fit');
    zooms += '<div class="sep"></div>';
    for (const z of ZOOMS) zooms += row(`data-zoom="${z}"`, state.zoom === z ? CHECK : '', pct(z), '', state.zoom === z); // NOSONAR: state.zoom is 'fit' or a number (device.set's answer), not always a string
    $('#zoom-menu').innerHTML = zooms;
  }

  // The menus: one open at a time; the host gives the bar the room under it while one is open (`menu`).
  let open = null;
  function openMenu(which) {
    const was = open;
    open = which === open ? null : which;
    for (const [button, menu] of [['#device', '#device-menu'], ['#zoom', '#zoom-menu']]) {
      const on = open === menu;
      $(menu).classList.toggle('on', on);
      $(button).classList.toggle('on', on);
    }
    if (!!was !== !!open) rpc('device.set', { menu: !!open }).catch(() => {});
  }

  function set(args) {
    return rpc('device.set', args).then((s) => { Object.assign(state, s); render(); }).catch((e) => console.error(e.message));
  }

  $('#device').addEventListener('click', () => openMenu('#device-menu'));
  $('#zoom').addEventListener('click', () => openMenu('#zoom-menu'));
  $('#device-menu').addEventListener('click', (e) => {
    const b = e.target.closest('button[data-device]');
    if (!b) return;
    openMenu(null);
    void set({ device: b.dataset.device });
  });
  $('#zoom-menu').addEventListener('click', (e) => {
    const b = e.target.closest('button[data-zoom]');
    if (!b) return;
    openMenu(null);
    void set({ zoom: b.dataset.zoom === 'fit' ? 'fit' : Number(b.dataset.zoom) });
  });
  // A press under the bar (over the page, while a menu is open) closes the menu, and is not the page's.
  document.addEventListener('mousedown', (e) => {
    if (open && !(e.target.closest && e.target.closest('.wrap'))) openMenu(null);
  });
  $('#rotate').addEventListener('click', () => set({ rotate: true }));
  $('#close').addEventListener('click', () => set({ on: false }));

  // The size: typed (Enter or leaving the field), or stepped with Up and Down (Shift: by 10), as DevTools' fields.
  function sizeField(input, key) {
    const commit = () => {
      const v = Number(input.value.trim());
      if (!Number.isFinite(v) || v <= 0) {
        input.classList.add('bad');
        return;
      }
      input.classList.remove('bad');
      if (Math.round(v) !== Math.round(state[key])) {
        $('.dims').classList.remove('flash');
        set({ [key]: Math.round(v) }).then(() => $('.dims').classList.add('flash')).catch((e) => console.error(e.message));
      }
    };
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); commit(); input.select(); }
      else if (e.key === 'Escape') { e.preventDefault(); input.value = String(Math.round(state[key])); input.classList.remove('bad'); input.blur(); }
      else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
        e.preventDefault();
        const step = (e.shiftKey ? 10 : 1) * (e.key === 'ArrowUp' ? 1 : -1);
        input.value = String(Math.max(50, Math.round(Number(input.value) || state[key]) + step));
        fit(input);
        commit();
      }
    });
    input.addEventListener('input', () => { input.classList.remove('bad'); fit(input); });
    input.addEventListener('focus', () => input.select());
    input.addEventListener('blur', commit);
  }
  sizeField(width, 'width');
  sizeField(height, 'height');

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && open) { e.preventDefault(); openMenu(null); }
  });

  on('device', (m) => {
    Object.assign(state, m);
    render();
  });

  rpc('device.get').then((s) => {
    presets = s.presets || [];
    delete s.presets;
    Object.assign(state, s);
    render();
  }).catch((e) => console.error(e.message));
})();
