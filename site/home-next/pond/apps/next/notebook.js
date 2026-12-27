// The notebook. On the laptop, a drawing program. Its mirror belongs to the sheet, not to the stroke: what is drawn still opens, like a fan.
import { $, $$, PI, max, round, floor, atan2, clamp, mix, blend, shade, line, glide, calm } from '../tools.js'
import { W, H, CX, CY, LINE, FLIP, LOTUS, SUNSET, disc, petal, stroke, copies, render, svg, pour } from './notebook-paint.js'
const { hypot, abs } = Math, INKS = ['#E2558E', '#2F9E63', '#2F62E0', '#F2872E', '#2B2838'], TOOLS = ['brush', 'pencil', 'petal', 'fill', 'rub'], mac = /Mac|iP/.test(navigator.platform), DO = [[['new', 'N'], ['twin', 'D'], ['png'], ['svg']], [['undo', mac ? '⌘Z' : 'Ctrl+Z'], ['redo', mac ? '⇧⌘Z' : 'Ctrl+Y'], ['clear']]]
const RAINBOW = [INKS[0], '#f45340', '#f6ba00', INKS[1], '#05a5b3', INKS[2], '#864ad2', INKS[0]].map((c, i) => [i / 7, c]), tint = (p, r) => blend(shade(RAINBOW, p), r < .5 ? '#ffffff' : '#2b2838', abs(r - .5) * 1.4)

// small drawings, choices; a field is a panel of dots over which one pulls
const ICONS = ['M20 4L11.5 12.5M11 13c-1.6-1.6-4-1.3-5.2.4-1.1 1.6-.6 3.7-2.8 5.4 2.9 1.1 6.9 1 8.6-1.1 1.3-1.6.9-3.3-.6-4.7Z', 'M4 20l1.2-4.8L16.4 4a1.9 1.9 0 0 1 2.7 0l.9.9a1.9 1.9 0 0 1 0 2.7L8.8 18.8ZM14 6.4l3.6 3.6', petal(12, 21.5, 0, 19, 7), 'M10.5 3.5l8 8-7.1 7.1a2 2 0 0 1-2.8 0L3.4 13.4a2 2 0 0 1 0-2.8ZM3.2 12H18M20.6 15.5c1 1.5 1.4 2.3 1.4 3a1.5 1.5 0 0 1-3 0c0-.7.6-1.6 1.6-3Z', 'M8.5 19.5L3.8 14.8a1.5 1.5 0 0 1 0-2.1L12.7 3.8a1.5 1.5 0 0 1 2.1 0L20.2 9.2a1.5 1.5 0 0 1 0 2.1L12 19.5H8.5ZM8.2 8.3L15.7 15.8M12 19.5H20']
const each = (l, f) => l.map(f).join(''), icon = d => line(`<path d="${d}"/>`), six = f => each([0, 1, 2, 3, 4, 5], i => f(petal(12, 12, i * PI / 3, 12, 5), i)), wide = p => 2 + 62 * p ** 1.67, drop = w => 4 + w * .44
const radio = (key, v, label, inside = '', more = '') => `<button role="radio" data-${key}="${v}" title="${label}"${more}>${inside}</button>`, group = (key, label, inside = '') => `<div class="${key}" role="radiogroup" aria-label="${label}">${inside}</div>`, slider = (key, label, inside, more = 'hidden') => `<div class="${key}" role="slider" tabindex="0" aria-label="${label}" ${more}>${inside}</div>`
const put = (p, r, w) => `left:${22 + p * 156}px;top:${24 + r * 80}px;width:${w}px;`, field = (key, label, n, f) => slider(key + ' field panel', label, each([0, .5, 1], r => each([...Array(n + 1).keys()], i => `<u style="${f(i / n, r)}"></u>`)) + '<b></b>')

