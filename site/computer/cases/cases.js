// The applications that were tried, in three moments. One window that stays while what is under it changes; four projects and the one thing
// that changes in each; a scene of OBS between its two costs. Each moment plays by itself while it is seen, and only then.
import { choice } from '../../design/choice/choice.js'
import { OBS, PROJECTS, strings } from './words.js'

const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), here = f => new URL(f, import.meta.url).href

// ---- the editor: a file, its colours (those of the editor's own dark theme) and its small map
const ADDED = "  leaf.open(petals, 'pink')", LINE = 5
const FILE = `import { pond } from './pond'

// One water lily for each guest.
export function lily(petals: number) {
  const leaf = pond.leaf()
  return leaf
}

const guests = ['Lily', 'Mint', 'Moss']

export const table = guests.map(
  (name, i) => ({ name, seat: lily(8 + i) })
)

// The pond is full when every seat is taken.
export function full() {
  return table.every(({ seat }) => seat.taken)
}

export function close() {
  for (const { seat } of table) seat.fold()
}`.split('\n')
const KEY = /^(import|from|export|return|for|of)$/, DEF = /^(const|function)$/, FIXED = /^(leaf|guests|table)$/
let depth = 0
const parts = l => [...l.matchAll(/(\/\/.*)|('[^']*')|(=>)|([A-Za-z]+)(?=\()|([A-Za-z]+)|(\d+)|([([{])|([)\]}])|([^A-Za-z\d'()[\]{}]+?(?=\/\/|=>|$|[A-Za-z\d'()[\]{}]))/g)].map(([s, m, q, a, call, word, n, open, shut]) =>
  [s, m ? 'm' : q ? 's' : a ? 'd' : (call || word) && KEY.test(s) ? 'k' : (call || word) && DEF.test(s) ? 'd' : call ? 'f' : word ? s === 'number' ? 't' : FIXED.test(s) ? 'c' : 'v' : n ? 'n' : open ? 'b' + depth++ % 3 : shut ? 'b' + --depth % 3 : ''])
const ink = l => parts(l).map(([s, c]) => c ? `<i class="${c}">${esc(s)}</i>` : esc(s)).join('')
const map = lines => lines.map((l, y) => { let x = 0; return parts(l).map(([s, c]) => { const at = x; x += s.length; return s.trim() ? `<path class="${c}" d="M${at} ${y * 3 + 1}h${s.trimEnd().length}"/>` : '' }).join('') }).join('')

const ICONS = ['<path d="M9 6V3.500h7l4 4V17H9zM16 3.500V8h4M9 7H4v13.500h10V17"/>', '<circle cx="14" cy="9.500" r="5.500"/><path d="M10 13.500 4 20"/>', '<circle cx="7" cy="5" r="2.200"/><circle cx="7" cy="19" r="2.200"/><circle cx="17" cy="9" r="2.200"/><path d="M7 7.200v9.600M17 11.200c0 3-10 1.800-10 5.600"/>', '<path d="M7 4.500 19 12 7 19.500z"/>', '<path d="M4 11h9v9H4zM4 11V4.500h7V11M13 20v-9M4 15.500h9M15 3.500h5.500V9H15z"/>']
const LOW = ['<circle cx="12" cy="9" r="3.400"/><circle cx="12" cy="12" r="9"/><path d="M6 18.500c1-3 3-4.500 6-4.500s5 1.500 6 4.500"/>', '<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="6.500"/><path d="M12 3v2.500M12 18.500V21M3 12h2.500M18.500 12H21M5.600 5.600l1.800 1.800M16.600 16.600l1.800 1.800M5.600 18.400l1.800-1.800M16.600 7.400l1.800-1.800"/>']
const svg = (d, c = '') => `<svg viewBox="0 0 24 24"${c && ` class="${c}"`} aria-hidden="true">${d}</svg>`
const KIND = { ts: ['TS', '#519ABA'], js: ['JS', '#B08A00'], json: ['{}', '#A8790A'], md: ['i', '#519ABA'], html: ['<>', '#D0562B'], rs: ['R', '#A3532C'], toml: ['T', '#8A5A44'] }
const row = (n, on = '') => `<p${on}>${n[0] === '/' ? `<u></u>${n.slice(1)}` : `<b style="color:${KIND[n.split('.').pop()][1]}">${esc(KIND[n.split('.').pop()][0])}</b>${n}`}</p>`
const LIGHTS = '<span class="lights"><i></i><i></i><i></i></span>', PANES = '<span class="panes"><svg viewBox="0 0 12 12"><path d="M1 6.500h10"/></svg><svg viewBox="0 0 12 12"><path d="M1.500 1.500h9v9h-9z"/></svg><svg viewBox="0 0 12 12"><path d="m1.500 1.500 9 9m0-9-9 9"/></svg></span>'

const editor = c => `<div class="editor" role="img" aria-label="${c.picture}"><div class="cap">${LIGHTS}<span class="find">${svg('<circle cx="14" cy="9.500" r="5.500"/><path d="M10 13.500 4 20"/>')}garden</span></div>
  <div class="icons">${ICONS.map((d, i) => svg(d, i ? '' : 'here')).join('')}<span></span>${LOW.map(d => svg(d)).join('')}</div>
  <div class="tree"><p class="head">Explorer</p><p class="root"><u></u>garden</p>${row('/src')}<div class="deep">${row('lily.ts', ' class="here"')}${row('pond.ts')}${row('table.ts')}</div>${row('package.json')}${row('README.md')}</div>
  <div class="tabs"><span class="here">${row('lily.ts')}<em></em></span><span>${row('pond.ts')}</span></div>
  <div class="text"><p class="crumbs">src<s></s><b style="color:#519ABA">TS</b>lily.ts</p><div class="sheet"><div class="nums">${Array.from({ length: FILE.length + 1 }, (_, i) => `<p>${i + 1}</p>`).join('')}</div><div class="code">${FILE.slice(0, LINE).map(l => `<p>${ink(l)}</p>`).join('')}<div class="added"><p>${ink(ADDED)}</p><u></u></div><div class="after">${FILE.slice(LINE).map(l => `<p>${ink(l)}</p>`).join('')}</div></div>
    <svg class="map" viewBox="0 0 60 ${3 * FILE.length + 3}" aria-hidden="true">${map([...FILE.slice(0, LINE), ADDED, ...FILE.slice(LINE)])}</svg></div>
    <div class="shell"><p class="names"><span>Problems</span><span>Output</span><span class="here">Terminal</span></p><p><b>garden %</b> <span class="typed">ls src</span><u></u></p><p class="answer">lily.ts&nbsp;&nbsp;&nbsp;pond.ts&nbsp;&nbsp;&nbsp;table.ts</p><p class="answer"><b>garden %</b></p></div></div>
  <div class="foot"><span class="far"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.500 6.500 8 3 11.500M13 4.500 9.500 8 13 11.500"/></svg></span><span>main</span><span class="place">Ln 6, Col 1</span><span>UTF-8</span><span>TypeScript</span></div></div>`

// ---- four projects: their folder, and what stands beside it
const cut = s => { const changed = s[0] === '*'; if (changed) s = s.slice(1); const deep = s[0] === '>'; return [deep ? s.slice(1) : s, changed, deep] }
const files = l => `<ul>${l.map(f => { const [n, changed, deep] = cut(f), dir = n.endsWith('/'), end = n.split('.').pop(); return `<li class="${[changed && 'new', deep && 'deep'].filter(Boolean).join(' ')}"><i class="${dir ? 'dir' : /exe|dll/.test(end) ? 'bin' : 'doc'}">${dir || /exe|dll/.test(end) ? '' : esc(KIND[end]?.[0] ?? '')}</i><span>${esc(dir ? n.slice(0, -1) : n).replace(/\\/g, '\\<wbr>')}</span></li>` }).join('')}</ul>`
const RUST = /("[^"]*")|((?<![-\w])(?:type|features|version|path|false)\b)|(&lt;[^&]*&gt;)/g
const beside = b => b.kind === 'files' ? files(b.files) : `<div class="${b.kind}">${b.lines.map(l => { if (l[0] === '=') return `<p class="file">${l.slice(1)}</p>`; const [s, changed] = cut(l); return `<p class="${changed ? 'new' : l[0] === '~' ? 'was' : ''}">${l[0] === '~' ? '<s>' : ''}${b.kind === 'code' ? esc(s).replace(/^ +/, x => '&nbsp;'.repeat(x.length)).replace(RUST, (m, q, w) => `<i class="${q ? 's' : w ? 'd' : 't'}">${m}</i>`) : esc(s.replace('~', '')).replace(/[/\\_]/g, '$&<wbr>')}${l[0] === '~' ? '</s>' : ''}</p>` }).join('')}</div>`
const frame = (name, l, body) => `<div class="win ${name}"><div class="cap">${LIGHTS}${l.map(([k, at]) => `<span class="at" data-of="${k}" data-sys="${PROJECTS[k].on}">${esc(at)}</span>`).join('')}${PANES}</div><div class="stack">${body}</div></div>`

export function cases(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, c = t.code, a = t.asks, o = t.stream, kinds = Object.keys(PROJECTS), calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  const part = (k, html) => `<div class="of" data-of="${k}">${html}</div>`
  const side = i => `<div class="cost c${i}" style="--share:${OBS.memory[i] / Math.max(...OBS.memory)}"><p>${o.sides[i]}</p><div><b>${OBS.memory[i]}<small> ${o.unit}</small></b><span class="many" aria-hidden="true">${'<i></i>'.repeat(OBS.processes[i])}</span><span>${OBS.processes[i]} ${o.many}</span></div></div>`
  root.classList.add('cases')
  root.innerHTML = `<div class="tried same" data-step="0" data-under="old"><h2>${t.title}</h2>
  <div class="bench">${editor(c)}
    <div class="rail"><div class="push"><p class="lily"><b>${c.now[0][0]}</b> ${c.now[0][1]}</p><p class="v8"><b>${c.now[1][0]}</b> ${c.now[1][1]}</p><p class="gone"><b>${c.old[0]}</b> ${c.old[1]}</p></div></div></div>
  <div class="tell"><h3>${c.name}</h3><p>${c.say}</p><ol>${c.steps.map((s, i) => `<li><button type="button"${i ? '' : ' aria-current="step"'}>${s}</button></li>`).join('')}</ol><p class="done">${c.done.map(d => `<span>${d}</span>`).join('')}</p><p class="small">${c.note}</p></div></div>

<div class="tried asks" data-kind="${kinds[0]}" data-on="${PROJECTS[kinds[0]].on}"><h3>${a.title}</h3><p class="lead">${a.say}</p>
  <div class="ask"><div class="choice" role="radiogroup" aria-label="${a.pick}">${kinds.map((k, i) => `<button type="button" role="radio" data-v="${k}" aria-checked="${!i}">${a.families[k][0]}</button>`).join('')}</div><div class="stack">${kinds.map(k => part(k, `<p>${a.families[k][1]}</p><p class="small">${a.families[k][2]}</p>`)).join('')}</div></div>
  <div class="desk">${frame('folder', kinds.map(k => [k, PROJECTS[k].at]), kinds.map(k => part(k, files(PROJECTS[k].files))).join(''))}${frame('beside', kinds.map(k => [k, PROJECTS[k].beside.at]), kinds.map(k => part(k, beside(PROJECTS[k].beside))).join(''))}</div></div>

<div class="tried stream"><h3>${o.name}</h3><p class="lead">${o.say}</p>
  <div class="scale">${side(0)}
    <div class="obs" role="img" aria-label="${o.picture}"><div class="cap"><span class="at">OBS 31.1.2</span>${PANES}</div><p class="menu">${o.menu.map(m => `<span>${m}</span>`).join('')}</p>
      <div class="room"><div class="air"><div class="live"><img src="${here('game.webp')}" width="1040" height="585" alt="" loading="lazy" decoding="async"><div class="web"><p class="alert"><b>${o.alert[0]}</b>${o.alert[1]}</p><div class="chat">${[...o.chat, ...o.chat].map(([who, says], i) => `<p class="w${i % 4}"><b>${who}</b> ${says}</p>`).join('')}</div>${'<i></i>'.repeat(8)}</div></div></div>
      <div class="docks">${[o.scenes.map((s, i) => `<p${i ? '' : ' class="here"'}>${s}</p>`).join(''), o.sources.map((s, i) => `<p${i ? '' : ' class="here"'}>${s}</p>`).join(''), o.sound.map((s, i) => `<p class="sound m${i}">${s}<i></i></p>`).join(''), o.buttons.map(s => `<p class="key">${s}</p>`).join('')].map((d, i) => `<div><b>${o.docks[i]}</b>${d}</div>`).join('')}</div></div></div>
    ${side(1)}</div>
  <p class="small">${o.note}</p></div>`

  const $ = s => root.querySelector(s), all = s => [...root.querySelectorAll(s)]

  // ---- the first moment: what is under the window is pushed out, then four steps, again and again
  const same = $('.same'), steps = all('.tell button'), done = all('.done span'), added = $('.added'), typed = $('.typed'), spot = $('.place')
  let turn = 0
  const wait = ms => new Promise(ok => setTimeout(ok, ms))
  const step = i => { same.dataset.step = i; steps.forEach((b, k) => k === i ? b.setAttribute('aria-current', 'step') : b.removeAttribute('aria-current')); done.forEach((d, k) => { d.className = k === i ? 'on' : '' }) }
  const write = async (e, n, mine, say) => { for (let i = 0; i <= n; i++) { if (turn !== mine) return; e.style.setProperty('--n', i); say?.(i); await wait(i % 7 === 3 ? 170 : 62) } }
  const full = i => { added.style.setProperty('--n', i > 0 ? ADDED.length : 0); typed.style.setProperty('--n', i > 1 ? 6 : 0); spot.textContent = `Ln 6, Col ${i > 0 ? ADDED.length + 1 : 1}` }
  /** Goes on from step `i` until the moment is out of sight, or someone goes elsewhere in it; `once`: a step someone chose stays. */
  const play = async (i, first, once) => {
    const mine = ++turn, stop = () => turn !== mine
    if (first) { full(0); step(0); same.dataset.under = 'old'; await wait(1100); if (stop()) return; same.dataset.under = 'new'; await wait(2600); if (stop()) return; i = 1 }
    for (; !stop(); i = (i + 1) % 4) {
      full(i - 1); step(i)
      if (i === 0) await wait(2400)
      if (i === 1) { await wait(500); await write(added, ADDED.length, mine, n => { spot.textContent = `Ln 6, Col ${n + 1}` }); await wait(1500) }
      if (i === 2) { await wait(900); await write(typed, 6, mine); await wait(300); if (stop()) return; same.classList.add('answers'); await wait(2400) }
      if (i === 3) await wait(4200)
      if (once) return
    }
  }
  const still = i => { turn++; full(i); step(i); same.classList.toggle('answers', i > 1) }
  new MutationObserver(() => { if (same.dataset.step < 2) same.classList.remove('answers'); if (same.dataset.step > 2) same.classList.add('answers') }).observe(same, { attributeFilter: ['data-step'] })
  steps.forEach((b, i) => b.addEventListener('click', () => { same.dataset.under = 'new'; if (calm) still(i); else play(i, false, true) }))
  if (calm) { same.dataset.under = 'new'; still(3) }

  // ---- the second: one family after the other, until someone chooses. The window beside is as high as what it says; the room it takes stays
  const desk = $('.desk'), side2 = $('.win.beside'), high = e => 40 + e.firstElementChild.offsetHeight
  const fit = () => { const wide = getComputedStyle(desk).display === 'grid', l = [...side2.querySelectorAll('.of')]; side2.style.height = `${high(l.find(e => e.dataset.of === asks.dataset.kind))}px`; desk.style.minHeight = `${(wide ? 0 : side2.previousElementSibling.offsetHeight) + parseFloat(getComputedStyle(side2).marginTop) + Math.max(...l.map(high))}px` }
  const asks = $('.asks'), pick = $('.asks .choice'), show = k => { asks.dataset.kind = k; asks.dataset.on = PROJECTS[k].on; for (const e of asks.querySelectorAll('[data-of]')) { const on = e.dataset.of === k; e.classList.toggle('now', on); e.setAttribute('aria-hidden', !on) } fit() }
  let chosen = calm, next = 0, busy = false
  show(kinds[0]); choice(pick, k => { chosen = true; clearInterval(next); show(k) })
  new ResizeObserver(fit).observe(desk); document.fonts?.ready.then(fit)
  asks.addEventListener('pointerenter', () => { busy = true }); asks.addEventListener('pointerleave', () => { busy = false })
  const go = () => { if (busy || asks.contains(document.activeElement)) return; const k = kinds[(kinds.indexOf(asks.dataset.kind) + 1) % 4]; choice(pick, undefined, k); show(k) }

  // ---- nothing runs out of sight. The first waits for what is under its window, the last for its two sides: they are what moves
  const rail = $('.rail'), costs = $('.c0'), moments = new Map([
    [same, on => { if (calm) return; if (on) play(0, true); else turn++ }],
    [asks, on => { clearInterval(next); if (on && !chosen) next = setInterval(go, 7000) }],
    [$('.stream'), () => {}],
  ]), seen = new Set(), tell = () => { for (const [e, run] of moments) { const on = seen.has(e) && !document.hidden; if (on !== e.classList.contains('seen')) { e.classList.toggle('seen', on); run(on) } } }
  const watch = new IntersectionObserver(l => { for (const { target: e, intersectionRatio: r } of l) { const on = e === rail ? same : e; if (e === costs) { if (r > .45) { costs.classList.add('met'); watch.unobserve(e) } } else if (r > .3) seen.add(on); else if (r < .08) seen.delete(on) } tell() }, { threshold: [0, .08, .3, .31, .46, .5] })
  for (const e of [rail, asks, $('.stream'), costs]) watch.observe(e)
  document.addEventListener('visibilitychange', tell)
  return {}
}
