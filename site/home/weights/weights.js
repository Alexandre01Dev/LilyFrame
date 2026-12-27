// The same page, weighed twice. Two windows float on the pond; under each one hangs what it weighs. The weights are solids:
// one can lift them, throw them, put one on the other or on a window, and the water answers. The heavy one is slow to come.
// Two ways to show it: still.js, a picture and a few things the browser moves, for every machine; live.js, the water that moves, for
// one that has proved it has the room (computer/perf/perf.js). The scene, the hands and the words are the same.
import { Scene, RATE } from './scene.js'
import { chat } from './app.js'
import { painter as still } from './still.js'
import { perf } from '../../computer/perf/perf.js'
import { flower } from '../flora.js'
const { min, max, sin, hypot, exp, round, PI } = Math

/** What was weighed, in MB: [all of it, the graphics in it when they were counted apart]. macOS: this very chat, 27 December 2026. Windows: a
 *  "Hello World!" page, 6 December 2026. `scale` is what the bottom of the pond stands for. An opponent without a figure is offered as coming. */
export const WEIGHED = {
  memory: { macos: { scale: 100, froglet: [28.6, 7.5], unbound: [33.6, 7.4], electron: [92.6, 6.9] }, windows: { scale: 200, quickjs: [41.5], electron: [157.1] } },
  disk: { macos: { scale: 400, froglet: [26.4], unbound: [76.6], electron: [300.6] }, windows: { scale: 400, quickjs: [33.7], electron: [375.1] } },
}
/** From left to right. `?ours=right` shows the other order, to compare the two. */
const LEFT = new URLSearchParams(location.search).get('ours') !== 'right', SIDES = LEFT ? ['ours', 'rival'] : ['rival', 'ours']
const OURS = ['froglet', 'unbound', 'quickjs'], RIVALS = ['electron', 'tauri', 'cef']
export const strings = {
  en: { title: 'The same page, weighed twice.', why: 'How compilation works', what: 'What is weighed', memory: 'In memory', disk: 'On disk', unit: 'MB', graphics: v => `${v} of it for graphics`, less: 'less', more: 'See the measurements', hold: (n, v) => `The weight of ${n}, ${v}. Enter picks it up or lets it go, the arrows move it.`,
    system: 'System', windows: 'Windows', macos: 'macOS', linux: 'Linux', draws: 'Drawn by', gpu: 'Graphics card', cpu: 'Processor',
    lead: 'A small chat, the same on both sides. Choose above each window what draws it.', side: { ours: 'LilyFrame', rival: LEFT ? 'Compared with' : 'Today' }, soon: 'coming soon', ours: 'Our side', rival: 'The other side',
    names: { froglet: ['LilyFrame', 'LilyFrame', 'Without JavaScript'], unbound: ['LilyFrame Unbound', 'LilyFrame Unbound', 'With JavaScript'], quickjs: ['LilyFrame', 'LilyFrame', 'With JavaScript'], electron: ['Electron', 'Electron', 'with Chromium'], tauri: ['Tauri', 'Tauri', 'system web view'], cef: ['CEF', 'CEF', 'with Chromium'] },
    notes: { memory: { macos: { froglet: 'This chat, written in Froglet: there is no JavaScript to run.', unbound: 'This chat in HTML and JavaScript: V8 runs it, LilyFrame draws it. <a href="../computer/page/?lang=en">See Unbound</a>.', all: 'Measured on 27\u00a0December\u00a02026 on an M1 Pro Mac with macOS\u00a027, window open, ten seconds at rest, five runs. Electron\u00a044, taken from an installed app.' }, windows: { all: 'Here a “Hello World!” page was weighed, not this chat. Measured on 6\u00a0December\u00a02026 on a PC with Windows 11, ten seconds at rest, windows hidden, one run on each side. It says nothing of a large application.' } }, disk: { macos: { all: 'The folder to ship for this chat, on a Mac, 27\u00a0December\u00a02026.' }, windows: { all: 'The folder to ship for a “Hello World!” page, on Windows, 6\u00a0December\u00a02026. An app that uses the system’s own web view can take less room than ours.' } } } },
  fr: { title: 'La même page, pesée deux fois.', why: 'Comment ça se compile', what: 'Ce qu’on pèse', memory: 'En mémoire', disk: 'Sur le disque', unit: 'Mo', graphics: v => `dont ${v} de graphismes`, less: 'de moins', more: 'Voir les mesures', hold: (n, v) => `Le poids ${n === 'Electron' ? 'd’' : 'de '}${n}, ${v}. Entrée le prend ou le lâche, les flèches le déplacent.`,
    system: 'Système', windows: 'Windows', macos: 'macOS', linux: 'Linux', draws: 'Dessiné par', gpu: 'Carte graphique', cpu: 'Processeur',
    lead: 'Un petit chat, le même des deux côtés. Choisissez au-dessus de chaque fenêtre ce qui la dessine.', side: { ours: 'LilyFrame', rival: LEFT ? 'Comparé à' : 'Aujourd’hui' }, soon: 'bientôt', ours: 'De notre côté', rival: 'En face',
    names: { froglet: ['LilyFrame', 'LilyFrame', 'Sans JavaScript'], unbound: ['LilyFrame Unbound', 'LilyFrame Unbound', 'Avec JavaScript'], quickjs: ['LilyFrame', 'LilyFrame', 'Avec JavaScript'], electron: ['Electron', 'Electron', 'avec Chromium'], tauri: ['Tauri', 'Tauri', 'vue web du système'], cef: ['CEF', 'CEF', 'avec Chromium'] },
    notes: { memory: { macos: { froglet: 'Ce chat, écrit en Froglet\u00a0: aucun JavaScript à faire tourner.', unbound: 'Ce chat en HTML et JavaScript\u00a0: V8 le fait tourner, LilyFrame le dessine. <a href="../computer/page/?lang=fr">Voir Unbound</a>.', all: 'Mesuré le 27\u00a0décembre\u00a02026 sur un Mac M1\u00a0Pro sous macOS\u00a027, fenêtre ouverte, dix secondes au repos, cinq essais. Electron\u00a044, repris d’une app installée.' }, windows: { all: 'Ici, c’est une page «\u00a0Hello World!\u00a0» qui est pesée, pas ce chat. Mesuré le 6\u00a0décembre\u00a02026 sur un PC sous Windows 11, dix secondes au repos, fenêtres masquées, un essai de chaque côté. Cela ne dit rien d’une grande application.' } }, disk: { macos: { all: 'Le dossier à livrer pour ce chat, sur Mac, 27\u00a0décembre\u00a02026.' }, windows: { all: 'Le dossier à livrer pour une page «\u00a0Hello World!\u00a0», sous Windows, 6\u00a0décembre\u00a02026. Une application qui utilise la vue web du système peut prendre moins de place que nous.' } } } },
}

