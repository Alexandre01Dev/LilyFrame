// memory.js: "Where does the memory go?": the lit window of a chat on a lily pad, and in front of it four blocks of glass as high as the memory they take.
// The album opens and closes three times and leaves something behind each time; then the visitor repairs the leak. Scalpel's own window is under it, in a fold.
//   memory(emptySection, { lang }) → { pause(), resume() }
import { strings } from './words.js'
import { blocks } from './blocks.js'
import { stage, calm } from '../night/stage.js'
import { memory as set } from './set.js'

const SIZE = [34, 58, 11, 74], LEAK = 8, UNIT = .205, INKS = ['#86C440', '#35C2AE', '#FFC94D', '#F76FA6'], line = v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4, rgb = hex => [1, 3, 5].map(i => line(parseInt(hex.slice(i, i + 2), 16) / 255))
const { min, max, abs, exp } = Math, wait = ms => new Promise(r => setTimeout(r, ms))
const sheet = name => { const href = new URL(name, import.meta.url).href; if (![...document.styleSheets].some(s => s.href === href)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href })) }

export function memory(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en; sheet('memory.css'); sheet('../night/night.css'); root.classList.add('memory')
  root.innerHTML = `<div class="memory-place"><div class="memory-view"><div class="memory-scene" role="img" aria-label="${t.picture}"></div><dl class="memory-names">${t.parts.map((name, i) => `<div style="--ink:${INKS[i]}"><dt>${name}</dt><dd></dd></div>`).join('')}</dl></div>
<div class="memory-words"><h2>${t.title}</h2><p class="memory-lead">${t.lead}</p>
<p class="memory-all"></p><p class="memory-said" role="status">${t.said.start}</p>
<div class="memory-do"><button type="button" class="night-first">${t.open}</button><button type="button" class="night-other">${t.mend}</button></div><p class="memory-code" hidden><code>${t.code.replace(/('[^']*')/, '<i>$1</i>')}</code></p><p class="memory-note">${t.invented}</p></div></div>
<details class="memory-more"><summary>${t.more}</summary><p>${t.tool}</p><div class="memory-tool"></div></details>`
  const $ = s => root.querySelector(s), box = $('.memory-scene'), [turn, mend] = root.querySelectorAll('.memory-do button'), names = [...root.querySelectorAll('.memory-names>div')], figures = names.map(one => one.querySelector('dd')), all = $('.memory-all'), said = $('.memory-said'), code = $('.memory-code')
  const now = SIZE.map((v, i) => i === 3 ? 0 : v), speed = [0, 0, 0, 0]
  let open = false, times = 0, kept = 0, mended = false, mark = 0, album = 0, laid = -1, n = null, touched = false, played = false, playing = 0, dirty = true, app = null

  const want = () => [SIZE[0] + kept, SIZE[1], SIZE[2], open ? SIZE[3] : 0], sum = () => want().reduce((a, b) => a + b)
  function tell(text) {
    const w = want(); figures.forEach((one, i) => { one.textContent = `${w[i]}\u00a0${t.unit}` }); names[3].classList.toggle('none', !open); all.textContent = t.all(sum()); if (text) said.textContent = text
    turn.textContent = open ? t.close : t.open; mend.hidden = !(times > 0 && !open); mend.textContent = mended ? t.again : t.mend; turn.hidden = kept >= 3 * LEAK && !open; mend.className = kept ? 'night-first' : 'night-other'; turn.className = kept && !mend.hidden ? 'night-other' : 'night-first'; code.hidden = !mended; dirty = true; scene.picture(); scene.wake()
  }
  function show(yes) {
    if (open === yes) return; open = yes; if (yes) return tell(t.said.open)
    times++; if (!mended) kept += LEAK; tell(mended ? t.said.clean : times >= 3 ? t.said.leak : t.said.left(SIZE[0] + kept, SIZE[0]))
  }
  function repair() { if (mended) { mended = false; times = kept = 0; return tell(t.said.start) } mended = true; kept = 0; tell(t.said.mended) }

  const scene = stage(box, set, {
    sharp: true,
    focus: { wide: [.72, .6], tall: [.5, .3] }, options: async (name, view, dots) => { app ??= (await import('./chat.js')).chat(t, lang); await app.ready; return { live: { code: blocks(dots >= 1.65) }, levels: [1280, 768] } }, picture: name => `${name}-${lang}-${Math.min(3, kept / LEAK)}${open ? 'o' : ''}.webp`, narrow: '(max-width: 899px)',
    made(night) { n = night; laid = -1; dirty = true; want().forEach((v, i) => { now[i] = v; speed[i] = 0 }) },
    step(past) {
      const goal = want(), quiet = calm.matches; let lively = false
      now.forEach((v, i) => { if (quiet) { now[i] = goal[i]; return } speed[i] += ((goal[i] - v) * 62 - speed[i] * 11.5) * past; now[i] = max(0, v + speed[i] * past); if (abs(goal[i] - now[i]) + abs(speed[i]) > .04) lively = true; else { now[i] = goal[i]; speed[i] = 0 } })
      const to = open ? 1 : 0; album += quiet ? to - album : (to - album) * (1 - exp(-past * 9)); if (abs(to - album) > .004) lively = true; else album = to; const line = kept || mended ? 1 : 0; mark += (line - mark) * (quiet ? 1 : 1 - exp(-past * 5)); if (abs(line - mark) > .01) lively = true
      if (album !== laid || dirty) { laid = album; dirty = false; app.paint(album); n.picture(app.canvas) }
      const b = scene.view.blocks; return { lively, mist: .22, bloom: .34, key: 11, ends: scene.name === 'wide' ? [140, 120] : [30, 120], round: .4, more: { BLK: b.x.flatMap((x, i) => [x, b.z, b.half, now[i] * UNIT]), INK: INKS.flatMap(rgb), LEAK: [1.15 + (now[0] > SIZE[0] + .3 ? SIZE[0] : 200) * UNIT, mark * .8], LEAF: scene.view.leaves.flat() } }
    },
  })
  /** The names stand at the foot of the blocks. */
  scene.sized = () => { const b = scene.view.blocks; if (b) names.forEach((one, i) => { const [x, y] = scene.at([b.x[i], 1.1, b.z + b.half]); one.style.transform = `translate(${x.toFixed(1)}px,${(y + 14).toFixed(1)}px)` }) }

  /** Once, by itself: three times open and closed. Any press of the visitor takes the place of it. */
  async function play() {
    if (played || touched) return; const mine = ++playing; await wait(900); for (let i = 0; i < 3; i++) for (const yes of [true, false]) { while (!scene.awake && mine === playing) await wait(200); if (mine !== playing || touched) return; played = true; show(yes); await wait(yes ? 1700 : 2100) }
  }
  turn.addEventListener('click', () => { touched = true; show(!open) }); mend.addEventListener('click', () => { touched = true; repair(); if (mend.hidden) turn.focus({ preventScroll: true }) })
  if (calm.matches) { times = 3; kept = 3 * LEAK; now[0] = SIZE[0] + kept; tell(t.said.leak) } else tell()

  // ---- Scalpel's own window, only when one asks for it
  const more = $('.memory-more'); let tool = null
  more.addEventListener('toggle', async () => { if (more.open) { tool ||= Promise.all([import('../../scalpel/scalpel.js'), new Promise(r => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL('../../scalpel/scalpel.css', import.meta.url).href, onload: r, onerror: r })))]).then(([m]) => m.scalpel($('.memory-tool'), { lang })).catch(() => null) } const one = await tool; more.open ? one?.resume?.() : one?.pause?.() })
  return { pause() { scene.pause(); if (more.open) tool?.then(one => one?.pause?.()) }, resume() { scene.resume(); if (!calm.matches) play(); if (more.open) tool?.then(one => one?.resume?.()) }, scene, show, repair, get total() { return sum() },
    /** (for ../night/source/stills.mjs) */
    put(k, yes) { touched = true; kept = k * LEAK; times = k; open = yes; tell(k === 3 ? t.said.leak : t.said.start); want().forEach((v, i) => { now[i] = v; speed[i] = 0 }) } }
}
