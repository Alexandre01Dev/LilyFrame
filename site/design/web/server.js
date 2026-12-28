// The server of the same project, in three parts: the same diary in two windows that answer each other through the server's lines; one file that gives
// three programs; and what comes with it. The lines are those of server/, a whole small project that frog checks for its three roles.
import { line } from './paint.js'
import { APP, follow, window_, browser_ } from './frame.js'
const { min, max, round } = Math, NS = 'http://www.w3.org/2000/svg'
const read = async f => { const r = await fetch(new URL(`server/${f}`, import.meta.url)); if (!r.ok) throw Error(`${f}: ${r.status}`); return (await r.text()).trimEnd().split('\n') }
/** Which line of service.flet each stop of the road shows. */
const STOPS = [/^accounts\(/, /^const runs/, /^collection\(/, /^server fun changed/]
/** Whose lines they are: a block of keep.flet says it in its first words. */
const whose = b => /^@role\(device\)/.test(b[0]) ? 'device' : /^(export )?client /.test(b[0]) ? 'client' : /^(export )?server /.test(b[0]) ? 'server' : 'all'
const ICON = {
  client: '<rect width="40" height="40" rx="10" fill="#2C7480"/><rect x="7" y="9" width="26" height="22" rx="3" fill="#fff"/><path d="M7 12a3 3 0 0 1 3-3h20a3 3 0 0 1 3 3v3H7z" fill="#A9D6D0"/><path d="M12 20h9M12 25h14" stroke="#7FB5B0" stroke-width="2.4" stroke-linecap="round"/>',
  device: '<rect width="40" height="40" rx="10" fill="#C2573A"/><rect x="8" y="9" width="24" height="17" rx="2.500" fill="#fff"/><path d="M10.500 11.500h19v12h-19z" fill="#FF8D6B"/><path d="M10.500 23.500c4-5 7-5 10-1.500 2.500-3 5.500-3 9 .500v1z" fill="#1F4FD6"/><path d="M5.500 29h29l-2 3h-25z" fill="#F6D9CE"/>',
  server: '<rect width="40" height="40" rx="10" fill="#5B54C4"/><g fill="#fff"><rect x="9" y="8" width="22" height="7" rx="2"/><rect x="9" y="17" width="22" height="7" rx="2"/><rect x="9" y="26" width="22" height="7" rx="2"/></g><g fill="#5B54C4"><circle cx="13" cy="11.500" r="1.300"/><circle cx="13" cy="20.500" r="1.300"/><circle cx="13" cy="29.500" r="1.300"/><path d="M20 10.700h8v1.600h-8zM20 19.700h8v1.600h-8zM20 28.700h8v1.600h-8z"/></g>',
}
const BUILD = { client: 'frog build <b>--role client</b> <b>--platform web</b> <b>--variant prod</b>', device: 'frog build <b>--role device</b> <b>--platform macos</b> <b>--variant prod</b>', server: 'frog run <b>--role server</b> <b>--variant dev</b>', all: 'frog build <b>--role …</b> <b>--platform …</b> <b>--variant …</b>' }
const code = s => line(s, false)

export async function server(main, words, lang, calm) {
  const t = words.server, box = document.createElement('div'); box.className = 'web-server'; main.append(box)
  const [service, keep] = await Promise.all([read('service.flet'), read('keep.flet')])
  const blocks = keep.slice(keep.findIndex(l => /^client import/.test(l))).join('\n').split('\n\n').flatMap((b, i) => i ? [b.split('\n')] : b.split(/\n(?=server import|@role)/).map(l => l.split('\n')))
  box.innerHTML = `<section class="web-live" id="server"><div class="say"><h2>${t.title}</h2><p class="lead">${t.lead}</p></div>
<div class="relay"><figure class="side"><div class="half">${window_(words)}<iframe src="${APP}?lang=${lang}&two" title="${words.name}, ${t.app}" loading="lazy"></iframe></div><figcaption>${t.app}</figcaption></figure>
<div class="road"><p class="name">service.flet</p><ol>${STOPS.map((s, i) => `<li><p>${t.stops[i]}</p><code>${code(service.find(l => s.test(l)))}</code></li>`).join('')}</ol></div>
<figure class="side"><div class="half">${browser_(words)}<iframe src="${APP}?lang=${lang}&two" title="${words.name}, ${t.page}" loading="lazy"></iframe></div><figcaption>${t.page}</figcaption></figure>
<svg class="threads" aria-hidden="true"></svg><svg class="hand" viewBox="0 0 24 28" width="26" height="30" aria-hidden="true"><path d="M3 2v20l5.2-4.6 3.5 8 3.9-1.7-3.5-7.9H19z" fill="#fff" stroke="#07181D" stroke-width="1.6" stroke-linejoin="round"/></svg></div><p class="measured">${t.note}</p></section>
<section class="web-roles" id="roles"><div class="say"><h2>${t.roles}</h2><p class="lead">${t.rolesLead}</p>
<div class="programs" role="group" aria-label="${t.pick}">${Object.keys(ICON).map((k, i) => `<button type="button" data-v="${k}" aria-pressed="false"><svg viewBox="0 0 40 40" aria-hidden="true">${ICON[k]}</svg>${t.who[i]}</button>`).join('')}</div><p class="does">${t.does[0]}</p>
<p class="build"><code>${BUILD.all}</code></p><p class="how">${t.build}</p></div>
<div class="proof"><figure class="file"><figcaption>keep.flet</figcaption><pre><code>${code('...')}${blocks.map(b => `<span class="mine" data-of="${whose(b)}"><span>${b.map(code).join('')}</span></span>`).join('')}</code></pre></figure>
<div class="refuse"><p>${t.refuse}</p><code>${code('import tables.{table};')}</code><code class="says">error FLET4129: A file marked 'role server' cannot be used by role client. Check the entry and imports.</code></div></div></section>
<section class="web-rest" id="rest"><div class="say"><h2>${t.rest}</h2></div><ul>${t.lines.map(([l, says]) => `<li><code>${code(l)}</code><p>${says}</p></li>`).join('')}</ul><p class="ways"><a class="link" href="${document.documentElement.dataset.root ?? '../../'}docs/${lang}/server/index.html">${t.lessons}</a></p></section>`
  relay(box.querySelector('.web-live'), words, calm); roles(box.querySelector('.web-roles'), t.does, calm)
  const rest = box.querySelector('.web-rest'); if (calm) rest.classList.add('here'); else new IntersectionObserver((l, eye) => { if (l.some(e => e.isIntersecting)) { eye.disconnect(); rest.classList.add('here') } }, { threshold: .35 }).observe(rest)
}

// ---- two windows, one road. What is added in one goes through the server's lines, and comes out in the other
function relay(root, t, calm) {
  const stage = root.querySelector('.relay'), sides = [...stage.querySelectorAll('.side')], apps = sides.map(s => s.querySelector('iframe')), stops = [...stage.querySelectorAll('li')], road = stage.querySelector('.road'), svg = stage.querySelector('.threads'), hand = stage.querySelector('.hand')
  const add = lang => lang === 'fr' ? 'Ajouter' : 'Add', L = document.documentElement.lang, FAR = { fr: ['Plus loin', 'Moins loin'], en: ['Longer', 'Shorter'] }[L]
  const doc = i => apps[i].contentDocument, named = (i, w) => [...doc(i).querySelectorAll('button')].find(b => (b.ariaLabel || b.textContent) === w), rows = i => [...doc(i).querySelectorAll('li')]
  const ready = [false, false]; let seen = false, run = 0, own = 0, going = null
  const wait = (ms, my) => new Promise((ok, no) => setTimeout(() => my === run ? ok() : no('left'), ms))
  /** Where something is in the scene: an element of the page, or one of an app inside its frame. */
  const place = (e, i) => { const p = stage.getBoundingClientRect(), r = e.getBoundingClientRect(); if (i === undefined) return { x: r.left - p.left, y: r.top - p.top, w: r.width, h: r.height }; const o = apps[i].getBoundingClientRect(), k = o.width / apps[i].offsetWidth; return { x: o.left - p.left + r.left * k, y: o.top - p.top + r.top * k, w: r.width * k, h: r.height * k } }
  const bend = p => { let d = `M${p[0]}`; for (let i = 1; i < p.length; i++) { const [a, b, c] = [p[i - 1], p[i], p[i + 1]]; if (!c) { d += `L${b}`; break } const u = Math.hypot(b[0] - a[0], b[1] - a[1]), v = Math.hypot(c[0] - b[0], c[1] - b[1]), r = min(12, u / 2, v / 2), at = (o, n) => [b[0] + (o[0] - b[0]) * r / (n || 1), b[1] + (o[1] - b[1]) * r / (n || 1)]; d += `L${at(a, u)}Q${b} ${at(c, v)}` } return d }
  const wide = () => innerWidth > 1000
  /** One stretch of the thread, drawn in `ms`; `ring`: what it arrives at is circled. */
  const draw = (points, ms, ring) => { const g = document.createElementNS(NS, 'g'); g.innerHTML = `<path pathLength="1" d="${bend(points)}" style="animation-duration:${ms}ms"/>${ring ? `<rect rx="9" pathLength="1" x="${ring.x - 5}" y="${ring.y - 5}" width="${ring.w + 10}" height="${ring.h + 10}" style="animation-delay:${ms * .8}ms;animation-duration:380ms"/>` : ''}`; svg.append(g) }
  const wipe = () => { for (const g of [...svg.children]) { g.classList.add('gone'); setTimeout(() => g.remove(), 400) } stops.forEach(s => s.classList.remove('lit')) }
  /** From the button that was pressed to the first line (out of the page, under its window: its other buttons are on the way), down along the lines, and to the new row. On a phone all of it goes along the edge of the screen. */
  const enter = (i, ms) => { const b = place(named(i, add(L)), i), s = place(stops[0]), r = place(road), y = s.y + s.h / 2; if (!wide()) { const X = r.x + r.w, x = X + 9; return draw([[b.x + b.w, b.y + b.h / 2], [x, b.y + b.h / 2], [x, y], [X, y]], ms) } if (!i) { const gap = (b.x + b.w + r.x) / 2; return draw([[b.x + b.w, b.y + b.h / 2], [gap, b.y + b.h / 2], [gap, y], [r.x, y]], ms) } const h = place(sides[1].querySelector('.half')), x = r.x + r.w, gap = (h.x + x) / 2, under = h.y + h.h + 7; draw([[b.x + b.w / 2, b.y + b.h], [b.x + b.w / 2, under], [gap, under], [gap, y], [x, y]], ms) }
  const down = (i, k, ms) => { const a = place(stops[k - 1]), b = place(stops[k]), r = place(road), x = i || !wide() ? r.x + r.w : r.x; draw([[x, a.y + a.h / 2], [x, b.y + b.h / 2]], ms) }
  const leave = (i, ms) => { const e = rows(i).at(-1), b = place(e, i), s = place(stops.at(-1)), r = place(road), y = s.y + s.h / 2, Y = b.y + b.h / 2; if (!wide()) { const X = r.x + r.w, x = X + 9; return draw([[X, y], [x, y], [x, Y], [b.x + b.w + 5, Y]], ms, b) } const left = !i, x = left ? r.x : r.x + r.w, to = left ? b.x + b.w + 5 : b.x - 5, gap = left ? (apps[0].getBoundingClientRect().right - stage.getBoundingClientRect().left + x) / 2 : (place(sides[1]).x + x) / 2; draw([[x, y], [gap, y], [gap, Y], [to, Y]], ms, b) }
  const tell = go => apps[go.to].contentWindow.dispatchEvent(new (apps[go.to].contentWindow.UIEvent)('lily-change', { detail: go.tenths }))
  /** A run was added in window `i`. `my`: whose turn it is; one who presses does not wait as long as one who watches. */
  const pass = async (i, my, quick) => {
    if (going) { tell(going); going = null; wipe() }
    const km = rows(i).at(-1).querySelectorAll('span')[0].textContent, go = going = { to: 1 - i, tenths: round(parseFloat(km.replace(',', '.')) * 10) }; if (calm) { tell(go); going = null; return }
    const k = quick ? .42 : 1; enter(i, 560 * k); await wait(520 * k, my); stops[0].classList.add('lit')
    for (let n = 1; n < stops.length; n++) { await wait(1350 * k, my); down(i ? 1 : 0, n, 260 * k); await wait(230 * k, my); stops[n - 1].classList.remove('lit'); stops[n].classList.add('lit') }
    await wait(1150 * k, my); tell(go); going = null; await wait(60, my); leave(1 - i, 520 * k); await wait(2300, my); wipe()
  }
  const press = async (i, w, my, times = 1) => { const b = place(named(i, w), i), at = `translate(${b.x + b.w * .55}px,${b.y + b.h * .6}px)`; if (!hand.classList.contains('on')) { hand.style.transition = 'opacity .3s'; hand.style.transform = `translate(${b.x + b.w * .55 + 40}px,${b.y + b.h + 50}px)`; hand.getBoundingClientRect(); hand.style.transition = '' } hand.classList.add('on'); hand.style.transform = at; await wait(850, my); for (let n = 0; n < times; n++) { hand.classList.add('down'); await wait(120, my); named(i, w)?.click(); hand.classList.remove('down'); await wait(300, my) } }
  /** Both diaries as they are opened the first time. */
  const fresh = async my => { if (rows(0).length <= 3 && rows(1).length <= 3) return; for (const a of apps) a.classList.add('away'); await wait(240, my); for (const a of apps) a.contentWindow.location.reload(); await wait(160, my); while (![0, 1].every(i => doc(i)?.readyState === 'complete' && doc(i).querySelector('main'))) await wait(60, my); listen(); for (const a of apps) a.classList.remove('away'); await wait(300, my) }
  const play = async my => { for (;;) { await fresh(my); await wait(700, my); await press(0, FAR[0], my, 2); await press(0, add(L), my); hand.classList.remove('on'); await pass(0, my); await wait(500, my); await press(1, FAR[1], my, 1); await press(1, add(L), my); hand.classList.remove('on'); await pass(1, my); await wait(1800, my) } }
  const stop = () => { run++; for (const a of apps) a.classList.remove('away'); hand.classList.remove('on', 'down'); if (going) { tell(going); going = null } wipe() }
  const held = () => apps.some((a, i) => document.activeElement === a && doc(i)?.activeElement?.matches(':focus-visible'))
  const start = () => { if (calm || held() || !seen || !ready.every(Boolean) || document.hidden || performance.now() < own) return; const my = ++run; play(my).catch(e => { if (e !== 'left') console.error(e) }) }
  /** Someone's own hand is in an app: the one on the screen lets go, and what they add goes the same way. */
  const listened = new WeakSet, listen = () => [0, 1].forEach(i => { const d = doc(i); if (!d || listened.has(d)) return; listened.add(d); d.addEventListener('pointerdown', mine); d.addEventListener('keydown', mine); d.addEventListener('click', e => { if (!e.isTrusted) return; mine(); const n = rows(i).length; if (e.target.closest('button')?.textContent !== add(L)) return; queueMicrotask(() => setTimeout(() => { if (rows(i).length > rows(1 - i).length || rows(i).length > n) pass(i, run, true).catch(() => {}) }, 30)) }) })
  let later = 0; const mine = e => { if (performance.now() >= own || e?.target.closest?.('button')?.textContent === add(L)) stop(); own = performance.now() + 9000; clearTimeout(later); later = setTimeout(back, 9100) }, back = () => { if (held()) later = setTimeout(back, 4000); else start() }
  sides.forEach((s, i) => follow(s, t, () => { const again = ready[i]; ready[i] = true; listen(); if (!again && ready.every(Boolean)) start() }, 444))
  new IntersectionObserver(l => { const is = l.at(-1).isIntersecting; if (is === seen) return; seen = is; if (is) start(); else stop() }, { threshold: wide() ? .5 : .2 }).observe(stage)
  document.addEventListener('visibilitychange', () => document.hidden ? stop() : start()); let W = innerWidth; addEventListener('resize', () => { if (innerWidth !== W) { W = innerWidth; stop(); start() } })
}

// ---- one file, three programs: each keeps its own lines and those of all, the others fold away
function roles(root, does, calm) {
  const file = root.querySelector('.file pre'), parts = [...root.querySelectorAll('.mine')], buttons = [...root.querySelectorAll('.programs button')], build = root.querySelector('.build code'), says = root.querySelector('.does'); let timer = 0, chosen = false, at = -1
  const size = () => { root.classList.add('still'); file.style.minHeight = ''; const was = root.dataset.of; delete root.dataset.of; parts.forEach(p => p.classList.remove('out')); file.style.minHeight = file.offsetHeight + 'px'; if (was) show(was); void file.offsetHeight; root.classList.remove('still') }
  const show = of => { if (of) root.dataset.of = of; else delete root.dataset.of; parts.forEach(p => { const out = !!of && p.dataset.of !== 'all' && p.dataset.of !== of; p.classList.toggle('out', out); p.toggleAttribute('inert', out) }); buttons.forEach(b => b.setAttribute('aria-pressed', b.dataset.v === of)); build.innerHTML = BUILD[of || 'all']; says.textContent = does[['', 'client', 'device', 'server'].indexOf(of)] }
  buttons.forEach(b => b.addEventListener('click', () => { const first = !chosen; chosen = true; clearInterval(timer); show(!first && b.getAttribute('aria-pressed') === 'true' ? '' : b.dataset.v) }))
  document.fonts.ready.then(size); let W = innerWidth; addEventListener('resize', () => { if (innerWidth !== W) { W = innerWidth; size() } }); if (calm) return
  const ORDER = ['client', 'device', 'server', ''], next = () => { if (!root.querySelector('.programs:is(:hover,:focus-within)')) show(ORDER[at = (at + 1) % 4]) }
  new IntersectionObserver(l => { clearInterval(timer); if (l.at(-1).isIntersecting && !chosen) { timer = setInterval(next, 3400) } }, { threshold: .5 }).observe(root)
}
