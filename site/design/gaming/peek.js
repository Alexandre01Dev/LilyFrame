// For a moment, in each flight, one piece of the interface is pointed at, and its lines are read beside it while the game goes on.
// (codes.js reads the pieces in the same way, for whoever plays.) Nothing here is written by hand: the HTML is the element's own, at this very instant (what is long is folded: …), and the CSS is what huds.css says of it.
const { min, max, exp, round } = Math, clamp = (v, a, b) => max(a, min(b, v)), safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')

/** Each flight: `on` the piece; `from`, `to` on the flight's own clock; `wide` how many letters a line may have (the card itself stands on the other side of the picture);
 *  `label` how far above the piece its own title is; `html` where the lines begin (the piece itself, else), `one` the kinds of which only the first is opened out (`kinds`: the first of each class); `fold` what stays closed, and what one reads in it all the same;
 *  `css` the rules and what is told of each. `small`: what is not the same on a phone; `short`: when the picture is so low there that not all of it has room. */
const PEEKS = {
  // the lamp is lit in the game, and so is its line
  adventure: { on: '.task', from: 7, to: 10.1, wide: 32, one: ['li'], fold: { li: '' }, css: [['.task li.lit', ['background']]], short: { html: 'ol' } },
  // the speed, as it runs
  flight: { on: '.tape.left', from: 5.2, to: 8.2, wide: 34, runs: true, label: 34, fold: { div: '' }, css: [['.tape>b', ['border', 'border-radius', 'background', 'font-size']]], small: { on: '.tape.left>b', label: 0, css: [['.tape>b', ['border', 'background', 'font-size']]] }, short: { css: [['.tape>b', ['border']]] } },
  // one friend passes another: a number changes, the sheet does the movement
  race: { on: '.table', from: 4.2, to: 7.2, wide: 38, style: ['--n'], fold: { li: 'span' }, css: [['.table li', ['transform', 'transition']]], small: { html: 'ol' }, short: { html: 'li', shut: true, css: [['.table li', ['transition']]] } },
  // another island is chosen: another face, another name
  board: { on: '.unit', from: 6.2, to: 9.2, wide: 38, fold: { ul: '' }, css: [['.unit', ['display', 'grid-template-columns', 'gap', 'padding']]], small: { on: '.name', wide: 30, css: [['.board .name', ['padding', 'border-radius', 'background', 'font-weight']]] }, short: { css: [['.board .name', ['background']]] } },
}
/** Classes that only say what is happening to the piece now, and nothing of what it is. */
const PASSING = /^(pointed|off|on|up|first|pick|new|held|none|soon|tells|gone)$/
let asked = null; export const sheet = () => asked ??= fetch(new URL('huds.css', import.meta.url)).then(r => r.ok ? r.text() : null).catch(() => null)

