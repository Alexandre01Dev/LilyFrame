// The same page, weighed twice. Two windows float on the pond; under each one hangs what it weighs. The weights are solids:
// one can lift them, throw them, put one on the other or on a window, and the water answers. The heavy one is slow to come.
// Two ways to show it: still.js, a picture and a few things the browser moves, for every machine; live.js, the water that moves, for
// one that has proved it has the room (computer/perf/perf.js). The scene, the hands and the words are the same.
import { Scene, RATE } from './scene.js'
import { chat } from './app.js'
import { painter as still } from './still.js'
import { perf } from '../../computer/perf/perf.js'
import { flower } from '../flora.js'
import { LOGO } from '../../nav/logo.js'
const { min, max, sin, hypot, exp, round, PI } = Math

/** What was weighed, in MB: the memory, the graphics in it when they were counted apart, the folder to ship. macOS: this very chat, 28 December 2026, all in one series of five
 *  runs (scripts/bench/compare). Tauri with the three processes of WebKit that macOS starts for it (27.1 without them). CEF: the 127 of OBS, 2024. Windows: a
 *  "Hello World!" page, 6 December 2026. `scale` is what the bottom of the pond stands for. An opponent without a figure is offered as coming. */
export const WEIGHED = {
  macos: { scale: 150, froglet: { memory: 29.1, graphics: 7.5, disk: 18.4 }, unbound: { memory: 30.1, graphics: 7.5, disk: 67.5 }, electron: { memory: 94.4, graphics: 6.9, disk: 300.9 }, tauri: { memory: 60.7, graphics: 8.1, disk: 3.2 }, cef: { memory: 151.4, graphics: 7.4, disk: 271.9 } },
  windows: { scale: 150, quickjs: { memory: 41.5, disk: 33.7 }, electron: { memory: 157.1, disk: 375.1 } },
}
/** From left to right. `?ours=right` shows the other order, to compare the two. */
const LEFT = new URLSearchParams(location.search).get('ours') !== 'right', SIDES = LEFT ? ['ours', 'rival'] : ['rival', 'ours']
const OURS = ['froglet', 'unbound', 'quickjs'], RIVALS = ['electron', 'tauri', 'cef']
export const strings = {
  en: { title: 'A featherweight engine, made\u00a0to\u00a0measure.', same: 'The RAM of one page, weighed twice.', unit: 'MB', graphics: v => `${v}<i> of it</i> for graphics`, disk: v => `${v} on disk`, boxed: ['<i>, engine included</i>', '<i>, engine not included</i>'], less: 'less RAM', ram: v => `${v} of RAM`, more: 'See the measurements', hold: (n, v) => `The weight of ${n}, ${v}. Enter picks it up or lets it go, the arrows move it.`,
    system: 'System', unbound: 'See LilyFrame Unbound', windows: 'Windows', macos: 'macOS',
    lead: { electron: ['Electron ships the whole of Chromium.', 'LilyFrame draws with its <b data-strong>own engine</b>.'], tauri: ['Tauri borrows the web engine of each system.', 'Ours is the <b data-strong=leaf>same everywhere</b>.'], cef: ['CEF ships the whole of Chromium.', 'LilyFrame draws with its <b data-strong>own engine</b>.'] }, side: { ours: 'LilyFrame', rival: LEFT ? 'Compared with' : 'Today' }, soon: 'coming soon', soonAll: l => `${l.join(' and ')}: coming soon.`,
    names: { froglet: ['LilyFrame', 'Fully compiled'], unbound: ['LilyFrame Unbound', 'With Unbound'], quickjs: ['LilyFrame', 'With QuickJS'], electron: ['Electron', 'Electron'], tauri: ['Tauri', 'Tauri'], cef: ['CEF 127', 'CEF'] },
    notes: { macos: { cef: 'CEF\u00a0127, from 2024, the one of OBS.', electron: 'Electron\u00a044, taken from an installed app.', tauri: 'Tauri\u00a02.12 draws with WebView2 on Windows, WebKit elsewhere: a page can change from one to the other.', all: 'The weight is the RAM that the app and its processes take. 28\u00a0December\u00a02026, M1\u00a0Pro Mac, macOS\u00a027, at rest, five runs.' }, windows: { all: 'The same “Hello World!” page on both sides. 6\u00a0December\u00a02026, Windows\u00a011, windows hidden, one run.' } } },
  fr: { title: 'Un moteur poids\u00a0plume fait\u00a0sur\u00a0mesure.', same: 'La RAM d’une même page, pesée deux fois.', unit: 'Mo', graphics: v => `<i>dont </i>${v} de graphismes`, disk: v => `${v} sur le disque`, boxed: ['<i>, moteur compris</i>', '<i>, moteur non compris</i>'], less: 'de RAM en moins', ram: v => `${v} de RAM`, more: 'Voir les mesures', hold: (n, v) => `Le poids ${n === 'Electron' ? 'd’' : 'de '}${n}, ${v}. Entrée le prend ou le lâche, les flèches le déplacent.`,
    system: 'Système', unbound: 'Voir LilyFrame Unbound', windows: 'Windows', macos: 'macOS',
    lead: { electron: ['Electron embarque Chromium en entier.', 'LilyFrame dessine avec son <b data-strong>propre moteur</b>.'], tauri: ['Tauri emprunte le moteur web de chaque système.', 'Le nôtre est le <b data-strong=leaf>même partout</b>.'], cef: ['CEF embarque Chromium en entier.', 'LilyFrame dessine avec son <b data-strong>propre moteur</b>.'] }, side: { ours: 'LilyFrame', rival: LEFT ? 'Comparé à' : 'Aujourd’hui' }, soon: 'bientôt', soonAll: l => `${l.join(' et ')}\u00a0: bientôt.`,
    names: { froglet: ['LilyFrame', 'Tout compilé'], unbound: ['LilyFrame Unbound', 'Avec Unbound'], quickjs: ['LilyFrame', 'Avec QuickJS'], electron: ['Electron', 'Electron'], tauri: ['Tauri', 'Tauri'], cef: ['CEF 127', 'CEF'] },
    notes: { macos: { cef: 'CEF\u00a0127, de 2024, celui d’OBS.', electron: 'Electron\u00a044, repris d’une app installée.', tauri: 'Tauri\u00a02.12 dessine avec WebView2 sous Windows et WebKit ailleurs\u00a0: une page peut changer de l’un à l’autre.', all: 'Le poids, c’est la mémoire vive (RAM) que prennent l’app et ses processus. 28\u00a0décembre\u00a02026, Mac M1\u00a0Pro, macOS\u00a027, au repos, cinq essais.' }, windows: { all: 'La même page «\u00a0Hello World!\u00a0» des deux côtés. 6\u00a0décembre\u00a02026, Windows\u00a011, fenêtres masquées, un essai.' } } },
}