export default {
  id: 'notebook', device: 'laptop', near: 1, small: [200, 290], glow: '#FFDDB0', name: { en: 'Notebook', fr: 'Carnet' },
  words: {
    en: { sunset: 'Sunset', menus: [['File', 'New sheet', 'Duplicate', 'Export as PNG', 'Export as SVG'], ['Edit', 'Undo', 'Redo', 'Clear']], mirror: 'Mirror', times: 'Petals', ask: 'Draw one petal.', tool: 'Tools', tools: ['Brush', 'Pencil', 'Petal', 'Fill', 'Eraser'], drop: 'Size and opacity', sheet: 'A sheet to draw on', sheets: 'Sheets', none: 'Untitled', ink: 'Colour', inks: ['Pink', 'Green', 'Blue', 'Orange', 'Black'], own: 'A colour of your own' },
    fr: { sunset: 'Crépuscule', menus: [['Fichier', 'Nouvelle feuille', 'Dupliquer', 'Exporter en PNG', 'Exporter en SVG'], ['Édition', 'Annuler', 'Rétablir', 'Tout effacer']], mirror: 'Miroir', times: 'Pétales', ask: 'Dessinez un pétale.', tool: 'Outils', tools: ['Pinceau', 'Crayon', 'Pétale', 'Remplir', 'Gomme'], drop: 'Taille et opacité', sheet: 'Une feuille où dessiner', sheets: 'Feuilles', none: 'Sans titre', ink: 'Couleur', inks: ['Rose', 'Vert', 'Bleu', 'Orange', 'Noir'], own: 'Une couleur à vous' },
  },
  html: (t, name) => `<header><b data-key>${name}</b><nav role="menubar">${each(t.menus, ([w, ...l], i) => `<div><button role="menuitem" aria-haspopup="menu" aria-expanded="false">${w}</button><div class="panel" role="menu" aria-label="${w}" hidden>${each(DO[i], ([k, key = ''], j) => `<button role="menuitem" tabindex="-1" data-do="${k}">${l[j]}<kbd>${key}</kbd></button>`)}</div></div>`)}</nav>${slider('fan', t.times, '<u></u><b></b>', 'aria-valuemin="2" aria-valuemax="12"')}<button class="on" data-do="mirror">${icon(six(d => d))}${t.mirror}</button></header>
${group('tool', t.tool, each(TOOLS, (k, i) => radio('tool', k, t.tools[i], icon(ICONS[i]))))}<button class="drop" title="${t.drop}" aria-expanded="false"><u></u></button>${field('chart', t.drop, 4, (p, r) => `${put(p, r, drop(wide(p)))}opacity:${1 - r * .9}`)}
<canvas data-key="cover" role="img" aria-label="${t.sheet}"></canvas><svg class="over" viewBox="0 0 ${W} ${H}" aria-hidden="true"><path class="axes"/><path class="ask"/><path class="pens"/></svg><p class="hint">${t.ask}</p>
${group('ink', t.ink, each(INKS, (c, i) => radio('ink', c, t.inks[i], '', ` data-key style="--ink:${c}"`)) + radio('ink', '', t.own, line(six((d, i) => `<path fill="${RAINBOW[i + 1][1]}" d="${d}"/>`)), ' class="own" aria-expanded="false"') + field('pick', t.own, 7, (p, r) => `${put(p, r, 18)}background:${tint(p, r)}`))}${group('sheet', t.sheets)}`,

  mount(e, changed, t) {
    const q = s => $(s, e), on = (n, names, f) => { for (const k of names.split(' ')) n.addEventListener(k, f) }, aria = (n, k, v) => n.setAttribute('aria-' + k, v), focus = n => n.focus({ preventScroll: true }), [c, fan, chart, box, own, pick] = ['canvas', '.fan', '.chart', '.sheet', '.own', '.pick'].map(q)
    const blank = { name: t.none, paper: '#FFFDF6', on: true, n: 6, things: [] }, POSTER = { ...blank, name: 'Lotus', on: false, things: [LOTUS] }, how = { brush: [30, 1], pencil: [4, .9], petal: [40, 1], fill: [30, 1], rub: [40, 1] } // a tool: its size, its opacity
    let doc = { at: 0, all: [POSTER, { ...blank, name: t.sunset, paper: '#CBECF8', sea: '#2e6be6', things: SUNSET }, blank] }, past = [], next = [], tool = 'brush', ink = INKS[0], mine = '', tone = [4 / 7, .5], hand = null, pen = null, up = null // hand: the points it has left; up: whose panel is open
    let small = true, f = 0, A = [0, 6, 0], k, X, frame = 0, soon = 0, halt = () => {}, drift = 0 // how far the device is open; A: the lotus, the petals, the axes
    const now = () => doc.all[doc.at], turns = () => now().on && !now().sea, opens = s => +(s.on || s.things.some(o => o.m)), goal = (s = now()) => [opens(s), s.n, +s.on], tell = () => { soon ||= setTimeout(() => { soon = 0; changed() }, 36) }, ask = () => { frame ||= requestAnimationFrame(() => { frame = 0; paint() }) }

    // the picture; over it the axes, what the mirror asks for, the brush and its copies
    const paint = () => {
      const s = small ? POSTER : now(), n = A[1], set = (n, d) => q(n).setAttribute('d', d), far = 460 * A[2] * f, r = /b|c/.test(tool) ? how[tool][0] / 2 : 2, all = s.sea ? [FLIP, [1, 0, 0, 1, 0, 0]] : copies(n), bare = f === 1 && turns() && !s.things.length && !hand
      render(c, { ...s, n, things: hand ? [...s.things, made()] : s.things }, k * 2, X, A[0] * f, calm ? 0 : drift += .12); if (f < 1 && !small && s !== POSTER) render(c, POSTER, k * 2, X, 0, 0, 1 - f); tell()
      set('.axes', s.sea ? '' : each(all, ([, , a, b]) => `M${CX} ${CY}l${-a * far} ${-b * far}`)); set('.ask', bare ? petal(CX, CY, 0, 176, 52) : ''); q('.hint').hidden = !bare
      set('.pens', pen ? each(s.on ? all : all.slice(-1), ([a, b, c, d, e, f]) => disc(a * pen[0] + c * pen[1] + e, b * pen[0] + d * pen[1] + f, r)) : '')
    }
    const picture = (s, w, c = document.createElement('canvas')) => { c.width = w; c.height = w / W * H; render(c, s, w / W, 0, opens(s)); return c }

    // the sheets and their past; `settle` goes from what one sees to what the sheet is now
    const settle = () => { halt(); const to = goal(); if (to + '' !== A + '') halt = glide(A, to, 680, v => { A = v; knob(); paint() }); ask(); sync() }, turn = d => { const other = d.at !== doc.at; doc = d; if (other) { A = goal(); A[2] = 0 } settle() }
    const change = d => { past.push(doc); next = []; turn(d) }, edit = patch => change({ ...doc, all: doc.all.map((s, i) => i === doc.at ? { ...s, ...patch } : s) }), add = s => change({ at: doc.all.length, all: [...doc.all, { ...s, name: `${t.none} ${doc.all.length - 1}` }] }), step = (from, to) => { if (from.length) { to.push(doc); turn(from.pop()) } }
    const save = (kind, href) => Object.assign(document.createElement('a'), { href, download: `${now().name}.${kind}` }).click()
    const act = { new: () => add(blank), twin: () => add(now()), png: () => save('png', picture(now(), W * 3).toDataURL()), svg: () => save('svg', 'data:image/svg+xml,' + encodeURIComponent(svg(now(), opens(now())))), undo: () => step(past, next), redo: () => step(next, past), clear: () => edit({ things: [] }), mirror: () => edit({ on: !now().on }) }

    // what stands around the sheet
    const css = (k, v) => e.style.setProperty('--' + k, v), knob = () => { const n = round(A[1]); $('b', fan).textContent = n; aria(fan, 'valuenow', n); css('fan', (A[1] - 2) / 10) }, place = (n, p, r, w, said) => { n.lastChild.style.cssText = put(p, r, w); aria(n, 'valuetext', said) }
    const sync = () => {
      const s = now(), [w, a] = how[tool], is = { tool, sheet: doc.at, ink: f < .5 ? INKS[0] : ink }, can = { undo: past.length, redo: next.length, clear: s.things.length }; for (const k in can) q(`[data-do=${k}]`).disabled = !can[k]
      aria(q('.on'), 'pressed', s.on); fan.hidden = !turns(); knob(); place(chart, ((w - 2) / 62) ** .6, (1 - a) / .9, drop(w) + 11, `${round(w)}, ${round(a * 100)} %`); place(pick, ...tone, 29, own.dataset.ink = mine)
      css('now', tool === 'rub' ? '#fff' : ink); css('own', mine); css('veil', a); css('drop', drop(w) + 'px')
      if (box.children.length !== doc.all.length) box.innerHTML = each(doc.all, (s, i) => radio('sheet', i, s.name, '<canvas></canvas>')); doc.all.forEach((s, i) => { const b = box.children[i]; if (b.now !== s) picture(b.now = s, 108, b.firstChild) }); box.scrollTop = 44 * doc.at - 44
      for (const b of $$('[role=radio]', e)) { const [k, v] = Object.entries(b.dataset)[0], on = v === `${is[k]}`; aria(b, 'checked', on); b.tabIndex = on - 1 } tell()
    }
    const shut = back => { if (!up) return false; const b = up; up = null; b.nextElementSibling.hidden = true; aria(b, 'expanded', false); if (back) focus(b); tell(); return true }
    const show = (b, enter) => { const same = up === b, p = b.nextElementSibling; shut(); if (same) return; up = b; p.hidden = false; aria(b, 'expanded', true); if (enter) focus($('button:not(:disabled)', p) ?? p); tell() }

    // the hand; near the heart, a petal starts from the heart
    const spot = m => [X + m.offsetX / k, m.offsetY / k], made = () => { const [w, a] = how[tool], [x, y] = hand[0], X = pen[0] - x, Y = pen[1] - y, l = hypot(X, Y); return { ink: tool === 'rub' ? '' : ink, a, m: turns(), d: tool === 'petal' ? petal(x, y, atan2(X, -Y), l, l * (.08 + w / 190)) : stroke([...hand, pen], w, tool === 'brush') } }
    on(c, 'pointerdown', m => { if (m.button || hand || shut()) return; c.setPointerCapture(m.pointerId); pen = spot(m); if (tool === 'fill') flood(); else hand = [turns() && tool === 'petal' && hypot(pen[0] - CX, pen[1] - CY) < 16 ? [CX, CY] : pen]; ask() })
    on(c, 'pointermove', m => { pen = spot(m); ask(); if (!hand) return; const p = hand.at(-1), n = p.map((v, i) => mix(v, pen[i], .6)); if (hypot(n[0] - p[0], n[1] - p[1]) > 1.5) hand.push(n) })
    on(c, 'pointerup pointercancel', () => { if (hand) { const o = made(); hand = null; edit({ things: [...now().things, o] }) } }); on(c, 'pointerleave', () => { if (!hand) { pen = null; ask() } })
    // the lotus, the sea and the paper take a colour whole; the rest is filled up to its edges
    const flood = () => {
      const s = now(), [x, y] = pen.map(v => max(0, floor(v))), i = (y * W + x) * 4, D = picture(s, W).getContext('2d').getImageData(0, 0, W, H).data, hex = '#' + each([...D.slice(i, i + 3)], v => v.toString(16).padStart(2, '0')), to = blend(hex, ink, how.fill[1]), [{ lotus } = {}, ...rest] = s.things
      if (lotus?.includes(hex)) return edit({ things: [{ lotus: lotus.map(v => v === hex ? to : v) }, ...rest] }); if (hex === s.sea) return edit({ sea: to }); const d = pour(D, x, y, s.sea ? LINE - 12 : H - 1); edit(d ? { things: [...s.things, { d, ink: to, w: 2.2, m: turns() }] } : { paper: to })
    }

    // what one pulls (`set` is told how far along both sides, or the step of an arrow), what one clicks, the keys
    const pull = (n, x, y, set, done) => {
      let held; const to = m => held && set(clamp((m.offsetX - x) / (n.clientWidth - 2 * x), 0, 1), clamp((m.offsetY - y) / (n.clientHeight - 2 * y), 0, 1)); on(n, 'pointerdown', m => { held = true; n.setPointerCapture(m.pointerId); to(m) }); on(n, 'pointermove', to)
      on(n, 'pointerup pointercancel', () => { if (held) done?.(); held = false }); on(n, 'keydown', m => { const d = { ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowLeft: [-1, 0], ArrowDown: [0, -1] }[m.key]; if (d) set(0, 0, d) })
    }
    pull(fan, 15, 0, (p, r, d) => { if (d) edit({ n: clamp(now().n + d[0] + d[1], 2, 12) }); else { halt(); A = [A[0], 2 + 10 * p, 1]; knob(); ask() } }, () => edit({ n: round(A[1]) }))
    pull(chart, 22, 24, (p, r, d) => { const h = how[tool]; h[0] = d ? clamp(h[0] + d[0] * 2, 2, 64) : wide(p); h[1] = clamp(d ? h[1] + d[1] * .1 : 1 - .9 * r, .1, 1); sync() })
    pull(pick, 22, 24, (p, r, d) => { tone = d ? [clamp(tone[0] + d[0] / 14, 0, 1), clamp(tone[1] - d[1] / 4, 0, 1)] : [p, r]; mine = ink = tint(...tone); sync() }, () => shut())
    on(e, 'pointerdown focusin', m => { if (up && !up.contains(m.target) && !up.nextElementSibling.contains(m.target)) shut() })
    on(e, 'click', m => { const b = m.target.closest('button'), d = b?.dataset, key = !m.detail; if (!b) return; if (d.do) { shut(key); act[d.do]() } else if (d.tool) tool = d.tool; else if (d.sheet) turn({ ...doc, at: +d.sheet }); else if (b === own ? !mine || ink === mine : !d.ink) show(b, key); if ('ink' in d) { ink = d.ink || (mine = tint(...tone)); if (tool === 'rub') tool = 'brush' } sync() })
    on(e, 'keydown', m => {
      const k = m.key.toLowerCase(), b = m.target, d = { arrowdown: 1, arrowright: 1, arrowup: -1, arrowleft: -1 }[k], near = (l, n) => { const o = l[(l.indexOf(n) + d + l.length) % l.length]; focus(o); return o }, w = { n: 'new', d: 'twin', m: 'mirror' }[k]
      if (k === 'escape') { if (hand) hand = null; else if (!shut(true)) return; ask() } else if (m.metaKey || m.ctrlKey || m.altKey) { if (!/^[zy]$/.test(k)) return; act[k === 'z' && !m.shiftKey ? 'undo' : 'redo']() }
      else if (d && b.closest('nav')) {
        const was = up; if (/left|right/.test(k)) { const n = near($$('nav [aria-expanded]', e), was ?? b); if (was) show(n, b !== was) } else if (was) near([was, ...$$('button:not(:disabled)', was.nextElementSibling)], b); else show(b, true)
      } else if (d) { if (b.matches('[role=radio]')) { const n = near($$('[role=radio]', b.parentNode), b); if (n !== own || mine) n.click() } } else if (w && !up) act[w](); else return; m.preventDefault()
    })
    return {
      // the poster is always the lotus; the sheet one had left comes back while the device opens
      shape(mode) { const was = small, w = c.clientWidth || 176, h = c.clientHeight || 190; small = mode === 'small'; shut(); hand = pen = null; halt(); f = +!(small || was); k = h / H; X = CX - w / k / 2; c.width = w * 2; c.height = h * 2; A = goal(); paint(); sync() },
      grow(o) { const was = f < .5; f = clamp((o - .3) / .6, 0, 1); A[2] = 0; if (o === 1) settle(); else { paint(); if (was !== f < .5) sync() } },
      pause() { cancelAnimationFrame(frame); clearTimeout(soon); halt(); frame = soon = 0 }, resume() { if (!small && f === 1) settle() },
    }
  },
}
