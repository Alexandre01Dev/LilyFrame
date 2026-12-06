// The Performance panel (docs/inspector.md, "Performance"): DevTools' performance monitor. The page's frame rate,
// frame time, nodes, draws, layers, memory and requests over the last minute, one chart each; a metric switched off
// leaves its chart out. Sampled from `stats`: twice a second while the panel is shown, once a second otherwise (the
// status line's own reading), so the charts are already filled when the panel opens.
(() => {
  'use strict';
  const I = globalThis.__inspector;
  const K = globalThis.__panelsKit;
  const { $, $$, esc, rpc, group } = I;
  const root = $('#performance');

  const WINDOW = 60000;
  const METRICS = [
    { id: 'fps', name: 'Frame rate', unit: 'fps', color: '#6fdc97', read: (s) => s.fps, floor: 60, digits: 0 },
    { id: 'frame', name: 'Frame time', unit: 'ms', color: '#7c9cff', read: (s) => s.frameMs, floor: 16.7, digits: 1 },
    { id: 'nodes', name: 'DOM nodes', unit: '', color: '#c3a6ff', read: (s) => s.domNodes || s.pageNodes, floor: 10, digits: 0 },
    { id: 'draws', name: 'Draw items', unit: '', color: '#ffb27a', read: (s) => s.items, floor: 10, digits: 0 },
    { id: 'layers', name: 'Layers', unit: '', color: '#6fd3f5', read: (s) => s.layers, floor: 4, digits: 0 },
    { id: 'memory', name: 'Memory', unit: 'MB', color: '#ff9ad5', read: (s) => s.memoryMb, floor: 10, digits: 0 },
    { id: 'requests', name: 'Requests', unit: '', color: '#f2c65c', read: (s) => s.requests, floor: 4, digits: 0 },
  ];

  const perf = {
    samples: [], // { t, values: { id: number } }
    on: new Set(['fps', 'frame', 'nodes', 'memory']),
    paused: false,
  };

  root.innerHTML = `
    <div class="ptool">
      <button id="perf-pause" class="tool" title="Pause">${K.icons.pause}</button>
      <button id="perf-clear" class="tool" title="Clear">${K.icons.clear}</button>
      <span class="divider"></span>
      <span class="ptitle">Performance monitor</span>
      <div class="grow"></div>
      <span class="dim small">The last minute</span>
    </div>
    <div class="perf-body">
      <aside class="perf-side" id="perf-side"></aside>
      <div class="perf-charts" id="perf-charts"></div>
    </div>`;

  const side = $('#perf-side');
  const charts = $('#perf-charts');

  function format(m, v) {
    if (typeof v !== 'number' || !Number.isFinite(v)) return '–';
    const text = m.digits ? v.toFixed(m.digits) : group(v);
    return m.unit ? `${text} ${m.unit}` : text;
  }

  function renderSide() {
    const last = perf.samples[perf.samples.length - 1];
    side.innerHTML = METRICS.map((m) => {
      const on = perf.on.has(m.id);
      const v = last ? last.values[m.id] : undefined;
      return `<div class="metric${on ? ' on' : ''}" data-m="${m.id}" style="--c:${m.color}"><span class="mcheck"><svg viewBox="0 0 10 10" width="8" height="8"><path d="M2 5.2l2 2 4-4.4" fill="none" stroke="#111318" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg></span>` +
        `<span class="nm">${esc(m.name)}</span><span class="mv">${esc(format(m, v))}</span></div>`;
    }).join('');
  }

  function buildCharts() {
    const list = METRICS.filter((m) => perf.on.has(m.id));
    charts.innerHTML = list.length
      ? list.map((m) => `<div class="chart" data-m="${m.id}" style="--c:${m.color}"><div class="chart-head"><span class="sw"></span><span class="nm">${esc(m.name)}</span><b class="cv"></b><span class="grow"></span><span class="cmax dim"></span></div><div class="chart-plot"></div></div>`).join('') +
        '<div class="chart-axis" id="perf-axis"></div>'
      : K.emptyState('<svg viewBox="0 0 16 16" width="34" height="34"><path d="M1.75 8.5h2.5l1.75-4.5 3 8 1.75-3.5h3.5" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/></svg>', 'No metric shown', 'Tick a metric on the left to chart it.');
    draw();
  }

  // A round top for the scale: 1, 2 or 5 times a power of ten, above the highest value.
  function niceMax(v, floor) {
    const x = Math.max(v * 1.15, floor || 1);
    const p = Math.pow(10, Math.floor(Math.log10(x)));
    for (const k of [1, 2, 2.5, 5, 10]) if (k * p >= x) return k * p;
    return 10 * p;
  }

  function draw() {
    const now = Date.now();
    const t0 = now - WINDOW;
    const last = perf.samples[perf.samples.length - 1];
    for (const chart of $$('.chart', charts)) {
      const m = METRICS.find((x) => x.id === chart.dataset.m);
      const plot = $('.chart-plot', chart);
      const box = plot.getBoundingClientRect();
      const w = Math.max(10, Math.round(box.width));
      const h = Math.max(20, Math.round(box.height));
      const points = perf.samples.filter((s) => s.t >= t0 - 2000 && typeof s.values[m.id] === 'number' && Number.isFinite(s.values[m.id]));
      const max = niceMax(points.reduce((a, s) => Math.max(a, s.values[m.id]), 0), m.floor);
      const x = (t) => ((t - t0) / WINDOW) * w;
      const y = (v) => h - 2 - (v / max) * (h - 6);
      // The grid: a line every 10 s (they slide with the time), the scale's middle.
      let grid = `<path d="M0 ${(h / 2).toFixed(1)}H${w}" stroke="rgba(255,255,255,0.05)" stroke-dasharray="3 4"/>`;
      for (let t = Math.ceil(t0 / 10000) * 10000; t <= now; t += 10000) grid += `<path d="M${x(t).toFixed(1)} 0V${h}" stroke="rgba(255,255,255,0.05)"/>`;
      let line = '';
      let area = '';
      if (points.length > 1) {
        line = points.map((s, i) => `${i ? 'L' : 'M'}${x(s.t).toFixed(1)} ${y(s.values[m.id]).toFixed(1)}`).join('');
        area = `${line}L${x(points[points.length - 1].t).toFixed(1)} ${h}L${x(points[0].t).toFixed(1)} ${h}Z`;
      }
      const end = points[points.length - 1];
      const dot = end ? `<circle cx="${x(end.t).toFixed(1)}" cy="${y(end.values[m.id]).toFixed(1)}" r="2.5" fill="${m.color}"/>` : '';
      plot.innerHTML = `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${grid}` +
        (area ? `<path d="${area}" fill="${m.color}" fill-opacity="0.13"/><path d="${line}" fill="none" stroke="${m.color}" stroke-width="1.5" stroke-linejoin="round"/>` : '') + `${dot}</svg>`;
      $('.cv', chart).textContent = last ? format(m, last.values[m.id]) : '';
      $('.cmax', chart).textContent = format(m, max);
    }
    // The time under the charts.
    const axis = $('#perf-axis');
    if (axis) {
      const w = axis.getBoundingClientRect().width;
      let html = '';
      for (let t = Math.ceil(t0 / 10000) * 10000; t <= now; t += 10000) {
        const left = ((t - t0) / WINDOW) * w;
        if (left > 24 && left < w - 24) html += `<span style="left:${left.toFixed(0)}px">${esc(K.clock(t).slice(0, 8))}</span>`;
      }
      axis.innerHTML = html;
    }
  }

  function add(s) {
    if (perf.paused || !s) return;
    const values = {};
    for (const m of METRICS) values[m.id] = Number(m.read(s));
    perf.samples.push({ t: Date.now(), values });
    const cut = Date.now() - WINDOW - 5000;
    while (perf.samples.length && perf.samples[0].t < cut) perf.samples.shift();
    if (I.view === 'performance') { renderSide(); draw(); }
  }

  I.on('stats', (s) => { if (I.view !== 'performance') add(s); });
  K.every(500, async () => add(await rpc('stats')), () => I.view === 'performance' && !perf.paused);

  side.addEventListener('click', (e) => {
    const row = e.target.closest('.metric');
    if (!row) return;
    const id = row.dataset.m;
    if (perf.on.has(id)) perf.on.delete(id); else perf.on.add(id);
    I.remember('perfMetrics', Array.from(perf.on));
    renderSide();
    buildCharts();
  });

  $('#perf-pause').addEventListener('click', () => {
    perf.paused = !perf.paused;
    const b = $('#perf-pause');
    b.innerHTML = perf.paused ? K.icons.play : K.icons.pause;
    b.title = perf.paused ? 'Resume' : 'Pause';
    b.classList.toggle('on', perf.paused);
  });
  $('#perf-clear').addEventListener('click', () => { perf.samples = []; renderSide(); draw(); });

  window.addEventListener('resize', () => { if (I.view === 'performance') draw(); });

  I.on('view', ({ view }) => {
    if (view !== 'performance') return;
    renderSide();
    buildCharts();
    // Drawn again once the layout has given the charts their size.
    setTimeout(draw, 30);
  });

  I.on('hello', () => {
    if (Array.isArray(I.prefs.perfMetrics)) perf.on = new Set(I.prefs.perfMetrics.filter((id) => METRICS.some((m) => m.id === id)));
  });
})();