// ---- the lines. A line is a list of [kind, text]: b a tag, q what is between quotes, var a word of the page, i a colour's sample, and '' the rest
const long = l => l.reduce((n, [k, s]) => n + (k === 'i' ? 2 : s.length), 0)
/** The element as it stands in the page. */
export const html = (e, how, depth = 0) => {
  const pad = ['', '  '.repeat(depth)], tag = e.localName, open = [['', '<'], ['b', tag]], kept = [...e.classList].filter(c => !PASSING.test(c) || how.keep?.split(' ').includes(c)).join(' '), own = (how.style ?? []).map(p => [p, e.style.getPropertyValue(p).trim()]).filter(p => p[1])
  if (kept) open.push(['', ' class='], ['q', `"${kept}"`]); own.forEach(([p, v], i) => open.push(...(i ? [] : [['', ' style=']]), ['q', `${i ? '; ' : '"'}${p}: `], ['var', v], ...(i < own.length - 1 ? [] : [['q', '"']]))); if (tag === 'img') { open.push(['', ' src='], ['q', `"…/${e.getAttribute('src').split('/').pop()}"`], ['', '>']); return [[pad, ...open]] } open.push(['', '>'])
  const close = [['', '</'], ['b', tag], ['', '>']], shut = (depth || how.shut) && Object.keys(how.fold ?? {}).find(q => e.matches(q)), text = (how.fold ?? {})[shut], word = text && e.querySelector(text)?.textContent
  if (shut) return [[pad, ...open, ...(word ? [['', '… '], ['var', word], ['', ' …']] : e.firstChild ? [['', '…']] : []), ...close]]
  const inside = [], seen = []; for (const n of e.childNodes) { if (n.nodeType === 3) { const s = n.data.trim(), room = max(12, how.wide - pad[1].length - 2); if (s) inside.push([[['', pad[1] + '  '], ['var', s.length > room ? s.slice(0, room - 1).trimEnd() + '…' : n.nextSibling && /\s$/.test(n.data) ? s + ' ' : s]]]) } else if (n.nodeType === 1) { const kind = n.localName + (how.kinds ? n.className : ''); if ((how.one ?? []).includes(n.localName)) { if (seen.includes(kind)) { if (seen.at(-1) !== '…') { seen.push('…'); inside.push([[['', pad[1] + '  …']]]) } continue } seen.push(kind) } inside.push(html(n, how, depth + 1)) } }
  const flat = [pad, ...open, ...inside.flatMap(l => l.length === 1 ? l[0].slice(1) : [['', ' '.repeat(99)]]), ...close]; if (!seen.length && long(flat) <= how.wide) return [flat]
  return [[pad, ...open], ...inside.flat(), [pad, ...close]]
}
/** What the sheet says of a selector, the last word first asked; on a phone, its own words come after the others'. */
export const rules = (sheet, small) => { const cut = sheet.indexOf('@media(max-width:859px)'), text = (cut < 0 || small ? sheet : sheet.slice(0, cut)).replace(/\/\*[^]*?\*\//g, ''); return (selector, name) => { let said = null; for (let i = text.indexOf(selector + '{'); i >= 0; i = text.indexOf(selector + '{', i + 1)) { if (!/(^|[{}])\s*$/.test(text.slice(max(0, i - 40), i))) continue; for (const d of text.slice(i + selector.length + 1, text.indexOf('}', i)).split(';')) if (d.slice(0, d.indexOf(':')).trim() === name) said = d.slice(d.indexOf(':') + 1).trim() } return said } }
export const css = (list, ask, wide) => list.flatMap(([selector, names]) => {
  const out = [[['b', selector.replace('>', ' > ')], ['', ' {']]]
  for (const n of names) { let v = ask(selector, n); if (!v) continue; const colour = /#[0-9A-Fa-f]{3,8}\b/.exec(v)?.[0], sample = colour ? [['i', colour]] : [], head = ['', `  ${n}: `]
    // (of several movements, the first; what does not fit on the line goes under it)
    if (n === 'transition') v = v.replace(/^([\w-]+ [\d.]+s).+$/, '$1 …'); const line = [head, ...sample, ['q', v], ['', ';']]
    if (long(line) <= wide) out.push(line); else out.push([['', `  ${n}:`]], [['', '    '], ...sample, ['q', v], ['', ';']]) }
  return [...out, [['', '}']]]
})
export const written = ([kind, s], fresh) => kind === 'i' ? `<i style="background:${s}"></i>` : kind || fresh ? `<${kind || 'span'}${fresh ? ' class="new"' : ''}>${safe(s)}</${kind || 'span'}>` : safe(s)

/** Writes lines in a block; the next time, only those that are not what they were, and in them only what is new is marked (`quiet`: not even that). Answers how many. */
export const reader = pre => { let was = []; return (lines, first = false, quiet = false) => {
  if (first || lines.length !== was.length) { pre.innerHTML = lines.map((l, i) => `<span style="--i:${i}">${l.map(k => written(k)).join('')}</span>`).join(''); was = lines.map(l => JSON.stringify(l)); return lines.length }
  lines.forEach((l, i) => { const said = JSON.stringify(l); if (said === was[i]) return; const old = JSON.parse(was[i]).map(k => JSON.stringify(k)), keys = l.map(k => JSON.stringify(k)); let a = 0, z = 0; while (a < keys.length && keys[a] === old[a]) a++; while (z < keys.length - a && z < old.length - a && keys.at(-1 - z) === old.at(-1 - z)) z++; was[i] = said; pre.children[i].innerHTML = l.map((k, n) => written(k, !quiet && !!k[0] && k[0] !== 'b' && n >= a && n < l.length - z && (keys.length !== old.length || keys[n] !== old[n]))).join('') }); return lines.length
} }

/** `made`: the four interfaces. `step(d)` after each picture; `pace`: how fast the game goes, 1 or a little less. */
export const peeks = ({ rig, made, ready }) => {
  const layer = Object.assign(document.createElement('div'), { className: 'peek', innerHTML: '<svg><rect/><path pathLength="1"/><circle r="5"/></svg><div class="read" hidden><pre></pre><b>HTML</b><pre></pre><b>CSS</b></div>' }); rig.append(layer)
  const card = layer.querySelector('.read'), [tags, sheetOf] = layer.querySelectorAll('pre'), path = layer.querySelector('path'), dot = layer.querySelector('circle'), ring = layer.querySelector('rect'); const tell = reader(tags); let hover = -1e9; card.addEventListener('pointermove', () => { hover = performance.now() }); card.addEventListener('pointerleave', () => { hover = -1e9 }); let text = null, now = null, done = null, gone = 0, box = null
  sheet().then(s => { text = s; ready() })
  /** Where the piece is in the picture: an interface moves its pieces with a translation, or not at all. */
  const where = e => { const m = /translate\(([-\d.]+)px,\s*([-\d.]+)px/.exec(e.style.transform); const up = now.how.label ?? 0; let x = 0, y = 0; for (let n = e; n && !n.matches('.hud'); n = n.offsetParent) { x += n.offsetLeft; y += n.offsetTop } return [x + (m ? +m[1] : 0), y + (m ? +m[2] : 0) - up, e.offsetWidth, e.offsetHeight + up] }
  const line = () => { const [x, y, w, h] = where(now.e), { left: a, top: b, wide, high, under } = box, G = under ? 5 : 8; let p, q; for (const [n, v] of Object.entries({ x: x - G, y: y - G, width: w + 2 * G, height: h + 2 * G, rx: box.round + G })) ring.setAttribute(n, v); if (under) { const X = clamp(x + w / 2, a + 26, a + wide - 26); p = [X, y + h + G]; q = [X, b + 14] } else { const Y = clamp(y + h / 2, b + 24, b + high - 24), after = a > x; p = [after ? x + w + G : x - G, Y]; q = [after ? a + 14 : a + wide - 14, Y] } path.setAttribute('d', `M${p.map(round)}L${q.map(round)}`); dot.setAttribute('cx', p[0]); dot.setAttribute('cy', p[1]) }
  /** The lines again. */
  const read = first => tell(html(now.how.html ? now.e.querySelector(now.how.html) : now.e, now.how), first, now.how.runs)
  const open = (scene, d, short = false) => {
    const small = d.narrow, how = { ...PEEKS[scene], ...(small ? PEEKS[scene].small : null), ...(short ? PEEKS[scene].short : null) }, e = made[scene].e.querySelector(how.on), letter = small ? 13 : clamp(15 / d.scale, 17, 19.6); now = { scene, how, e }; clearTimeout(gone)
    card.hidden = false; card.style.setProperty('--letter', letter.toFixed(2) + 'px'); card.style.setProperty('--wide', how.wide + 'ch'); const n = read(true); sheetOf.innerHTML = css(how.css, rules(text, small), how.wide).map((l, i) => `<span style="--i:${n + i + 1}">${l.map(k => written(k)).join('')}</span>`).join('')
    const [x, y, w, h] = where(e), wide = card.offsetWidth, high = card.offsetHeight, left = small ? (d.W - wide) / 2 : x > d.W / 2 ? 12 : d.W - 12 - wide, top = small ? d.H - 14 - high : clamp(y + h / 2 - 60, 40, d.H - 34 - high)
    // (no room for it in this picture: another time)
    if (small ? top < y + h + 16 : top + high > d.H - 8 || (left < x ? left + wide > x - 40 : left < x + w + 40)) { card.hidden = true; now = null; if (small && !short) open(scene, d, true); return } box = { left, top, wide, high, under: small, round: parseFloat(getComputedStyle(e).borderTopLeftRadius) || 4 }; card.style.left = left.toFixed(1) + 'px'; card.style.top = top.toFixed(1) + 'px'; line(); now.piece = e.closest('.hud>*'); now.piece.classList.add('pointed'); rig.classList.remove('peeks'); rig.classList.add('peeks')
  }
  const self = {
    pace: 1, get on() { return !!now },
    /** `ok`: nobody plays or holds the window; `free`: nor moves the pointer over the interface; `over`: the pointer rests there, and what is open waits for it; `s`: the time that went by.
     *  `calm`: nothing moves in the page: the lines of its one picture stay. */
    step(d) {
      const p = PEEKS[d.scene]; self.pace += ((now ? .6 : 1) - self.pace) * (1 - exp(-d.s * 5)); if (!p) return self.stop()
      if (now && (!d.ok || d.scene !== now.scene || (d.clock > p.to && !d.over && !d.calm && performance.now() - hover > 7000) || d.W !== box.W || d.H !== box.H)) { self.stop(); if (!d.calm) return }
      if (now) { read(false); if (d.narrow && now.scene === 'board') line(); return }
      if (d.calm) { if (text && d.ok) { open(d.scene, d); if (box) { box.W = d.W; box.H = d.H } } return }
      if (done && (d.scene !== done || d.clock < p.from)) done = null; if (!text || done || !d.ok || !d.free || d.clock < p.from || d.clock > p.from + .5) return; done = d.scene; open(d.scene, d); if (box) { box.W = d.W; box.H = d.H }
    },
    stop() { if (!now) return; now.piece.classList.remove('pointed'); rig.classList.remove('peeks'); now = null; gone = setTimeout(() => { card.hidden = true }, 420) },
  }
  return self
}
