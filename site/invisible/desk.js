// The first scene: a laptop on the dark table on which somebody works, a plug that goes into its side, and behind it, in the dark, the windows
// that open, search and read. desk(root, { lang, calm, words }) → { play(i), time, resume(stopped), pause() }
import { stage } from '../design/stage/stage.js'
import { gadget } from '../design/ecrans/gadgets.js'
import { slab, sweep, round, move } from '../home/pond/solid.js'
import { clock, pane, fly } from './pane.js'
import { plan } from './plan.js'
import { REQUESTS } from './pages.js'
const { min, max } = Math, PLUG = { colour: '#F78BB6', skin: [.42, 0, .3, .1] }, STEEL = { colour: '#C9CFD2', skin: [.28, .9, .2, 0] }, CORD = { colour: '#E77AA8', skin: [.6, 0, .16, .05] }
const bezier = (a, b, c, d, n = 26) => Array.from({ length: n + 1 }, (_, i) => { const t = i / n, u = 1 - t; return [0, 1, 2].map(j => u ** 3 * a[j] + 3 * u * u * t * b[j] + 3 * u * t * t * c[j] + t ** 3 * d[j]) })
// where the four windows hang, from the laptop's axis and the table's edge, for a laptop at its full size: [x, up, deep, turned, width, height]
const WIDE = [[-446, 584, 0, 20, 300, 212], [-158, 668, -250, 6, 322, 222], [166, 660, -170, -6, 314, 218], [442, 574, 0, -20, 298, 212]], SMALL = [[-198, 906, 0, 6, 372, 260], [198, 906, 0, -6, 372, 260], [-198, 628, -10, 6, 372, 260], [198, 628, -10, -6, 372, 260]]
const FAR = [[-900, 520, -760, 14], [-610, 700, -1150, 9], [-250, 860, -1500, 4], [160, 820, -1250, -3], [560, 760, -1000, -9], [900, 640, -820, -14], [-1250, 760, -1300, 12], [1300, 900, -1400, -12], [-760, 330, -500, 16], [820, 330, -560, -16]]

