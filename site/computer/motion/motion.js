// motion.js: "Animate in code, export a video": an open-air cinema on the pond. The film (film/) plays on the cloth and lights everything around it.
// "Export the film" makes a real MP4 in the visitor's browser; its 150 pictures light up in ten strips as they are encoded, and the strips go into the cassette.
//   motion(emptySection, { lang }) → { pause(), resume() }
import { strings } from './words.js'
import { scores, COUNT, RATE, REST } from './film/score.js'
import { able, exporting } from './export.js'
import { strips, programs, ROWS, COLS } from './strips.js'
import { lines } from './lines.js'
import { stage, calm } from '../night/stage.js'
import { perf } from '../perf/perf.js'
import { axes } from '../night/sums.js'
import { cinema } from '../night/sets.js'

const CELL = [128, 72], { min, max, floor, sin } = Math, put = (o, a, k) => o.map((v, i) => v + a[i] * k)
const sheet = name => { const href = new URL(name, import.meta.url).href; if (![...document.styleSheets].some(s => s.href === href)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href })) }

export function motion(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en; sheet('motion.css'); sheet('../night/night.css'); root.classList.add('motion')
  root.innerHTML = `<div class="motion-words"><h2>${t.title} <span class="version-badge">${t.soon}</span></h2><p class="motion-lead">${t.lead}</p>
<div class="motion-do"><button type="button" class="night-first">${t.export}</button><a class="night-first" hidden></a><button type="button" class="night-other" hidden>${t.again}</button></div><p class="motion-state" role="status">${t.here}</p><p class="motion-count" aria-hidden="true" hidden></p></div>
<div class="motion-scene" role="img" aria-label="${t.picture}"></div><div class="motion-band"></div>`
  const $ = s => root.querySelector(s), box = $('.motion-scene'), [first, again] = root.querySelectorAll('.motion-do button'), save = $('.motion-do a'), state = $('.motion-state'), count = $('.motion-count')
  let screen = null, pen = null, cell = null, small = null // (made with the scene: the still picture needs none of them)
  let paint = null, band = null, at = REST, drawn = -1, playing = false, met = false, clock = 0 // the film
  let n = null, tex = null, S = null, cloth = true, sheetDue = false                                                // the scene
  let phase = 'film', done = 0, shown = 0, veil = 0, flight = 0, ready = 0, glow = 0, job = 0, url = null            // the export: film, drawing, flying, back

  function show(k, still = true) { at = max(0, min(COUNT - 1, k)); band?.at(at, still); if (!n) { if (still) flat.show(at) } else if (paint && at !== drawn) { paint.paint(pen, at); drawn = at; cloth = true; scene.wake() } }
  function play(on = !playing) { if (on && phase !== 'film') return; if (on && at >= COUNT - 1) show(0); playing = on; clock = at; band?.going(on); if (n) scene.wake(); else flat.play(on) }

  const score = { ...scores[lang] ?? scores.en }

  // ---- The words written on the cassette.
  const label = () => { const c = Object.assign(document.createElement('canvas'), { width: 1024, height: 256 }), x = c.getContext('2d'); x.fillStyle = '#C22E55'; x.fillRect(48, 196, 928, 7); x.fillStyle = '#1B1524'; x.font = '500 136px Fira, sans-serif'; x.textBaseline = 'alphabetic'; x.fillText(t.file, 46, 160); return c }
  const places = v => { const { x, z } = axes(v.tape.turn), o = put(put([v.tape.at[0], v.tape.at[1] + 5.6, v.tape.at[2]], z, 1.12), [0, 1, 0], 0); return [{ corners: [[-1, 1], [1, 1], [1, -1], [-1, -1]].map(([a, b]) => put(put(o, x, a * 4.9), [0, 1, 0], b * 1.22)), cut: [0, 0, 1, 1] }] }

  const scene = stage(box, cinema, {
    picture: name => `${name}-${lang}.webp`,
    options: async (name, v) => { if (!screen) { screen = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 }); pen = screen.getContext('2d', { alpha: false }); cell = Object.assign(document.createElement('canvas'), { width: CELL[0], height: CELL[1] }); small = cell.getContext('2d', { alpha: false }); small.imageSmoothingQuality = 'medium' } paint ??= (await import('./film/film.js')).film(score); await paint.ready; return { puts: places(v), more: programs } },
    made(night, v) {
      if (night && !n) { flat.stop(); if (playing) clock = at } n = night; if (!n) { tex = S = null; if (phase === 'flying' || phase === 'back') { phase = 'film'; finish() } if (playing) flat.play(true); return } const g = n.g; drawn = -1; show(at)
      tex = { film: n.texture(1280, 720, g.RGBA8), sheet: n.texture(CELL[0] * COLS, CELL[1] * ROWS, g.RGBA8, { mips: true, sharp: true }) }; S = strips(n, v); cloth = true; document.fonts.load('500 40px Fira', t.file).catch(() => {}).then(() => { if (n === night) { n.words(label()); scene.wake() } })
    },
    step(past, time) {
      if (playing) { clock += past * RATE; if (clock >= COUNT - 1) { show(COUNT - 1); play(false) } else show(floor(clock), false) }
      // the export: the strips light up as the pictures are encoded, wait a moment, then leave
      let light = 0, lively = playing
      if (phase !== 'film') {
        lively = true; cloth = true; const quiet = calm.matches; if (phase === 'drawing') { veil = min(1, veil + past * (quiet ? 20 : 3.4)); shown = min(done, shown + past * 400) ; if (done >= COUNT && shown >= COUNT && (ready += past) > .45) { phase = quiet ? 'back' : 'flying'; flight = 0; if (quiet) finish() } }
        if (phase === 'drawing') shown = done
        if (phase === 'flying') { flight += past; const f = S.fly(flight); light = f.light; if (f.last) { phase = 'back'; finish() } }
        if (phase === 'back') { veil = max(0, veil - past * (quiet ? 20 : 1.5)); if (veil <= 0) { phase = 'film'; S.rest(); if (!quiet) { show(0); play(true) } } }
      }
      const want = phase === 'flying' ? light * 1.5 : save.hidden ? 0 : .62; glow += (want - glow) * min(1, past * (want > glow ? 9 : 3)); if (Math.abs(want - glow) > .01) lively = true
      if (cloth) lay(); const wind = calm.matches ? 1 : 1 + .05 * sin(time * 7.1) * sin(time * 2.3) + .03 * sin(time * 13.7)
      return { lively, lights: [null, null, [1.25 * wind, .66 * wind, .24 * wind], [glow * 1.0, glow * .93, glow * .86]], between: (what, all) => S.between(what, all, tex.sheet, shown), mist: .5, bloom: .55, ends: scene.name === 'wide' ? [150, 130] : [26, 110] }
    },
  })
  /** What the cloth shows, into the picture that lights the scene. */
  function lay() {
    const g = n.g; cloth = false; g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); g.bindTexture(g.TEXTURE_2D, tex.film); g.texSubImage2D(g.TEXTURE_2D, 0, 0, 0, g.RGBA, g.UNSIGNED_BYTE, screen); if (sheetDue) { sheetDue = false; g.bindTexture(g.TEXTURE_2D, tex.sheet); g.generateMipmap(g.TEXTURE_2D) }
    g.bindFramebuffer(g.FRAMEBUFFER, n.screen); g.viewport(0, 0, 1280, 720); n.fill(n.P.cloth, { FILM: tex.film, SHEET: tex.sheet, MIX: veil * veil * (3 - 2 * veil), GONE: S.gone, DONE: shown }); g.bindTexture(g.TEXTURE_2D, n.pic); g.generateMipmap(g.TEXTURE_2D)
  }

  // ---- The still picture: the film lies on its cloth. A small video as long as nobody has changed it; then a worker paints it, beside the page.
  const flat = (() => {
    const place = Object.assign(document.createElement('div'), { className: 'motion-flat' }); place.innerHTML = '<video muted playsinline preload="none" disablepictureinpicture tabindex="-1" aria-hidden="true"></video><canvas width="640" height="360"></canvas>'; box.querySelector('canvas').before(place)
    const clip = place.firstElementChild, sheet = place.lastElementChild; clip.muted = true; let hand = null, others = false, going = false, asked = -1
    const file = () => { if (!clip.src) { clip.src = new URL(`set/film-${lang}.mp4`, import.meta.url).href; clip.load() } }, seen = one => { clip.classList.toggle('on', one === clip); sheet.classList.toggle('on', one === sheet) }
    const say = (message, more) => hand.postMessage(message, more), seek = () => { if (asked >= 0 && clip.readyState && !clip.seeking) { const to = (asked + .5) / RATE; asked = -1; clip.currentTime = to } }
    const over = () => { going = playing = false; at = COUNT - 1; band?.at(at); band?.going(false) }
    clip.addEventListener('loadeddata', seek); clip.addEventListener('seeked', () => { seen(clip); seek() }); clip.addEventListener('playing', () => seen(clip)); clip.addEventListener('timeupdate', () => { if (going && !others) { at = min(COUNT - 1, floor(clip.currentTime * RATE)); band?.at(at, false) } }); clip.addEventListener('ended', () => going && over())
    return {
      place() { const v = scene.view, { x } = axes(v.lamp.turn), [hw, hh] = v.lamp.half; place.style.transform = scene.lay([[-1, 1], [1, 1], [1, -1], [-1, -1]].map(([a, b]) => put(put(v.lamp.at, x, a * hw), [0, 1, 0], b * hh)), 640, 360) },
      show(k) { going = false; if (others) { flat.hand(); seen(sheet); return say({ show: k }) } if (k === COUNT - 1 && !clip.src) return; file(); clip.pause(); asked = k; seek() },
      play(on) { going = on; if (others) return say(on ? { play: at } : { stop: true }); file(); if (!on) return clip.pause(); const from = (at >= COUNT - 1 ? 0 : at) / RATE; if (Math.abs(clip.currentTime - from) > .05) clip.currentTime = from; clip.play().catch(() => { going = playing = false; band?.going(false) }) },
      stop() { if (going) { going = false; others ? say({ stop: true }) : clip.pause() } },
      /** Something in it is another: from now on it is painted here. */
      write(change, now) { others = true; if (!now && !hand) return; flat.hand(); clip.pause(); seen(sheet); say({ write: change }) },
      hand() { if (hand) return hand; hand = new Worker(new URL('film/worker.js', import.meta.url), { type: 'module' }); const own = sheet.transferControlToOffscreen(); say({ start: true, score: { ...score }, canvas: own, faces: [['400', new URL('../../polices/FiraSans-Regular.woff2', import.meta.url).href], ['500 700', new URL('../../polices/FiraSans-Medium.woff2', import.meta.url).href]] }, [own]); hand.onmessage = ({ data: m }) => { if (m.at !== undefined && going) { at = m.at; band?.at(at, false) } if (m.end && going) over(); if (m.lit) hand.lit?.(m.lit); if ('made' in m) hand.made?.(m) }; return hand },
      /** The film made there, for the export. */
      make: lit => new Promise((yes, no) => { const one = flat.hand(); one.lit = lit; one.made = ({ made, wrong }) => wrong ? no(Error(wrong)) : yes(made); one.onerror = () => no(Error('no worker')); say({ film: true }) }),
    }
  })()
  scene.sized = () => { if (!n) flat.place() }

  // ---- The export.
  const say = text => { state.textContent = text }
  function offer(href, file) { save.href = href; save.download = file; save.textContent = t.save(file); save.dataset.file = file }
  function finish() { root.dataset.export = 'done'; count.hidden = true; state.hidden = false; first.hidden = true; save.hidden = again.hidden = false; say(finish.text); if (finish.held) save.focus({ preventScroll: true }) }
  async function start(e) {
    if (phase !== 'film') return; const mine = ++job; finish.held = document.activeElement === e?.currentTarget; play(false); root.dataset.export = 'drawing'; first.disabled = again.disabled = true; save.hidden = again.hidden = true; first.hidden = false; done = shown = ready = 0; perf.busy(true)
    if (!finish.seen && innerWidth < 1000) box.scrollIntoView({ block: 'nearest', behavior: calm.matches ? 'auto' : 'smooth' })
    const how = await able(); let blob = null, sad = ''
    if (how && !n) {
      state.hidden = true; count.hidden = false; count.textContent = t.drawing(0, COUNT)
      try { blob = await flat.make(k => { if (k % 5 === 0) count.textContent = t.drawing(k, COUNT) }); if (!blob) sad = t.ready } catch (error) { console.warn('export:', error.message); sad = t.failed }
    } else if (how) {
      state.hidden = true; count.hidden = false; count.textContent = t.drawing(0, COUNT); phase = n ? 'drawing' : 'film'; scene.wake()
      try { blob = await exporting(paint, how, { stopped: () => mine !== job, each(k, canvas) { small.drawImage(canvas, 0, 0, ...CELL); if (n) { const g = n.g; g.bindTexture(g.TEXTURE_2D, tex.sheet); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); g.texSubImage2D(g.TEXTURE_2D, 0, k % COLS * CELL[0], floor(k / COLS) * CELL[1], g.RGBA, g.UNSIGNED_BYTE, cell); sheetDue = cloth = true } }, lit(k) { done = k; count.textContent = t.drawing(k, COUNT) } }) } catch (error) { console.warn('export:', error.message); sad = t.failed }
    } else sad = t.ready
    first.disabled = again.disabled = false; perf.busy(false)
    if (blob) { if (url) URL.revokeObjectURL(url); url = URL.createObjectURL(blob); offer(url, t.file); finish.text = t.done(COUNT / RATE, t.size(blob.size)); motion.last = blob } else { offer(new URL(t.file, import.meta.url).href, t.file); finish.text = sad; if (phase === 'drawing') phase = 'back' }
    if (!n || !blob) { done = COUNT; finish(); if (!n) phase = 'film'; scene.wake() }
  }
  first.addEventListener('click', start); again.addEventListener('click', start)

  // ---- Its ruler and its lines.
  band = lines($('.motion-band'), t, score, { go: k => { play(false); if (phase === 'film') show(k) }, toggle: () => play(), changed(change, best) { Object.assign(score, change); flat.write(change, !n); drawn = -1; play(false); show(best); if (!save.hidden && phase === 'film') { save.hidden = again.hidden = true; first.hidden = false; delete root.dataset.export; say(t.here) } } }); band.going(playing); band.at(at)
  /** The first time one really sees it, it plays once. */
  function meet() { if (met || calm.matches) return; met = true; if (at === REST && !playing) play(true) }
  box.addEventListener('click', () => { if (phase === 'film') play() })
  return { pause() { scene.pause(); motion.was = playing; if (playing) { playing = false; band?.going(false) } }, resume() { scene.resume(); if (motion.was) { motion.was = false; play(true) } else meet() }, scene, show, start, get phase() { return phase }, get at() { return at } }
}
