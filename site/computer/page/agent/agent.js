// A window of Unbound Browser with a page in it, and an agent that tries the page with its own pointer, then asks what to do.
//   agent(root, { lang, scene = 'shop', calm }) fills an empty element → { pause(), resume(), show(scene) }     scenes: shop, stock, web, support
// A simulation: the rules are in scenes.js. The visitor can use the page at any time; the agent waits, then looks again.
// Height: 520px, or --agent-high given by the page; on a phone it is as high as it needs.
import { strings } from './words.js'
import { SCENES } from './scenes.js'

const ARROW = 'M3 2L21 11.500L12.600 13.800L8.600 21.600Z', ICONS = {
  shop: '<path fill="#F78BB6" d="M10 16C4 13 3 8 5 5C8 6 10 9 10 16ZM10 16C16 13 17 8 15 5C12 6 10 9 10 16Z"/><path fill="#FFC3DA" d="M10 16C6 11 7 5 10 2C13 5 14 11 10 16Z"/>', stock: '<path fill="#7C9BFF" d="M2 3h7v6H2zM11 3h7v6h-7zM2 11h7v6H2z"/><path fill="none" stroke="#7C9BFF" stroke-width="1.500" d="M11.700 11.700h5.600v4.600h-5.600z"/>',
  web: '<path fill="#FFD25A" d="M4 2h12v16H4z"/><path stroke="#5A3B00" stroke-width="1.500" d="M7 6h6M7 9h6M7 12h4"/>', support: '<path fill="#FF9A7F" d="M2 4h16v10H9l-4 4v-4H2z"/>',
}
const line = d => `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="${d}"/></svg>`, ease = k => k < .5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2, mix = (a, b, k) => a + (b - a) * k
let sheet
export function agent(root, { lang = 'en', scene = 'shop', calm = matchMedia('(prefers-reduced-motion: reduce)').matches } = {}) {
  sheet ??= document.head.appendChild(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL('agent.css', import.meta.url).href }))
  const t = strings[lang] ?? strings.en, names = Object.keys(SCENES), id = 'agent-' + Math.random().toString(36).slice(2, 7)
  root.classList.add('agent'); root.setAttribute('role', 'group'); root.setAttribute('aria-label', t.window)
  root.innerHTML = `<div class="ag-tabs"><div role="tablist" aria-label="${t.tabs}">${names.map(n => `<button type="button" role="tab" data-scene="${n}" id="${id}-${n}" aria-controls="${id}"><svg viewBox="0 0 20 20" aria-hidden="true">${ICONS[n]}</svg><span class="ag-long">${t[n].tab}</span><span class="ag-short">${t[n].short}</span></button>`).join('')}</div></div>
  <div class="ag-bar" aria-hidden="true">${line('M12 4L6 10L12 16')}${line('M8 4L14 10L8 16')}${line('M16 10a6 6 0 1 1-2-4.500M16 3v4h-4')}<p>${line('M5 9h10v8H5zM7 9V7a3 3 0 0 1 6 0v2')}<span></span></p></div>
  <div class="ag-body" role="tabpanel" id="${id}"><div class="ag-page"></div>
    <div class="ag-over" aria-hidden="true"><i class="ag-ring"></i><i class="ag-tap"></i><div class="ag-hand"><svg viewBox="0 0 24 24"><path d="${ARROW}"/></svg><b>${t.agent}</b></div></div>
    <div class="ag-side" role="group" aria-label="${t.side}"><p class="ag-who"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ARROW}"/></svg>${t.agent}<small>${t.stage}</small></p><ol></ol><p class="ag-says" role="status"></p><label class="ag-note" hidden><span></span><textarea rows="5" maxlength="500" spellcheck="false"></textarea></label><div class="ag-ways"><button type="button" class="ag-main"></button><button type="button" class="ag-quiet"></button></div><p class="ag-true">${t.true}</p></div></div>`
  const $ = s => root.querySelector(s), body = $('.ag-body'), page = $('.ag-page'), hand = $('.ag-hand'), ringed = $('.ag-ring'), tap = $('.ag-tap'), list = $('ol'), says = $('.ag-says'), note = $('.ag-note'), draft = $('textarea'), main = $('.ag-main'), quiet = $('.ag-quiet'), tabs = [...root.querySelectorAll('[role=tab]')]
  let S, name, phase = 'wait', turn = 0, seen = false, held = false, now = 0, last = 0, frame = 0, spot = [0, 0], around = null, later = 0
  const waits = new Set(), say = s => { says.textContent = s }

  // ---- its clock: it only goes on while the window is seen
  const loop = time => { frame = 0; now += last ? Math.min(50, time - last) : 0; last = time; for (const w of [...waits]) if (w()) waits.delete(w); wake() }
  const wake = () => { if (frame) return; if (waits.size && seen && !held) frame = requestAnimationFrame(loop); else last = 0 }
  /** `f` from 0 to 1 in so many milliseconds. What belongs to an earlier turn never ends: that turn is over. */
  const each = (ms, f) => new Promise(ok => { if (calm) { f?.(1); return ok() } const from = now, me = turn; waits.add(() => { if (me !== turn) return true; const k = Math.min(1, (now - from) / ms); f?.(k); if (k === 1) ok(); return k === 1 }); wake() })

  // ---- its hand
  const box = e => { const r = e.getBoundingClientRect(), b = body.getBoundingClientRect(); return [r.left - b.left, r.top - b.top, r.width, r.height] }, point = (e, x = .5, y = .5) => { const b = box(e); return [b[0] + b[2] * x, b[1] + b[3] * y] }
  const put = (x, y) => { spot = [x, y]; hand.style.transform = `translate(${x}px,${y}px)`; hand.classList.toggle('left', x > page.clientWidth - 90); hand.classList.toggle('up', y > page.clientHeight - 52 && y < page.clientHeight) }
  const a = {
    each,
    async go(e, x, y) { const [X, Y] = spot, [tx, ty] = point(e, x, y), far = Math.hypot(tx - X, ty - Y), bow = Math.min(46, far * .14); await each(Math.max(420, Math.min(980, far * 2.1)), k => { const q = ease(k), [px, py] = point(e, x, y); put(mix(X, px, q), mix(Y, py, q) - Math.sin(Math.PI * q) * bow) }); await each(140) },
    async press(e) { await a.go(e, .5, .62); hand.classList.add('down'); await each(120); if (!calm) { tap.style.transform = `translate(${spot[0]}px,${spot[1]}px)`; tap.classList.remove('on'); void tap.offsetWidth; tap.classList.add('on') } e.click(); await each(130); hand.classList.remove('down'); await each(200) },
    async type(e, words) { await a.go(e, .3, .7); for (let i = calm ? words.length : 1; i <= words.length; i++) { e.value = words.slice(0, i); e.dispatchEvent(new Event('input', { bubbles: true })); await each(words.length > 12 ? 26 : 95) } await each(220) },
    async sweep(all, f) { await a.go(all[0]); let i = 0; await each(Math.min(1500, 260 + all.length * 34), k => { while (i < all.length && i <= k * (all.length - 1)) f(all[i++]); put(...point(all[Math.max(0, i - 1)])) }) },
    async drag(e, to, drop) { await a.go(e, .3, .6); hand.classList.add('down'); await each(160); const [X, Y] = spot, [tx, ty] = point(to, .34, .52); e.classList.add('held'); await each(760, k => { const q = ease(k), x = mix(X, tx, q), y = mix(Y, ty, q); put(x, y); e.style.transform = calm ? '' : `translate(${x - X}px,${y - Y}px) rotate(${Math.sin(Math.PI * q) * -3}deg)` }); e.classList.remove('held'); e.style.transform = ''; hand.classList.remove('down'); drop(); await each(260) },
    ring(e) { around = e; hoop() },
  }
  const hoop = () => { ringed.classList.toggle('on', !!around); if (!around) return; const [x, y, w, h] = box(around), g = 7; Object.assign(ringed.style, { transform: `translate(${x - g}px,${y - g}px)`, width: w + 2 * g + 'px', height: h + 2 * g + 'px' }) }

  /** The text to approve is always seen whole: short of room, the list keeps only what needs an answer. */
  const fit = () => { if (note.hidden) return; root.classList.remove('tight'); if (draft.scrollHeight > draft.clientHeight + 2) root.classList.add('tight') }

  // ---- what it does: one goal after the other, the note, then it waits
  const clear = () => { turn++; clearTimeout(later); waits.clear(); around = null; hoop(); hand.classList.remove('down'); page.querySelectorAll('.held').forEach(e => { e.classList.remove('held'); e.style.transform = '' }) }
  const ways = (one, two) => { const had = [main, quiet].includes(document.activeElement); main.hidden = !one; main.textContent = one ?? ''; quiet.hidden = !two; quiet.textContent = two ?? ''; if (had && document.activeElement !== main && document.activeElement !== quiet) (one ? main : quiet).focus() }
  const to = p => { phase = p; root.dataset.phase = p }
  const goals = () => { list.innerHTML = t[name].goals.map(g => `<li><i></i><p><b>${g}</b><span></span></p></li>`).join('') }
  async function run(first) {
    clear(); to('work'); const w = t[name]; goals(); note.hidden = true; ways(null, t.stop); say(first ?? w.start); await each(700)
    for (const [i, g] of S.goals.entries()) {
      const l = list.children[i]; l.className = 'now'; await g.go(a); const { ok, say: words } = g.look(); l.className = ok ? 'ok' : 'no'; l.querySelector('span').textContent = words; await each(520)
    }
    const words = S.text(); to('note'); note.firstElementChild.textContent = w.note; note.hidden = false; draft.value = words; fit(); await each(Math.min(2200, words.length * 13), k => { draft.value = words.slice(0, Math.ceil(words.length * k)) }); to('ask'); say(S.turn()); ways(w.ok, t.drop); main.disabled = false
  }
  /** Somebody uses the page: it waits until they have finished, then looks again. */
  const yours = e => { if (!e.isTrusted || !['work', 'note', 'ask', 'yours'].includes(phase)) return; if (e.type === 'keydown' && !/^(Arrow|Home|End|Page)/.test(e.key)) return; if (e.type === 'click' && !e.target.closest('button')) return; clear(); to('yours'); note.hidden = true; goals(); say(t.yours); ways(null, t.stop); later = setTimeout(() => run(t.again), 6000) }
  for (const n of ['click', 'input']) page.addEventListener(n, yours)
  const end = words => { clear(); to('end'); note.hidden = true; say(words); ways(null, t.restart) }
  main.addEventListener('click', () => { if (phase === 'ask') { const words = draft.value.trim(); S.approve?.(words); end(t[name].done) } else show(name) })
  quiet.addEventListener('click', () => { if (phase === 'end') show(name); else if (phase === 'ask') end(t.dropped); else { clear(); to('end'); goals(); say(t.stopped); ways(null, t.restart) } })
  draft.addEventListener('input', () => { main.disabled = !draft.value.trim() })

  function show(n = name) {
    if (!SCENES[n]) n = 'shop'; clear(); name = n; S = SCENES[n](t[n], lang); page.innerHTML = S.html; page.dataset.scene = n; S.mount(page); $('.ag-bar span').textContent = t[n].url
    for (const b of tabs) { const on = b.dataset.scene === n; b.setAttribute('aria-selected', on); b.tabIndex = on ? 0 : -1; if (on) body.setAttribute('aria-labelledby', b.id) }
    goals(); note.hidden = true; say(t[n].start); ways(null, t.stop); to('wait'); put(page.clientWidth * .72, page.clientHeight + 30); begin()
  }
  const begin = () => { if (phase === 'wait' && seen && !held) run() }
  tabs.forEach((b, i) => { b.addEventListener('click', () => show(b.dataset.scene)); b.addEventListener('keydown', e => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (d) { e.preventDefault(); const n = tabs[(i + d + tabs.length) % tabs.length]; n.focus(); show(n.dataset.scene) } }) })
  new IntersectionObserver(all => { seen = all.at(-1).intersectionRatio > .3; begin(); wake() }, { threshold: [0, .3, .5] }).observe(body)
  new ResizeObserver(() => { hoop(); if (phase === 'ask') fit() }).observe(page); page.addEventListener('transitionend', hoop)
  show(scene)
  return { pause() { held = true }, resume() { held = false; begin(); wake() }, show }
}
