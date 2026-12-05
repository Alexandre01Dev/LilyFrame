// An inspector panel (docs/inspector.md, "Plugins and agents"): the contrast of the selected element's text against
// what is behind it, by WCAG 2's formula, with the levels it meets. It reads only what the protocol gives: the
// element's computed colour, and the first background colour among it and its ancestors.
inspector.addPanel({
  id: 'contrast',
  title: 'Contrast',
  icon: '<svg viewBox="0 0 16 16" width="12" height="12"><circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 2.5a5.5 5.5 0 010 11z" fill="currentColor"/></svg>',
  async render(el, api) {
    const esc = api.escape;
    const d = api.description;
    if (!d) { el.innerHTML = '<div class="empty">Select an element with text.</div>'; return; }
    const parse = (v) => {
      if (!v) return null;
      v = String(v).trim().toLowerCase();
      const named = { black: [0, 0, 0], white: [255, 255, 255], red: [255, 0, 0], green: [0, 128, 0], blue: [0, 0, 255], gray: [128, 128, 128], grey: [128, 128, 128] };
      if (named[v]) return named[v].concat(1);
      let m = /^#([0-9a-f]{3,8})$/.exec(v);
      if (m) {
        let h = m[1];
        if (h.length <= 4) h = h.split('').map((c) => c + c).join('');
        const n = (i) => Number.parseInt(h.slice(i, i + 2), 16);
        return [n(0), n(2), n(4), h.length === 8 ? n(6) / 255 : 1];
      }
      m = /rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+%?))?\s*\)/.exec(v);
      if (m) {
        const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? Number.parseFloat(m[4]) / 100 : Number.parseFloat(m[4]);
        return [+m[1], +m[2], +m[3], a];
      }
      return null;
    };
    const colourOf = (desc, names) => {
      for (const k of names) {
        const c = desc && desc.computed && desc.computed[k];
        if (!c) continue;
        const p = parse(c.value) || parse((/#[0-9a-f]{3,8}|rgba?\([^)]*\)/i.exec(c.value) || [])[0]);
        if (p && p[3] > 0) return { rgba: p, text: c.value, from: c.from };
      }
      return null;
    };
    const path = await api.rpc('tree.path', { node: d.node });
    let fg = colourOf(d, ['color']);
    let bg = colourOf(d, ['background-color', 'background']);
    let bgOwner = d.label;
    for (const id of path.slice(0, -1).reverse()) {
      if (fg && bg) break;
      const up = await api.rpc('node.describe', { node: id });
      if (!fg) fg = colourOf(up, ['color']);
      if (!bg) { bg = colourOf(up, ['background-color', 'background']); bgOwner = up.label; }
    }
    fg = fg || { rgba: [0, 0, 0, 1], text: 'black', from: 'the default' };
    bg = bg || { rgba: [255, 255, 255, 1], text: 'white', from: 'the page' };
    const lum = ([r, g, b]) => {
      const f = (c) => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    // A translucent text colour over its background, as it shows.
    const a = fg.rgba[3];
    const shown = [0, 1, 2].map((i) => fg.rgba[i] * a + bg.rgba[i] * (1 - a));
    const [l1, l2] = [lum(shown), lum(bg.rgba)].sort((x, y) => y - x);
    const ratio = (l1 + 0.05) / (l2 + 0.05);
    const badge = (label, ok) => `<span class="flag${ok ? ' yes' : ''}">${label} ${ok ? '✓' : '✕'}</span>`;
    el.innerHTML = `
      <div style="display:flex;gap:14px;align-items:center;padding:6px 14px 12px">
        <div style="width:64px;height:44px;border-radius:8px;border:1px solid #2a2f39;background:${esc(bg.text)};color:${esc(fg.text)};font:600 20px/44px system-ui;text-align:center">Aa</div>
        <div><div style="font:600 22px var(--mono)">${ratio.toFixed(2)} : 1</div>
        <div style="color:var(--dim)">${ratio >= 7 ? 'Readable by nearly everyone' : ratio >= 4.5 ? 'Readable body text' : ratio >= 3 ? 'Large text only' : 'Too faint to read'}</div></div>
      </div>
      <div style="padding:0 12px 10px">${badge('AA', ratio >= 4.5)}${badge('AA large', ratio >= 3)}${badge('AAA', ratio >= 7)}${badge('AAA large', ratio >= 4.5)}</div>
      <div class="facts">
        <span class="k">text</span><span class="v"><span class="swatch" style="background:${esc(fg.text)}"></span>${esc(fg.text)} <span class="comment">${esc(fg.from)}</span></span>
        <span class="k">background</span><span class="v"><span class="swatch" style="background:${esc(bg.text)}"></span>${esc(bg.text)} <span class="comment">${esc(bgOwner || '')}</span></span>
      </div>`;
  },
});
