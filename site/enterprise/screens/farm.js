// Embedded: a greenhouse, and one page on three things: the panel at the door, the tablet, the box in a pocket. The page is the same one, its
// sheet lays it out for the room it has. Watering on one of them waters on all three.
import { gadget } from '../../design/ecrans/gadgets.js'
import { near } from '../../design/stage/stage.js'
import { slab, lathe, join, move, turnX, mul } from '../../home/pond/solid.js'
import { number } from '../../home/pond/apps/tools.js'
const { min, max, sin, PI, round } = Math, part = (mesh, look, at = [0, 0, 0], box) => ({ mesh, ...look, at, box })
const STEEL = { colour: '#D8D2C8', skin: [.27, 1, 0, 0] }, GREY = { colour: '#56666D', skin: [.55, .35, .12, 0] }, DARK = { colour: '#20272C', skin: [.62, .1, .1, 0] }, BLACK = { colour: '#0B0E11', skin: [.16, 0, .9, 0] }, ORANGE = { colour: '#FF9A3D', skin: [.55, 0, .25, 0] }
const WORDS = {
  en: { name: 'Greenhouse 3', soil: 'Water in the soil', do: 'Water', on: 'Watering', day: 'Today', dry: 'Dry soon', good: 'All is well', wet: 'Well watered', of: ['on the panel', 'on the tablet', 'on the pocket screen'] },
  fr: { name: 'Serre 3', soil: 'Eau dans la terre', do: 'Arroser', on: 'Arrosage', day: 'Aujourd’hui', dry: 'Bientôt sec', good: 'Tout va bien', wet: 'Bien arrosée', of: ['sur le panneau', 'sur la tablette', 'sur l’écran de poche'] },
}
const bolt = join([[lathe([[0, 6], [9, 6], [11, 3.5], [11, -4]], 24)], [slab(13, 2.4, 2, 1, .5, 2), move(0, 0, 5.6)]])
const RED = { colour: '#E8463C', skin: [.34, 0, .5, .04] }, YELLOW = { colour: '#FFC93D', skin: [.5, 0, .2, 0] }, GREEN = { colour: '#5CE08F', skin: [.4, 0, .4, .7] }
// a cabinet of grey steel on two tubes, with its lamp and the red button one strikes
const panel = () => ({ page: [800, 450], tall: 512, wide: 760, lens: 2700, screen: { w: 560, h: 315, r: 10, y: 302, z: 0, lean: .06 },
  body: [part(slab(576, 331, 8, 15, 3), BLACK, [0, 0, -5], [576, 331]), part(slab(754, 396, 74, 18, 7), GREY, [54, 0, -44], [754, 396]), ...[[-304, 1], [412, 1], [-304, -1], [412, -1]].map(([x, y]) => part(bolt, STEEL, [x, y * 179, -6])),
    part(lathe([[0, 3], [40, 3], [44, 0], [44, -4]], 48), YELLOW, [358, -66, -4]), part(lathe([[0, 30], [22, 30], [31, 25], [32, 17], [18, 14], [18, 0]], 48), RED, [358, -66, -4]), part(lathe([[0, 13], [9, 11], [14, 4], [14, 0]], 32), GREEN, [358, 116, -5]), part(lathe([[14, 5], [18, 5], [19, 0]], 32), STEEL, [358, 116, -6]), ...[0, 1, 2, 3].map(i => part(slab(46, 5, 4, 2.4, 1), DARK, [358, 58 - i * 14, -6]))],
  around: [{ mesh: join([-150, 250].map(x => [lathe([[17, 60], [17, -60]], 32), mul(move(x, 58, -52), turnX(-PI / 2))])), ...STEEL }, { mesh: slab(560, 16, 170, 10, 5), ...DARK, at: move(50, 8, -50) }, { mesh: join([-150, 250].map(x => [lathe([[17, 8], [30, 8], [32, 5], [32, 0]], 32), mul(move(x, 16, -52), turnX(-PI / 2))])), ...STEEL }] })