/** `water`: 'calm' (a gradient and a few shafts) or 'lit' (the net of light, the stems and their leaves). */
export function weights(root, { lang = document.documentElement.lang, water: look = 'lit' } = {}) {
  const t = strings[lang] ?? strings.en, number = v => v.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' ' + t.unit, calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  root.classList.add('weights'); root.innerHTML = `<div class="words"><h2>${t.title}</h2><p class="lead"></p><div class="choices"></div><p class="note"></p><p class="explain"><a href="../compare/?lang=${lang}">${t.more}</a></p></div>
  ${SIDES.map(k => `<div class="picker" data-side="${k}"><p id="weigh-${k}">${k === 'ours' ? LOGO : ''}${t.side[k]}</p><div class="choice" role="radiogroup" aria-labelledby="weigh-${k}"></div></div>`).join('')}<div class="pool"><svg class="lotus" width="1" height="1" aria-hidden="true">${flower(66, 'wl')}</svg><div class="small-chat"></div><div class="small-chat"></div>${SIDES.map(k => `<p class="tag" data-side="${k}" aria-hidden="true"><b></b><span></span><small></small><small></small><small class="thin"></small></p>`).join('')}<p class="less" aria-hidden="true"><b></b><span>${t.less.replace('RAM', '<i>RAM</i>')}</span></p><svg class="link" aria-hidden="true"><path/><path/><path/><circle r="4"/><circle r="4"/></svg>${[0, 1].map((_, i) => `<button type="button" class="hold" data-i="${i}"></button>`).join('')}</div><p class="aloud" aria-live="polite"></p>`
  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)], pool = $('.pool'), tags = $$('.tag'), holds = $$('.hold'), views = $$('.small-chat'), lotus = $('.lotus'), link = $('.link'), less = $('.less'), chosen = { system: 'macos', ours: 'froglet', rival: 'electron' }
  const scene = new Scene({ calm }), { world, water, rafts, irons } = scene, p = { root, sides: SIDES, pool, scene, views, lotus, lang, t, look, over: -1 }; let W = 0, H = 0, small = false, y0 = 0, seen = false, shows = null, live = false; scene.flat = true; water.calm = 0

  // ---- what is weighed
  const weighed = () => WEIGHED[chosen.system]
  const choices = () => { // who draws on each side; then the system
    const m = weighed(); if (!m[chosen.ours]) chosen.ours = OURS.find(k => m[k]); if (!m[chosen.rival]) chosen.rival = RIVALS.find(k => m[k])
    const row = (k, list, words, open = () => true) => list.map(x => { const on = chosen[k] === x; return `<button type="button" role="radio" data-k="${k}" data-v="${x}" aria-checked="${on}" tabindex="${on ? 0 : -1}"${open(x) ? '' : ` disabled title="${t.soon}"`}>${words(x)}</button>` }).join('')
    $('[data-side=ours] .choice').innerHTML = row('ours', ['froglet', m.unbound ? 'unbound' : 'quickjs'], k => t.names[k][1], k => !!m[k]); $('[data-side=rival] .choice').innerHTML = row('rival', RIVALS, k => t.names[k][1], k => !!m[k])
    $('.choices').innerHTML = `<div class="choice" role="radiogroup" aria-label="${t.system}">${row('system', Object.keys(WEIGHED), x => t[x])}</div>${chosen.ours === 'unbound' ? `<a href="../computer/page/?lang=${lang}">${t.unbound}</a>` : ''}` }
  // One click, one movement: on the side that changes the number goes, the weight winds up behind its window, and the new one comes down.
  let turned = 0; const sides = () => SIDES.map(k => chosen[k]), hung = [null, null]
  const choose = (k, v, focus) => { if (chosen[k] === v && !focus) return; chosen[k] = v; choices(); if (focus) $(`[data-k=${k}][data-v=${v}]`)?.focus(); tell()
    const now = sides(), moves = now.map((n, i) => hung[i] !== chosen.system + n); moves.forEach((m, i) => { if (m) scene.away[i] = true }); clearTimeout(turned); show(); wake()
    turned = setTimeout(() => { hang(); scene.away.fill(false); if (calm) settle(); else { draw(); wake() } }, calm ? 160 : 320) }
  /** What is said in words, at once. */
  const tell = () => { const m = weighed(), now = sides(), v = now.map(k => m[k].memory), names = now.map(k => t.names[k][0]), note = t.notes[chosen.system], gap = Math.floor(Math.abs(v[1] - v[0]) + 1e-6) + '\u00a0' + t.unit
    $('.lead').innerHTML = [t.same, ...t.lead[chosen.rival]].map(l => `<span>${l}</span>`).join(' '); $('.note').innerHTML = [note.all, note[chosen.rival], RIVALS.some(k => !m[k]) && t.soonAll(RIVALS.filter(k => !m[k]).map(k => t.names[k][1]))].filter(Boolean).join(' '); $('.aloud').textContent = names.map((n, i) => `${n}, ${t.ram(number(v[i]))}`).join('. ') + `. ${names[v[0] > v[1] ? 1 : 0]}, ${gap} ${t.less}.`; holds.forEach((b, i) => b.setAttribute('aria-label', t.hold(names[i], t.ram(number(v[i]))))) }
  /** What hangs in the pond, and what is written beside it. */
  const hang = () => { const m = weighed(), now = sides(), v = now.map(k => m[k].memory), gap = Math.floor(Math.abs(v[1] - v[0]) + 1e-6) + '\u00a0' + t.unit, light = v[0] > v[1] ? 1 : 0; now.forEach((k, i) => { hung[i] = chosen.system + k }); scene.weigh(v, m.scale); root.dataset.system = chosen.system; less.firstChild.textContent = gap; less.classList.toggle('back', light === 1)
    const [a, b] = SIDES.indexOf('ours') ? [m[now[1]], m[now[0]]] : [m[now[0]], m[now[1]]], answered = chosen.rival === 'tauri', speaks = k => a[k] && b[k] && (a[k] <= b[k] || k === 'disk' && answered) // ours, theirs; the note answers for Tauri's disk
    tags.forEach((e, i) => { const w = m[now[i]], [, name, graphics, disk, thin] = e.children; name.innerHTML = (SIDES[i] === 'ours' ? LOGO : '') + t.names[now[i]][0]; graphics.innerHTML = speaks('graphics') ? t.graphics(number(w.graphics)) : ''; disk.innerHTML = speaks('disk') ? t.disk(number(w.disk)) + (answered ? t.boxed[+(SIDES[i] === 'rival')] : '') : ''; thin.innerHTML = i === light ? `${gap} ${t.less.replace('RAM', '<i class="ram">RAM</i>')}` : ''; e.long = 0 }) }
  const show = () => { const told = [0, 1].map(i => scene.told(i)); tags.forEach((e, i) => e.classList.toggle('away', !told[i])); less.classList.toggle('away', !told[0] || !told[1]) }
  for (const box of [...$$('.picker'), $('.choices')]) {
  box.addEventListener('click', e => { const b = e.target.closest('button'); if (b && !b.disabled) choose(b.dataset.k, b.dataset.v) })
  box.addEventListener('keydown', e => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], b = e.target.closest('button'); if (!d || !b) return; e.preventDefault(); const l = [...b.parentNode.children].filter(x => !x.disabled); const o = l[(l.indexOf(b) + d + l.length) % l.length]; choose(o.dataset.k, o.dataset.v, true) })
  }

  // ---- the place
  const place = () => {
    W = p.W = pool.clientWidth; H = p.H = pool.clientHeight; small = p.small = W < 861; y0 = p.y0 = small ? 190 : min(322, H - 346); root.style.setProperty('--line', y0 + 'px')
    const homes = small ? [.235, .78] : [.541, .857]
    $$('.picker').forEach((e, i) => { e.style.left = small ? '' : (W * homes[i]).toFixed(1) + 'px' }); scene.place({ W, H, y0, room: small ? .62 : 1, windows: views.map(v => [v.offsetWidth, v.offsetHeight]), homes, small, sides: small ? [-30, W + 30] : [W * .42, W], top: small ? 8 : 100, margin: small ? 38 : min(180, max(36, H - y0 - 322)) }); shows?.place()
  }

  // ---- the string from a window to the other, and what hangs from it: how much less the lighter one weighs, the point on its side
  const tie = () => {
    const P = scene.line; if (!P) return; let d = `M${P[0][0].toFixed(1)} ${P[0][1].toFixed(1)}`; for (let j = 1; j < P.length - 1; j++) d += `Q${P[j][0].toFixed(1)} ${P[j][1].toFixed(1)} ${((P[j][0] + P[j + 1][0]) / 2).toFixed(1)} ${((P[j][1] + P[j + 1][1]) / 2).toFixed(1)}`; d += `L${P.at(-1)[0].toFixed(1)} ${P.at(-1)[1].toFixed(1)}`
    for (const e of link.querySelectorAll('path')) e.setAttribute('d', d); [P[0], P.at(-1)].forEach((q, i) => { const e = link.querySelectorAll('circle')[i]; e.setAttribute('cx', q[0].toFixed(1)); e.setAttribute('cy', q[1].toFixed(1)) })
    const m = P.length >> 1, a = Math.atan2(P[m + 2][1] - P[m - 2][1], P[m + 2][0] - P[m - 2][0]); less.style.transform = `translate(${P[m][0].toFixed(1)}px,${P[m][1].toFixed(1)}px) rotate(${max(-.087, min(.087, a * .6)).toFixed(3)}rad)`
  }

  // ---- the picture: the water, the ropes and the irons are the painter's; the numbers and what one can hold are elements, in both
  const draw = at_once => {
    shows?.draw(); tie(); show()
    // where each number stands: beside its weight, on the side that has the room; the lower one makes way when the two weights are close
    const to = irons.map((w, i) => {
      const e = tags[i], say = number(w.mb); if (e.firstChild.textContent !== say) e.firstChild.textContent = say
      if (!e.wide || e.long !== say.length) { e.long = say.length; e.wide = e.offsetWidth; e.tall = e.offsetHeight }
      const wide = e.wide, Y = w.y - (small ? 24 : 36), far = w.size * .56 + (small ? 10 : 20), sides = [w.x + far, w.x - far - wide], was = e.left ?? 0
      const free = X => X + wide < W - 8 && X > (small ? 8 : W * .42) && !rafts.some(r => X < r.box[2] + 6 && X + wide > r.box[0] - 6 && Y < r.box[3] - 6 && Y + 74 > r.box[1])
      e.left = free(sides[was]) ? was : free(sides[1 - was]) ? 1 - was : sides[0] + wide > W - 8 ? 1 : 0
      return [sides[e.left], Y]
    }), low = to[1][1] >= to[0][1] ? 1 : 0, [x0, y0_] = to[1 - low], [x1] = to[low]
    if (x1 < x0 + tags[1 - low].wide + 12 && x0 < x1 + tags[low].wide + 12) to[low][1] = max(to[low][1], y0_ + tags[1 - low].tall + 14)
    irons.forEach((w, i) => { const e = tags[i], k = e.at && !calm && !at_once ? .22 : 1, was = e.at ?? to[i]; e.at = was.map((v, j) => v + (to[i][j] - v) * k); e.style.transform = `translate(${e.at[0].toFixed(1)}px,${e.at[1].toFixed(1)}px)`
      const z = max(w.size * 1.06, 48) / 100; holds[i].style.transform = `translate(${w.x.toFixed(1)}px,${w.y.toFixed(1)}px) rotate(${w.a.toFixed(3)}rad) scale(${z.toFixed(3)}) translate(-50px,-62px)` })
  }

  // ---- the hand
  const where = e => { const r = pool.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] }, reach = ([x, y]) => [max(small ? 0 : W * .42, min(W, x)), max(world.top + (world.hand?.above ?? 0), min(H, y))]
  const grip = (el, s, e) => { if (e.button) return; const [x, y] = where(e); el.setPointerCapture(e.pointerId); e.preventDefault(); const inside = s.holds(x, y, 14); world.take(s, inside ? x : s.x, inside ? y : s.y).above = (inside ? y : s.y) - s.box[1] + (s.over ?? 0); root.classList.add('holding'); [world.hand.x, world.hand.y] = reach([x, y]); world.hand.id = e.pointerId; wake() }
  const follow = e => { if (world.hand?.id === e.pointerId) { [world.hand.x, world.hand.y] = reach(where(e)); wake() } }, free = e => { if (world.hand?.id === e.pointerId) { world.let(); root.classList.remove('holding'); wake() } }
  const listen = (el, s) => { el.addEventListener('pointerdown', e => grip(el, s(), e)); el.addEventListener('pointermove', follow); for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) el.addEventListener(n, free) }
  holds.forEach((b, i) => { listen(b, () => irons[i]); b.addEventListener('pointerenter', () => { p.over = i; wake() }); b.addEventListener('pointerleave', () => { if (p.over === i) p.over = -1; wake() })
    b.addEventListener('keydown', e => { const w = irons[i], mine = world.hand?.s === w, d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]; if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (mine) world.let(); else world.take(w, w.x, w.y) } else if (e.key === 'Escape' && mine) world.let(); else if (d) { e.preventDefault(); if (!mine) world.take(w, w.x, w.y).above = w.y - w.box[1] + w.over; const h = world.hand; [h.x, h.y] = reach([h.x + d[0] * 34, h.y + d[1] * 34]) } else return; wake() }); b.addEventListener('blur', () => { if (world.hand?.s === irons[i] && world.hand.id === undefined) world.let() }) })
  views.forEach((v, i) => v.addEventListener('pointerdown', e => { const bar = e.target.closest('.bar'); if (bar) grip(bar, rafts[i], e) })); for (const v of views) { v.addEventListener('pointermove', follow); for (const n of ['pointerup', 'pointercancel']) v.addEventListener(n, free) }

  // ---- the loop. Still: it runs while something moves, and stops by itself. Moving: the page's own loop calls it (perf.js)
  let last = 0, rest = 0, frame = 0, quiet = 0; const talk = chat(views, lang, { calm })
  const pass = dt => { rest += dt; let n = 0; while (rest >= 1 / RATE && n++ < 14) { scene.step(1 / RATE); rest -= 1 / RATE } if (n >= 14) rest = 0; if (live) scene.hang(1 / 60); scene.sway(1 / 60); draw() }
  const turn = now => { frame = 0; if (live || !seen) return; const dt = min(.05, (now - last) / 1000 || 0); last = now; pass(dt); quiet = scene.quiet(dt) ? quiet + dt : 0; if (quiet < .4) frame = requestAnimationFrame(turn); else shows.moving?.(false) }
  const wake = () => { quiet = 0; if (live) stage?.ask(); else if (seen && !frame && !document.hidden) { shows.moving?.(true); last = performance.now(); frame = requestAnimationFrame(turn) } }
  /** With less movement asked for: where things end, at once. */
  const settle = () => { scene.rest(); place(); for (let i = 0; i < 240; i++) scene.sway(1 / 60); draw(true) }
  /** Changes the look of the water. */
  const wear = v => { p.look = v; shows.wear(v); draw(); wake() }
  choices(); tell(); hang(); place(); shows = still(p); if (calm) settle(); else { scene.live(.4); draw(true) }
  document.fonts?.ready.then(() => { for (const e of tags) e.wide = 0; draw(true) })
  new ResizeObserver(() => { if (pool.clientWidth !== W || pool.clientHeight !== H) { place(); if (calm) settle(); else { draw(true); wake() } } }).observe(pool)

  // ---- who runs, and when
  let touched = 0, clock = 0; const speak = () => { const on = seen && !document.hidden && !calm && perf.level !== 'still' && performance.now() - touched < 30000; talk[on ? 'resume' : 'pause'](); clearTimeout(clock); if (on) clock = setTimeout(speak, 5000) } // the friends talk while somebody is there
  for (const n of ['pointermove', 'pointerdown', 'keydown']) root.addEventListener(n, () => { const slept = performance.now() - touched > 29000; touched = performance.now(); if (slept) speak() }, { passive: true })
  new IntersectionObserver(l => { const e = l.at(-1), was = seen; seen = e.isIntersecting; if (e.intersectionRatio > .28 || e.intersectionRect.height > innerHeight * .55) { if (!scene.came) { scene.came = true; wake() } } if (seen !== was) { touched = performance.now(); speak(); if (seen) wake() } }, { threshold: [0, .1, .2, .3, .5] }).observe(pool)
  document.addEventListener('visibilitychange', () => { speak(); if (!document.hidden && seen) wake() })
  const change = next => { const was = shows; shows = next; was?.free(); draw(true) }
  const stage = calm ? null : perf.scene(pool, {
    from: 'light', keepMotion: true,
    async load() { const { painter } = await import('./live.js'), next = await painter(p, perf); live = true; scene.flat = false; change(next) },
    draw(h) { water.calm = min(1, water.calm + h * .5); pass(h); return world.hand ? true : 'idle' },
    free() { if (!live) return; live = false; scene.flat = true; water.calm = 0; water.u.fill(0); water.v.fill(0); water.drops = []; water.bubbles = []; change(still(p)); wake() },
  }); perf.on(() => { speak(); if (live && perf.level !== 'still') shows.dots() })
  /** For the tests: `advance(2)` lives two seconds at once. */
  return { scene, choose, wear, pause: () => stage?.hold(), resume: () => stage?.release(), get shows() { return shows }, advance(s) { scene.live(s); draw(true) } }
}
