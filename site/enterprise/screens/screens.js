// The other screens of the Enterprise page, one after the other on the same table: a kiosk, a greenhouse, the invisible browser at work, a program and its
// memory, a car. They come by themselves until someone chooses one or touches what is there; the address remembers the choice (#automotive, #agent…).
import { choice } from '../../design/choice/choice.js'
import { icons } from '../icons.js'
import { seen, stage as table } from '../../design/stage/stage.js'
const SLUGS = { kiosk: ['kiosk'], automotive: ['car'], agent: ['agent'], 'agent-web': ['agent'], 'agent-support': ['agent'], embedded: ['farm'], software: ['album'] }, IDS = ['kiosk', 'farm', 'agent', 'album', 'car'], STAY = 15, { min } = Math
const LOAD = {
  kiosk: () => import('./kiosk.js').then(m => m.kiosks),
  car: () => import('./car.js').then(m => m.car), farm: () => import('./farm.js').then(m => m.farm), album: () => import('./album.js').then(m => m.album),
  agent: () => import('./office.js').then(m => m.office),
}
export function screens(section, { lang, t, calm }) {
  const asked = () => SLUGS[location.hash.slice(1)], small = matchMedia('(max-width:900px)'), first = asked()?.[0] ?? IDS[0]
  section.insertAdjacentHTML('beforeend', `${icons(IDS.map(id => [id, t.sectors[id].name]), first, t.sector)}<div class="stage"></div><div class="tell" aria-live="off"></div>`)
  const pick = section.querySelector('.cases'), root = section.querySelector('.stage'), tell = section.querySelector('.tell'), stage = table(root, { calm }), made = {}, told = new Set; let id = '', here = false, mine = !!asked(), over = false, clock = 0, turn = 0
  const words = () => { const s = t.sectors[id]; tell.innerHTML = `<h3>${s.title}${s.soon ? `<small>${s.soon}</small>` : ''}</h3><p>${small.matches && s.brief || s.text}</p><nav aria-label="${s.name}">${s.links.map(([to, name, more = '']) => `<a href="../${to}?lang=${lang}${more}">${name}</a>`).join('')}</nav>`; tell.classList.remove('late') }
  const high = () => { const e = made[id]?.things[0]; root.style.height = !small.matches ? '' : e?.flat ? e.el.offsetHeight + 24 + 'px' : made[id]?.high ? made[id].high + 'px' : '' }
  const show = async (to, { way, scene } = {}) => {
    if (to === id) { if (scene) made[id]?.show?.(scene); return } const now = ++turn, d = way ?? (IDS.indexOf(to) < IDS.indexOf(id) ? -1 : 1), old = made[id], known = made[to]; id = to; told.add(to); clock = 0; choice(pick, change, to); tell.classList.add('late')
    const make = await LOAD[to](); if (now !== turn) return; const s = made[to] ??= make(stage, { lang, calm, scene: scene ?? 'stock' }); if (scene) s.show?.(scene)
    if (s.over) root.append(s.over); setTimeout(() => now === turn && words(), old && !calm ? 260 : 0)
    if (!old) stage.set(s.things); else stage.swap(s.things, d, () => { for (const k in made) if (k !== id) { made[k].pause(); made[k].over?.remove() } })
    if (here) s.resume(); else s.pause(); high(); if (s.things[0].flat && !known) new ResizeObserver(high).observe(s.things[0].el); LOAD[IDS[(IDS.indexOf(to) + 1) % IDS.length]]()
  }
  const change = v => { mine = true; const slug = Object.keys(SLUGS).find(k => SLUGS[k][0] === v); history.replaceState(history.state, '', '#' + slug); show(v) }
  const arrive = () => { const a = asked(); if (!a) return; mine = true; show(a[0], { scene: a[1] }); section.scrollIntoView() }
  addEventListener('hashchange', arrive); small.addEventListener('change', high)
  for (const n of ['pointerdown', 'keydown', 'focusin']) root.addEventListener(n, () => { mine = true }); tell.addEventListener('focusin', () => { mine = true }); section.addEventListener('pointerenter', () => { over = true }); section.addEventListener('pointerleave', () => { over = false })
  seen(root, v => { here = v; if (v) stage.resume(); else stage.pause(); const s = made[id]; if (s) v ? s.resume() : s.pause() }, '0px', () => (mine || small.matches || told.size === IDS.length) && clock < STAY - 1 && (made[id]?.fine ?? true))
  // the next one comes by itself (not on a phone, where the page under it would move)
  if (!calm) setInterval(() => { pick.style.setProperty('--gone', mine || small.matches ? 1 : min(1, clock / (STAY - 1)).toFixed(3)); if (here && !mine && !over && !small.matches && ++clock >= STAY) show(IDS[(IDS.indexOf(id) + 1) % IDS.length], { way: 1 }) }, 1000)
  if (asked()) arrive(); else show(first)
}