const tablet = () => { const d = gadget('tablet', [176, 235, 0, 9]); return { ...d, page: [480, 640], lens: 2100, screen: { ...d.screen, y: d.screen.y + 20, lean: .15 }, around: [{ mesh: slab(170, 26, 110, 12, 6), ...DARK, at: move(0, 13, -34) }, { mesh: slab(120, 150, 14, 12, 5), ...STEEL, at: mul(move(0, 90, -68), turnX(.2)) }] } }
const pocket = () => ({ page: [240, 320], tall: 372, wide: 246, lens: 1500, screen: { w: 174, h: 232, r: 8, y: 218, z: 0, lean: .16 },
  body: [part(slab(188, 246, 8, 14, 3), BLACK, [0, 0, -5], [188, 246]), part(slab(208, 330, 40, 24, 10), DARK, [0, -26, -26], [208, 330]), part(slab(220, 46, 50, 22, 12), ORANGE, [0, 128, -27]), part(slab(220, 40, 50, 20, 12), ORANGE, [0, -178, -27]), ...[-54, 0, 54].map((x, i) => part(slab(40, 20, 10, 9, 4), i === 1 ? ORANGE : GREY, [x, -139, -5]))],
  around: [{ mesh: slab(236, 40, 116, 16, 8), ...GREY, at: move(0, 14, -30) }] })

// the plant: it stands up as the earth takes water. Each leaf: where on the stem, to which side, how long
const LEAVES = [[.3, -1, 62], [.46, 1, 74], [.62, -1, 66], [.78, 1, 54], [.92, -1, 38]]
const plant = `<svg class="plant" viewBox="-110 -196 220 214" aria-hidden="true"><path class="stem" d=""/>${LEAVES.map(([, , l], i) => `<g><path d="M0 0C${l * .3} ${-l * .46} ${l * .8} ${-l * .42} ${l} 0C${l * .8} ${l * .2} ${l * .3} ${l * .22} 0 0Z" fill="${i % 2 ? '#7FE09A' : '#5CC87C'}"/><path d="M4 -1Q${l * .5} ${-l * .13} ${l * .86} -1" fill="none" stroke="#2F8A50" stroke-width="2" stroke-linecap="round"/></g>`).join('')}<g class="bud"><circle r="13" fill="#F78BB6"/><circle r="5.500" fill="#FFD9E8"/></g></svg>`
const HOURS = [58, 55, 52, 50, 47, 45, 43, 62, 70, 66, 62, 59, 56, 53, 50]

