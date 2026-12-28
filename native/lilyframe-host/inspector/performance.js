// The Performance panel (docs/inspector.md, "Performance"): what the page's process reserved and its graphics memory, its
// frames and the processor; what deserves a look, said in words; where each frame's time goes, and the frames that were
// slow; what the page holds; and, in a browser, every page of it. Sampled from `stats`: twice a second while the panel is
// shown, once a second otherwise (the status line's own reading), so its charts are already filled when it opens.
(() => {
  'use strict';
  const I = globalThis.__inspector;
  const K = globalThis.__panelsKit;
  const { $, $$, esc, rpc, group } = I;
  const root = $('#performance');

  // (In the user's language, as the browser's own panel was: English, or French.)
  const french = /^fr\b/i.test((globalThis.navigator && navigator.language) || '');
  const w = (en, fr) => (french ? fr : en);
  const MB = 1048576;
  const short = (v) => (v < 9.95 ? (french ? v.toFixed(1).replace('.', ',') : v.toFixed(1)) : group(Math.round(v)));
  const mb = (v) => (Number.isFinite(v) ? `${short(v / MB)} ${w('MB', 'Mo')}` : '–');
  const ms = (v) => `${short(v)} ms`;
  const share = (v) => `${short(v)} %`;
  const count = (v) => (Number.isFinite(v) ? group(v) : '–');

  const WINDOW = 60000;
  const FRAME = 1000 / 60;
  // Each figure: how it is read, said and charted (`card`: at the top; the others are in "What the page holds").
  const METRICS = [
    { id: 'reserved', card: true, name: w('Reserved memory', 'Mémoire réservée'), color: '#ff9ad5', read: (s, p) => p.reserved, say: mb, floor: 32 * MB, unit: MB,
      title: w('What the page’s process asked the system for, written or not. What it has in RAM is less, and changes with what the system needs.', 'Ce que le processus de la page a demandé au système, utilisé ou non. Ce qu’il a vraiment en RAM est moindre, et varie selon les besoins du système.') },
    { id: 'graphics', card: true, name: w('Graphics memory', 'Mémoire graphique'), color: '#6fd3f5', read: (s, p) => p.graphics, say: mb, floor: 16 * MB, unit: MB,
      title: w('What the page’s process uses of the graphics card’s memory; on a chip without its own, that is the computer’s.', 'Ce que le processus de la page utilise de la mémoire de la carte graphique ; sur une puce sans mémoire propre, c’est celle de l’ordinateur.') },
    { id: 'fps', card: true, name: w('Frame rate', 'Images par seconde'), color: '#6fdc97', read: (s, p) => p.frames, say: (v) => (v ? count(v) : w('At rest', 'Au repos')), floor: 60, unit: 1,
      title: w('Pictures shown in the last second. A page where nothing moves draws none.', 'Images montrées dans la dernière seconde. Une page où rien ne bouge n’en dessine aucune.') },
    { id: 'cpu', card: true, name: w('Processor', 'Processeur'), color: '#f2c65c', read: (s, p) => p.cpu, say: share, floor: 25, unit: 1,
      title: w('The share of one core the page’s process takes: 100 % is a whole one.', 'La part d’un cœur que prend le processus de la page : 100 % est un cœur entier.') },
    { id: 'script', name: w('JavaScript objects', 'Objets JavaScript'), color: '#7c9cff', read: (s, p) => p.script, say: mb, floor: 8 * MB, unit: MB },
    { id: 'images', name: w('Images', 'Images'), color: '#ffb27a', read: (s, p) => p.images, say: mb, floor: 8 * MB, unit: MB },
    { id: 'layerBytes', name: w('Layers’ pictures', 'Images des calques'), color: '#6fd3f5', read: (s, p) => p.layers, say: mb, floor: 8 * MB, unit: MB },
    { id: 'nodes', name: w('Elements', 'Éléments'), color: '#c3a6ff', read: (s) => s.domNodes || s.pageNodes, say: count, floor: 10, unit: 1 },
    { id: 'draws', name: w('Drawn items', 'Objets dessinés'), color: '#ffb27a', read: (s) => s.items, say: count, floor: 10, unit: 1 },
    { id: 'layers', name: w('Layers', 'Calques'), color: '#6fd3f5', read: (s) => s.layers, say: count, floor: 4, unit: 1 },
    { id: 'requests', name: w('Requests', 'Requêtes'), color: '#f2c65c', read: (s) => s.requests, say: count, floor: 4, unit: 1 },
  ];
  const STAGES = [
    { id: 'scripts', name: 'Scripts', color: '#f2c65c', why: w('the page’s JavaScript', 'le JavaScript de la page') },
    { id: 'page', name: w('Style and layout', 'Styles et mise en page'), color: '#7c9cff', why: w('styles and layout', 'les styles et la mise en page') },
    { id: 'draw', name: w('Drawing', 'Dessin'), color: '#6fdc97', why: w('the drawing', 'le dessin') },
    { id: 'show', name: w('Screen', 'Écran'), color: '#5f6673', why: w('the graphics card', 'la carte graphique'), title: w('Mostly the wait for the screen’s next picture', 'Surtout l’attente de la prochaine image de l’écran') },
    { id: 'input', name: w('Mouse and keys', 'Souris et clavier'), color: '#c3a6ff', why: w('what the mouse and the keys do', 'les effets de la souris et du clavier') },
  ];
  const metric = (id) => METRICS.find((m) => m.id === id);

  const perf = { samples: [], big: 'reserved', paused: false, last: null, program: null };

  root.innerHTML = `
    <div class="ptool">
      <button id="perf-pause" class="tool" title="${w('Pause', 'Pause')}">${K.icons.pause}</button>
      <button id="perf-clear" class="tool" title="${w('Clear', 'Effacer')}">${K.icons.clear}</button>
      <span class="divider"></span>
      <span class="ptitle">${w('Performance of the page', 'Performances de la page')}</span>
      <div class="grow"></div>
      <span class="dim small">${w('The last minute', 'La dernière minute')}</span>
    </div>
    <div class="perf-body">
      <div class="perf-cards" id="perf-cards"></div>
      <div class="chart" id="perf-chart"><div class="chart-head"><span class="sw"></span><span class="nm"></span><b class="cv"></b><span class="grow"></span><span class="cmax dim"></span></div><div class="chart-plot"></div><div class="chart-axis"></div></div>
      <section id="perf-notes" class="perf-part"></section>
      <section id="perf-frame" class="perf-part"></section>
      <section id="perf-slow" class="perf-part"></section>
      <section id="perf-holds" class="perf-part"></section>
      <section id="perf-program" class="perf-part"></section>
    </div>`;

  const heading = (text, more = '') => `<h3>${esc(text)}${more ? `<span class="dim">${esc(more)}</span>` : ''}</h3>`;
  const values = (id, from = 0) => perf.samples.filter((s) => s.t >= from && Number.isFinite(s.values[id]));

  // A round top for the scale: 1, 2 or 5 times a power of ten of the unit, above the highest value.
  function niceMax(v, m) {
    const x = Math.max(v * 1.1, m.floor) / m.unit;
    const p = Math.pow(10, Math.floor(Math.log10(x)));
    for (const k of [1, 2, 2.5, 5, 10]) if (k * p >= x) return k * p * m.unit;
    return 10 * p * m.unit;
  }

  // The last minute of a figure, as the paths of its line and of what is under it, in a box of `width` by `height`.
  function curve(m, width, height, now) {
    const t0 = now - WINDOW;
    const points = values(m.id, t0 - 2000);
    const max = niceMax(points.reduce((a, s) => Math.max(a, s.values[m.id]), 0), m);
    const x = (t) => ((t - t0) / WINDOW) * width;
    const y = (v) => height - 1.5 - (v / max) * (height - 4);
    if (points.length < 2) return { max, x, svg: '' };
    const line = points.map((s, i) => `${i ? 'L' : 'M'}${x(s.t).toFixed(1)} ${y(s.values[m.id]).toFixed(1)}`).join('');
    const [first, last] = [points[0], points[points.length - 1]];
    return {
      max, x,
      svg: `<path d="${line}L${x(last.t).toFixed(1)} ${height}L${x(first.t).toFixed(1)} ${height}Z" fill="${m.color}" fill-opacity="0.13"/>` +
        `<path d="${line}" fill="none" stroke="${m.color}" stroke-width="1.5" stroke-linejoin="round"/><circle cx="${x(last.t).toFixed(1)}" cy="${y(last.values[m.id]).toFixed(1)}" r="2.2" fill="${m.color}"/>`,
    };
  }

  function under(m, p) {
    if (m.id === 'reserved') return p.peak ? `${w('at most', 'au plus')} ${mb(p.peak)}` : '';
    if (m.id === 'graphics') return `${w('images', 'images')} ${mb(p.images)} · ${w('layers', 'calques')} ${mb(p.layers)}`;
    if (m.id === 'fps') return !p.frames ? w('nothing moves', 'rien ne bouge') : p.late ? w(`${p.late} late`, `${p.late} en retard`) : w('none late', 'aucune en retard');
    return w('of one core', 'd’un cœur');
  }

  function drawCards(now) {
    const p = perf.last.performance;
    $('#perf-cards').innerHTML = METRICS.filter((m) => m.card).map((m) => {
      const v = perf.values[m.id];
      return `<button class="pcard${perf.big === m.id ? ' on' : ''}" data-m="${m.id}" style="--c:${m.color}" title="${esc(m.title)}"><span class="nm">${esc(m.name)}</span><b>${esc(Number.isFinite(v) ? m.say(v) : '–')}</b>` +
        `<span class="dim">${esc(under(m, p))}</span><svg viewBox="0 0 120 26" preserveAspectRatio="none">${curve(m, 120, 26, now).svg}</svg></button>`;
    }).join('');
  }

  function drawChart(now) {
    const m = metric(perf.big);
    const chart = $('#perf-chart');
    chart.style.setProperty('--c', m.color);
    $('.nm', chart).textContent = m.name;
    $('.cv', chart).textContent = Number.isFinite(perf.values[m.id]) ? m.say(perf.values[m.id]) : '–';
    const plot = $('.chart-plot', chart);
    const box = plot.getBoundingClientRect();
    const [width, height] = [Math.max(10, Math.round(box.width)), Math.max(20, Math.round(box.height))];
    const { max, x, svg } = curve(m, width, height, now);
    $('.cmax', chart).textContent = m.say(max);
    // The grid: a line every 10 s (they slide with the time), the scale's middle.
    let grid = `<path d="M0 ${(height / 2).toFixed(1)}H${width}" stroke="rgba(255,255,255,0.05)" stroke-dasharray="3 4"/>`;
    let axis = '';
    for (let t = Math.ceil((now - WINDOW) / 10000) * 10000; t <= now; t += 10000) {
      grid += `<path d="M${x(t).toFixed(1)} 0V${height}" stroke="rgba(255,255,255,0.05)"/>`;
      if (x(t) > 24 && x(t) < width - 24) axis += `<span style="left:${x(t).toFixed(0)}px">${esc(K.clock(t).slice(0, 8))}</span>`;
    }
    plot.innerHTML = `<svg width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">${grid}${svg}</svg>`;
    $('.chart-axis', chart).innerHTML = axis;
  }

  // The stage that took the most of a frame.
  const worst = (f) => STAGES.reduce((a, s) => (f[s.id] > f[a.id] ? s : a));

  /** What deserves a look, the most telling first: `[{ level, text }]`, none when all is well. */
  function notes(s, p, samples) {
    const out = [];
    const say = (level, text) => out.push({ level, text });
    if (p.slow.length) {
      const total = (id) => p.slow.reduce((sum, f) => sum + f[id], 0);
      const all = STAGES.reduce((sum, st) => sum + total(st.id), 0) || 1;
      const st = STAGES.reduce((a, b) => (total(b.id) > total(a.id) ? b : a));
      const longest = Math.max(...p.slow.map((f) => f.ms));
      say(longest > 100 ? 'bad' : 'warn', w(`${p.slow.length} slow frame${p.slow.length > 1 ? 's' : ''} in the last minute, the longest ${ms(longest)}: ${st.why} took ${Math.round((total(st.id) / all) * 100)} % of ${p.slow.length > 1 ? 'their' : 'its'} time.`,
        `${p.slow.length} image${p.slow.length > 1 ? 's lentes' : ' lente'} dans la dernière minute, la plus longue ${ms(longest)}. Surtout ${st.why} : ${Math.round((total(st.id) / all) * 100)} % de ${p.slow.length > 1 ? 'leur' : 'son'} temps.`));
    }
    // (Half a minute at least, and the last ten seconds above the first ten: not a peak, a rise.)
    if (samples.length > 1 && samples[samples.length - 1].t - samples[0].t > 30000) {
      const least = (list) => Math.min(...list.map((x) => x.values.reserved));
      const [from, to] = [least(samples.filter((x) => x.t < samples[0].t + 10000)), least(samples.filter((x) => x.t > samples[samples.length - 1].t - 10000))];
      if (to - from > 24 * MB && to > from * 1.15) say('warn', w(`Reserved memory went up by ${mb(to - from)} in the last minute, and did not come down.`, `La mémoire réservée a pris ${mb(to - from)} dans la dernière minute, sans redescendre.`));
    }
    if (!p.frames && p.cpu > 30) say('warn', w(`Nothing moves, and the page still takes ${share(p.cpu)} of a core: a script or a timer is at work.`, `Rien ne bouge, et la page prend quand même ${share(p.cpu)} d’un cœur : un script ou un minuteur travaille.`));
    if (p.layers > 64 * MB) say('warn', w(`${count(s.layers)} layers hold ${mb(p.layers)} of graphics memory: filters, opacity, masks and blends over large boxes.`, `${count(s.layers)} calques occupent ${mb(p.layers)} de mémoire graphique : filtres, opacité, masques et mélanges sur de grandes boîtes.`));
    if (p.images > 160 * MB) say('warn', w(`Images hold ${mb(p.images)}: some are likely far larger than they are shown.`, `Les images occupent ${mb(p.images)} : certaines sont sans doute bien plus grandes qu’affichées.`));
    if (p.script > 128 * MB) say('warn', w(`JavaScript holds ${mb(p.script)} of objects.`, `Le JavaScript garde ${mb(p.script)} d’objets.`));
    const nodes = s.domNodes || s.pageNodes;
    if (nodes > 15000) say('info', w(`${count(nodes)} elements: each change of style or size has more to go through.`, `${count(nodes)} éléments : chaque changement de style ou de taille en parcourt davantage.`));
    return out;
  }

  function drawNotes() {
    const list = notes(perf.last, perf.last.performance, values('reserved'));
    const shown = list.length ? list : [{ level: 'ok', text: w('Nothing slow, nothing that grows.', 'Rien de lent, rien qui grossit.') }];
    $('#perf-notes').innerHTML = heading(w('What to look at', 'À regarder')) + shown.map((n) => `<p class="pnote at-${n.level}"><i></i><span>${esc(n.text)}</span></p>`).join('');
  }

  const bars = (f, over) => STAGES.filter((s) => f[s.id] > 0.05).map((s) => `<i style="width:${Math.min(100, (f[s.id] / over) * 100).toFixed(1)}%;background:${s.color}" title="${esc(s.name)} ${esc(ms(f[s.id]))}"></i>`).join('');

  function drawFrame() {
    const p = perf.last.performance;
    const box = $('#perf-frame');
    if (!p.frames) {
      box.innerHTML = heading(w('Where a frame’s time goes', 'Où passe le temps d’une image')) + `<p class="dim small">${w('No picture was drawn in the last second.', 'Aucune image dessinée dans la dernière seconde.')}</p>`;
      return;
    }
    const spent = STAGES.reduce((sum, s) => sum + p.stages[s.id], 0);
    box.innerHTML = heading(w('Where a frame’s time goes', 'Où passe le temps d’une image'), w(`${ms(p.work)} of work, ${ms(FRAME)} to be had at 60 a second`, `${ms(p.work)} de travail, ${ms(FRAME)} disponibles à 60 par seconde`)) +
      `<div class="pstack">${bars(p.stages, Math.max(spent, FRAME))}</div><div class="plegend">` +
      STAGES.map((s) => `<span${s.title ? ` title="${esc(s.title)}"` : ''}><i style="background:${s.color}"></i>${esc(s.name)} <b>${esc(ms(p.stages[s.id]))}</b></span>`).join('') + '</div>';
  }

  function drawSlow() {
    const slow = perf.last.performance.slow.slice(-8).reverse();
    const box = $('#perf-slow');
    box.style.display = slow.length ? '' : 'none';
    const over = Math.max(...slow.map((f) => f.ms), 50);
    box.innerHTML = heading(w('Slow frames', 'Images lentes'), w('the last ones, and what took the time', 'les dernières, et ce qui a pris le temps')) +
      slow.map((f) => `<div class="pslow"><span class="dim">${esc(K.clock(f.at).slice(0, 8))}</span><b>${esc(ms(f.ms))}</b><div class="pstack">${bars(f, over)}</div><span class="pwhy">${esc(worst(f).name)}</span></div>`).join('');
  }

  function drawHolds() {
    // (How long its load took to compile it, when the program says: `compiled`.)
    const how = perf.program && perf.program.compiled;
    const compiled = !how || !Number.isFinite(how.ms) ? '' : how.from === 'cache' ? w(`taken already compiled, in ${ms(how.ms)}`, `prise déjà compilée, en ${ms(how.ms)}`) : w(`compiled in ${ms(how.ms)}`, `compilée en ${ms(how.ms)}`);
    $('#perf-holds').innerHTML = heading(w('What the page holds', 'Ce que contient la page'), compiled) + '<div class="pholds">' +
      METRICS.filter((m) => !m.card).map((m) => `<button class="phold${perf.big === m.id ? ' on' : ''}" data-m="${m.id}" style="--c:${m.color}"><span>${esc(m.name)}</span><b>${esc(Number.isFinite(perf.values[m.id]) ? m.say(perf.values[m.id]) : '–')}</b></button>`).join('') + '</div>';
  }

  // Every page of the browser and what runs it, when its program says (`program`).
  function drawProgram() {
    const g = perf.program;
    const box = $('#perf-program');
    box.style.display = g ? '' : 'none';
    if (!g) return;
    const cell = (v, say) => `<td>${esc(Number.isFinite(v) ? say(v) : '–')}</td>`;
    const row = (r, more = '') => `<tr class="${r.active ? 'on' : ''}${more}"><td title="${esc(r.title)}">${esc(r.title)}</td>${cell(r.reserved, mb)}${cell(r.graphics, mb)}${cell(r.cpu, share)}</tr>`;
    box.innerHTML = heading(w('The whole browser', 'Tout le navigateur'), w(`${g.processes} processes`, `${g.processes} processus`)) +
      `<table class="pprogram"><tr><th></th><th>${w('Reserved', 'Réservée')}</th><th>${w('Graphics', 'Graphique')}</th><th>${w('Processor', 'Processeur')}</th></tr>` +
      `${[...g.rows].sort((a, b) => (b.reserved || 0) - (a.reserved || 0)).map((r) => row(r)).join('')}${row({ title: 'Total', reserved: g.reserved, graphics: g.graphics, cpu: g.cpu }, ' total')}</table>`;
  }

  function draw() {
    if (!perf.last || I.view !== 'performance') return;
    const now = Date.now();
    drawCards(now);
    drawChart(now);
    drawNotes();
    drawFrame();
    drawSlow();
    drawHolds();
    drawProgram();
  }

  // What a host that measures none of it still says: its own figures under the same names.
  const old = (s) => ({ reserved: s.memoryMb ? s.memoryMb * MB : NaN, graphics: NaN, images: NaN, layers: NaN, script: NaN, cpu: NaN, frames: s.fps, late: 0, work: s.frameMs, stages: { scripts: 0, page: s.frameMs || 0, draw: 0, show: 0, input: 0 }, slow: [] });

  function add(s) {
    if (perf.paused || !s) return;
    // (A figure the platform does not give comes as null: not a zero.)
    const p = s.performance ? Object.fromEntries(Object.entries(s.performance).map(([k, v]) => [k, v === null ? NaN : v])) : old(s);
    perf.last = { ...s, performance: p };
    perf.values = Object.fromEntries(METRICS.map((m) => [m.id, Number(m.read(s, p))]));
    perf.samples.push({ t: Date.now(), values: perf.values });
    const cut = Date.now() - WINDOW - 5000;
    while (perf.samples.length && perf.samples[0].t < cut) perf.samples.shift();
    draw();
  }

  I.on('stats', (s) => { if (I.view !== 'performance') add(s); });
  K.every(500, async () => add(await rpc('stats')), () => I.view === 'performance' && !perf.paused);

  root.addEventListener('click', (e) => {
    const chosen = e.target.closest('[data-m]');
    if (!chosen) return;
    perf.big = chosen.dataset.m;
    I.remember('perfChart', perf.big);
    draw();
  });

  $('#perf-pause').addEventListener('click', () => {
    perf.paused = !perf.paused;
    const b = $('#perf-pause');
    b.innerHTML = perf.paused ? K.icons.play : K.icons.pause;
    b.title = perf.paused ? w('Resume', 'Reprendre') : w('Pause', 'Pause');
    b.classList.toggle('on', perf.paused);
  });
  $('#perf-clear').addEventListener('click', () => { perf.samples = perf.samples.slice(-1); draw(); });

  window.addEventListener('resize', draw);

  // The whole program's figures cost its main process a look a second: asked for while they are shown.
  let watched = false;
  function watch(on) {
    if (watched === on) return;
    watched = on;
    rpc('program.watch', { on }).catch(() => { /* a window with one page: no program to ask */ });
  }
  I.on('program', ({ figures }) => { if (!perf.paused) { perf.program = figures; draw(); } });

  I.on('view', ({ view }) => {
    watch(view === 'performance');
    if (view !== 'performance') return;
    draw();
    // Drawn again once the layout has given the chart its size.
    setTimeout(draw, 30);
  });

  I.on('hello', () => {
    if (metric(I.prefs.perfChart)) perf.big = I.prefs.perfChart;
  });

  globalThis.__performance = Object.freeze({ notes, STAGES });
})();