/** `water`: 'calm' (a gradient and a few shafts) or 'lit' (the net of light, the stems and their leaves). */
export function weights(root, { lang = document.documentElement.lang, water: look = 'lit' } = {}) {
  const t = strings[lang] ?? strings.en, number = v => v.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' ' + t.unit, calm = matchMedia('(prefers-reduced-motion: reduce)').matches
  root.classList.add('weights'); root.innerHTML = `<div class="words"><h2>${t.title}</h2><p class="lead">${t.lead}</p><div class="choices"></div><p class="note"></p><div class="explain"><a class="more" href="../site/${lang}/guides/compilation.html">${t.why}</a><a href="../site/${lang}/measures.html">${t.more}</a></div></div>
  <div class="pool"><svg class="lotus" width="1" height="1" aria-hidden="true">${flower(66, 'wl')}</svg>${SIDES.map(k => `<div class="picker" data-side="${k}"><p id="weigh-${k}">${t.side[k]}</p><div class="choice" role="radiogroup" aria-labelledby="weigh-${k}"></div></div>`).join('')}<div class="small-chat"></div><div class="small-chat"></div>${[0, 1].map(() => `<p class="tag" aria-hidden="true"><b></b><span></span><small></small></p>`).join('')}<p class="less" aria-hidden="true"><b></b><span>${t.less}</span></p><svg class="link" aria-hidden="true"><path/><path/><path/><circle r="4"/><circle r="4"/></svg>${[0, 1].map((_, i) => `<button type="button" class="hold" data-i="${i}"></button>`).join('')}</div><p class="aloud" aria-live="polite"></p>`
  const $ = s => root.querySelector(s), $$ = s => [...root.querySelectorAll(s)], pool = $('.pool'), tags = $$('.tag'), holds = $$('.hold'), views = $$('.small-chat'), lotus = $('.lotus'), link = $('.link'), less = $('.less'), chosen = { what: 'memory', system: 'macos', ours: 'froglet', rival: 'electron' }
  const scene = new Scene({ calm }), { world, water, rafts, irons } = scene, p = { root, sides: SIDES, pool, scene, views, lotus, lang, t, look, over: -1 }; let W = 0, H = 0, small = false, y0 = 0, seen = false, shows = null, live = false; scene.flat = true; water.calm = 0

  // ---- what is weighed
const weighed = () => WEIGHED[chosen.what][chosen.system]
  const choices = () => { // the two sides, in one sentence; then what is weighed, and where
    const m = weighed(); if (!m[chosen.ours]) chosen.ours = OURS.find(k => m[k]); if (!m[chosen.rival]) chosen.rival = RIVALS.find(k => m[k])
    const row = (k, list, words, open = () => true) => list.map(x => { const on = chosen[k] === x; return `<button type="button" role="radio" data-k="${k}" data-v="${x}" aria-checked="${on}" tabindex="${on ? 0 : -1}"${open(x) ? '' : ` disabled title="${t.soon}"`}>${words(x)}</button>` }).join('')
    $('[data-side=ours] .choice').innerHTML = row('ours', OURS.filter(k => m[k]), k => t.names[k][2]); $('[data-side=rival] .choice').innerHTML = row('rival', RIVALS, k => t.names[k][0], k => !!m[k])
    $('.choices').innerHTML = [['what', Object.keys(WEIGHED)], ['system', Object.keys(WEIGHED[chosen.what])]].map(([k, v]) => `<div class="choice" role="radiogroup" aria-label="${t[k]}">${row(k, v, x => t[x])}</div>`).join('') }
  const choose = (k, v, focus) => { chosen[k] = v; choices(); if (focus) $(`[data-k=${k}][data-v=${v}]`)?.focus(); tell(); wake() }
  const tell = () => { const m = weighed(), sides = SIDES.map(k => chosen[k]), v = sides.map(k => m[k][0]), names = sides.map(k => t.names[k][1]), note = t.notes[chosen.what][chosen.system]; scene.weigh(v, m.scale); $('.note').innerHTML = [note[chosen.ours], note.all].filter(Boolean).join(' '); tags.forEach((e, i) => { const g = m[sides[i]][1]; e.children[1].textContent = names[i]; e.lastChild.textContent = g ? t.graphics(number(g)) : ''; e.long = 0 }); const gap = round(Math.abs(v[1] - v[0])) + '\u00a0' + t.unit; less.firstChild.textContent = gap; less.classList.toggle('back', v[0] > v[1]); $('.aloud').textContent = names.map((n, i) => `${n}, ${number(v[i])}`).join('. ') + `. ${names[v[0] > v[1] ? 1 : 0]}, ${gap} ${t.less}.`; holds.forEach((b, i) => b.setAttribute('aria-label', t.hold(names[i], number(v[i])))) }
  for (const box of [...$$('.picker'), $('.choices')]) {
  box.addEventListener('click', e => { const b = e.target.closest('button'); if (b && !b.disabled) choose(b.dataset.k, b.dataset.v) })
  box.addEventListener('keydown', e => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key], b = e.target.closest('button'); if (!d || !b) return; e.preventDefault(); const l = [...b.parentNode.children].filter(x => !x.disabled); const o = l[(l.indexOf(b) + d + l.length) % l.length]; choose(o.dataset.k, o.dataset.v, true) })
  }

  // ---- the place
  const place = () => {
    W = p.W = pool.clientWidth; H = p.H = pool.clientHeight; small = p.small = W < 861; y0 = p.y0 = small ? 220 : 322
    // Reserve room for the flower and leave both title bars reachable.
    const inset = min(.27, max(.22, .41 - 86 / W))
    const homes = small ? [inset, 1 - inset] : [.556, .857]
    $$('.picker').forEach((e, i) => { e.style.left = (W * homes[i]).toFixed(1) + 'px' }); scene.place({ W, H, y0, room: small ? .62 : 1, windows: views.map(v => [v.offsetWidth, v.offsetHeight]), homes, small, sides: small ? [-30, W + 30] : [W * .43, W], margin: small ? 40 : min(215, max(58, H - (innerHeight - 62) + 26)) }); shows?.place()
  }

  // ---- the string from a window to the other, and what hangs from it: how much less the lighter one weighs, the point on its side
  const tie = () => {
    const P = scene.line; if (!P) return; let d = `M${P[0][0].toFixed(1)} ${P[0][1].toFixed(1)}`; for (let j = 1; j < P.length - 1; j++) d += `Q${P[j][0].toFixed(1)} ${P[j][1].toFixed(1)} ${((P[j][0] + P[j + 1][0]) / 2).toFixed(1)} ${((P[j][1] + P[j + 1][1]) / 2).toFixed(1)}`; d += `L${P.at(-1)[0].toFixed(1)} ${P.at(-1)[1].toFixed(1)}`
    for (const e of link.querySelectorAll('path')) e.setAttribute('d', d); [P[0], P.at(-1)].forEach((q, i) => { const e = link.querySelectorAll('circle')[i]; e.setAttribute('cx', q[0].toFixed(1)); e.setAttribute('cy', q[1].toFixed(1)) })
    const m = P.length >> 1, a = Math.atan2(P[m + 2][1] - P[m - 2][1], P[m + 2][0] - P[m - 2][0]); less.style.transform = `translate(${P[m][0].toFixed(1)}px,${P[m][1].toFixed(1)}px) rotate(${(max(-.5, min(.5, a)) * .6).toFixed(3)}rad)`
  }

  // ---- the picture: the water, the ropes and the irons are the painter's; the numbers and what one can hold are elements, in both
  const draw = at_once => {
    shows?.draw(); tie()
    irons.forEach((w, i) => { const e = tags[i], s = w.size; const say = number(w.mb); if (e.firstChild.textContent !== say) e.firstChild.textContent = say; const wide = e.wide = e.wide && e.long === e.firstChild.textContent.length ? e.wide : (e.long = e.firstChild.textContent.length, e.offsetWidth), Y = w.y - (small ? 24 : 36), far = s * .56 + (small ? 10 : 20), free = X => X + wide < W - 8 && X > (small ? 8 : W * .43) && !rafts.some(r => X < r.box[2] + 6 && X + wide > r.box[0] - 6 && Y < r.box[3] - 6 && Y + 74 > r.box[1]), sides = [w.x + far, w.x - far - wide], side = sides[e.left = free(sides[e.left ?? 0]) ? e.left ?? 0 : free(sides[1 - (e.left ?? 0)]) ? 1 - (e.left ?? 0) : sides[0] + wide > W - 8 ? 1 : 0], k = e.at && !calm && !at_once ? .22 : 1; e.at = [(e.at?.[0] ?? side) + (side - (e.at?.[0] ?? side)) * k, (e.at?.[1] ?? Y) + (Y - (e.at?.[1] ?? Y)) * k]; e.style.transform = `translate(${e.at[0].toFixed(1)}px,${e.at[1].toFixed(1)}px)`; const z = max(s * 1.06, 48) / 100; holds[i].style.transform = `translate(${w.x.toFixed(1)}px,${w.y.toFixed(1)}px) rotate(${w.a.toFixed(3)}rad) scale(${z.toFixed(3)}) translate(-50px,-62px)` })
  }

  // ---- the hand
  const where = e => { const r = pool.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] }, reach = ([x, y]) => [max(small ? 0 : W * .43, min(W, x)), max(-150, min(H, y))]
  const grip = (el, s, e) => { if (e.button) return; const [x, y] = where(e); el.setPointerCapture(e.pointerId); e.preventDefault(); const inside = s.holds(x, y, 14); world.take(s, inside ? x : s.x, inside ? y : s.y); [world.hand.x, world.hand.y] = reach([x, y]); world.hand.id = e.pointerId; wake() }
  const follow = e => { if (world.hand?.id === e.pointerId) { [world.hand.x, world.hand.y] = reach(where(e)); wake() } }, free = e => { if (world.hand?.id === e.pointerId) { world.let(); wake() } }
  const listen = (el, s) => { el.addEventListener('pointerdown', e => grip(el, s(), e)); el.addEventListener('pointermove', follow); for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) el.addEventListener(n, free) }
  holds.forEach((b, i) => { listen(b, () => irons[i]); b.addEventListener('pointerenter', () => { p.over = i; wake() }); b.addEventListener('pointerleave', () => { if (p.over === i) p.over = -1; wake() })
    b.addEventListener('keydown', e => { const w = irons[i], mine = world.hand?.s === w, d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]; if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (mine) world.let(); else world.take(w, w.x, w.y) } else if (e.key === 'Escape' && mine) world.let(); else if (d) { e.preventDefault(); if (!mine) world.take(w, w.x, w.y); const h = world.hand; [h.x, h.y] = reach([h.x + d[0] * 34, h.y + d[1] * 34]) } else return; wake() }); b.addEventListener('blur', () => { if (world.hand?.s === irons[i] && world.hand.id === undefined) world.let() }) })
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
  choices(); tell(); place(); shows = still(p); if (calm) settle(); else { scene.live(.4); draw(true) }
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