/** `requests`, `work`, `at` and `wide`: other things to look for, another screen on the laptop, and where the laptop and the four windows are. */
export function desk(root, { lang, calm, words, requests = REQUESTS[lang], work = plan(words), at: place, wide = WIDE }) {
  const s = stage(root, { calm }), time = clock(calm), hollow = document.createElement('div'), over = document.createElement('div'); let thin = null; const small = () => thin ??= root.clientWidth < 900 // (asked at each picture: kept until the page gets another size)
  hollow.className = 'hollow'; hollow.setAttribute('aria-hidden', 'true'); hollow.innerHTML = `<div class="deep">${FAR.map((_, i) => `<i class="far" style="--n:${i}"><b></b><b></b><b></b></i>`).join('')}${'<div class="near"></div>'.repeat(4)}</div>`; over.className = 'over'; over.innerHTML = `<p class="tag"><b>${words.plug}</b><small>${words.soon}</small></p>`
  s.pages.before(hollow); root.append(over)
  const deep = hollow.firstElementChild, far = [...deep.querySelectorAll('.far')], panes = [...deep.querySelectorAll('.near')].map(e => pane(e, {}, time).away()), tag = over.querySelector('.tag')
  // the laptop, and what is plugged into it: a plug, its metal, its cord that leaves along the table
  const base = gadget('mac', [760, 475, 0, 7]), Z = 150, plug = { mesh: slab(74, 15, 30, 7, 4), ...PLUG }, metal = { mesh: slab(30, 7, 18, 3, 1), ...STEEL }, eye = { mesh: slab(5, 5, 3, 2.4, 1), colour: '#FFE9AE', skin: [.4, 0, .2, 1.2] }
  const cord = { mesh: sweep(round(5), bezier([-404, 8, Z], [-520, 8, Z], [-560, -10, Z + 250], [-1020, -44, 400])), ...CORD }, put = out => { plug.at = move(-368 - out, 8, Z); metal.at = move(-326 - out, 8, Z); eye.at = move(-352 - out, 8, Z + 16); cord.at = move(-out, 0, 0) }
  const dev = { ...base, around: [...base.around, cord, metal, plug, eye], reach: { r: 1150, top: 470 } }; let out = calm ? 0 : 250, dim = 1; put(out)
  const at = (W, H) => W >= 900 && place ? place(W, H) : W < 900 ? { x: W * .5, foot: H - 34, c: min(W / 800, (H - 34) / 1042) } : { x: max(W * .66, W - 620), foot: H - 42, c: max(.56, min(1.08, W / 1760, H / 965)) }
  const laptop = { dev, el: work.el, at, yaw: 0, swing: .8, glow: () => '#E9E6D4', always: true, tick(h) { if (!time.held) work.tick(h) }, placed(spot, c) { const [x, y] = spot(-452 - out * .4, 30, Z + 20); tag.style.transform = `translate(${(small() ? max(12, x - 30) : x).toFixed(1)}px,${y.toFixed(1)}px)`; deep.style.transform = `rotateY(${(s.turn * .5).toFixed(4)}rad)` } }
  /** The windows keep their places around the laptop when the page gets another size. */
  const lay = () => { const W = root.clientWidth, H = root.clientHeight; if (!W) return; const other = thin !== W < 900; thin = W < 900; if (other) s.draw(); const { x, foot, c } = at(W, H), tiny = thin, k = tiny || place ? c : c * min(1.04, (W - x) / (c * 612)), eyes = foot - 330 * c, set = (e, [X, up, z, r, w, h]) => { if (w) Object.assign(e.style, { width: w * k + 'px', height: h * k + 'px' }); e.style.transform = `translate(${x + X * k}px,${foot - up * c}px) translate(-50%,-50%) translateZ(${z * k}px) rotateY(${r}deg)` }
    hollow.style.perspectiveOrigin = `${x}px ${eyes}px`; deep.style.transformOrigin = `${x}px ${eyes}px -140px`; panes.forEach((p, i) => { set(p.root, (tiny ? SMALL : wide)[i]); p.root.style.setProperty('--pane-font', max(tiny ? 11.5 : 12, 17.4 * k) + 'px') }); far.forEach((e, i) => set(e, FAR[i])); root.classList.toggle('small', tiny) }
  new ResizeObserver(lay).observe(root); s.set([laptop]); lay()

  const list = requests
  async function one(p, i, site, gap) { await time.wait(gap); p.show(site); await p.play([['open'], ['load', 900 + (i * 370) % 800], ...site.steps], { async read(e, key, said) { await fly(time, over, e, work.spot(key), site.value); work.put(key, site.value, site.gone); await time.wait(420) } }) }
  let first = true
  return {
    /** The plug goes in once, then the windows look for what was asked. Settles when the list is full. */
    async play(i) {
      time.drop(); const r = list[i]; work.clear(); over.querySelectorAll('.pane-fly').forEach(e => e.remove()); for (const p of panes) p.away()
      if (first) { const start = out; await time.wait(start === 250 ? 700 : 0); await time.each(1300, k => { const q = 1 - (1 - k) ** 3; out = start * (1 - q); put(out); s.wake(1) }); root.classList.add('plugged'); await time.wait(500); first = false } else await time.wait(650)
      work.list(r.title, r.sites.map(x => x.name)); await time.wait(500); await Promise.all(r.sites.map((site, k) => one(panes[k], k, site, [0, 700, 1500, 2100][k]))); await time.wait(300); work.end(r.end, r.best); await time.wait(300)
    },
    time,
    /** The table lives while it is seen; the story and their work stand still when `stopped`, and one can still turn the table. */
    resume(stopped = false) { s.resume(); time.hold(stopped); root.classList.toggle('still', stopped) }, pause() { s.pause(); time.hold(true); root.classList.add('still') },
  }
}