export function farm(stage, { lang, calm }) {
  const w = WORDS[lang], html = i => `<div class="earth"><i></i><i></i></div><p class="name">${w.name}</p><p class="level"><b></b><span>${w.soil}</span></p><p class="state"></p>${plant}<div class="rain" aria-hidden="true">${'<i></i>'.repeat(9)}</div><figure aria-hidden="true"><svg viewBox="0 0 300 120" preserveAspectRatio="none"><path class="under"/><path class="line"/></svg><figcaption>${w.day}</figcaption></figure><button type="button" aria-label="${w.do}, ${w.of[i]}">${w.do}</button>`
  let level = 48, shown = 48, pour = 0, mine = false, next = 2.2, last = performance.now(), hours = [...HOURS]
  const devs = [panel(), tablet(), pocket()], els = devs.map((d, i) => { const e = document.createElement('section'); e.className = 'farm'; e.setAttribute('aria-label', `${w.name}, ${w.of[i]}`); e.innerHTML = html(i); return e })
  const curve = v => { const l = [...hours, v].map((h, i, a) => [i / (a.length - 1) * 296 + 2, 112 - h * 1.04]); return l.reduce((d, [x, y], i) => i ? `${d}C${((l[i - 1][0] + x) / 2).toFixed(1)} ${l[i - 1][1].toFixed(1)} ${((l[i - 1][0] + x) / 2).toFixed(1)} ${y.toFixed(1)} ${x.toFixed(1)} ${y.toFixed(1)}` : `M${x} ${y.toFixed(1)}`, '') }
  let said = ''
  const show = () => {
    const k = max(0, min(1, (shown - 34) / 44)), text = number(round(shown), lang, 0) + ' %', tall = 118 + 44 * k, bend = 26 * (1 - k), at = u => [bend * sin(u * 1.5), -tall * u], line = curve(shown), state = pour > 0 ? w.on : shown < 44 ? w.dry : shown > 70 ? w.wet : w.good
    for (const e of els) {
      e.style.setProperty('--level', shown.toFixed(1)); const leaves = e.querySelectorAll('.plant>g'); e.querySelector('.stem').setAttribute('d', `M0 6Q${(bend * .1).toFixed(1)} ${(-tall * .55).toFixed(1)} ${at(1).map(v => v.toFixed(1)).join(' ')}`)
      LEAVES.forEach(([u, side], i) => { const [x, y] = at(u), fall = side * (38 - 60 * k + i * 4); leaves[i].setAttribute('transform', `translate(${x.toFixed(1)} ${y.toFixed(1)}) scale(${side} 1) rotate(${(side * fall).toFixed(1)}) scale(${(.82 + .18 * k).toFixed(3)})`) }); leaves[5].setAttribute('transform', `translate(${at(1).map(v => v.toFixed(1)).join(' ')}) scale(${(.6 + .5 * k).toFixed(3)})`)
      e.querySelector('.line').setAttribute('d', line); e.querySelector('.under').setAttribute('d', line + 'L298 120L2 120Z')
      if (said !== text + state) { e.querySelector('.level b').textContent = text; e.querySelector('.state').textContent = state; e.classList.toggle('pours', pour > 0); e.querySelector('button').ariaDisabled = pour > 0 }
    } said = text + state
  }
  const water = own => { if (pour > 0) return; if (!own) mine = true; if (calm) { level = shown = level > 70 ? 48 : 78; show(); return stage.wake() } pour = 2.6; show() }
  els.forEach(e => { let x = 0; e.addEventListener('pointerdown', v => { x = v.clientX }); e.addEventListener('click', v => { if (Math.abs(v.clientX - x) < 6 || v.detail === 0) water() }) }); show()
  const place = [
    (W, H) => W < 760 ? { x: W / 2 - 54 * min((W - 30) / 770, H * .5 / 512), foot: H * .56, c: min((W - 30) / 770, H * .5 / 512) } : { x: W / 2 - 332 * k(W, H), foot: H - 52, c: k(W, H) },
    (W, H) => W < 760 ? { x: W * .345, foot: H - 24, c: min(W * .56 / 350, H * .52 / 470) } : { x: W / 2 + 298 * k(W, H), foot: H - 40, c: k(W, H) * .94 },
    (W, H) => W < 760 ? { x: W * .81, foot: H - 16, c: min(W * .33 / 246, H * .4 / 372) } : { x: W / 2 + 570 * k(W, H), foot: H - 24, c: k(W, H) * .8 },
  ], k = (W, H) => min((W - 50) / 1370, (H - 72) / 516, 1.16), dark = { yaws: [.13, -.1, -.26] }
  let first = true
  return {
    things: devs.map((dev, i) => ({ dev, el: els[i], yaw: dark.yaws[i], at: place[i], glow: () => '#3ECF9A', each: i ? undefined : () => {
      const now = performance.now(), h = min(.05, (now - last) / 1000); last = now; if (calm) return
      if (pour > 0) { pour -= h; level = min(82, level + h * 13); if (pour <= 0) { said = ''; next = 6 } } else { level = max(41, level - h * .55); if (!mine && (next -= h) < 0) water(true); else if (mine && level < 41.5) level = 41 }
      const was = shown; shown = near(shown, level, 4, h); if (first || Math.abs(was - shown) > .004) { first = false; show() }
    }, always: !i })),
    get fine() { return pour <= 0 && Math.abs(shown - level) < .3 }, resume() { last = performance.now(); for (const e of els) e.classList.remove('rests') }, pause() { for (const e of els) e.classList.add('rests') },
  }
}
