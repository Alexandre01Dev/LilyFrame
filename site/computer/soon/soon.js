// A browser an agent drives. The older standalone example can supply a player.
//   soon(section, { lang }) fills the empty section and gives { pause, resume }.  The film is omitted by default (Unbound's page has its own, ../motion/).
import { strings } from './strings.js'
// The cinema lives in motion/. This section only runs the browser demonstration.
import { agent } from './agent.js'

const SHEET = new URL('soon.css', import.meta.url).href

export function soon(root, { lang = 'en', player = null } = {}) {
  const both = !!player, t = strings[lang] ?? strings.en, still = matchMedia('(prefers-reduced-motion: reduce)').matches
  if (![...document.styleSheets].some(s => s.href === SHEET)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: SHEET }))
  root.classList.add('soon-section')
  root.innerHTML = (both ? '<div class="soon-film"></div>' : '') + '<div class="soon-agent"></div>'
  const one = root.querySelector('.soon-film'), two = root.querySelector('.soon-agent'), film = both && player(one, { ...t.film, soon: t.soon }, lang, still), drive = agent(two, { ...t.agent, soon: t.soon }, lang, still)

  // a scene begins by itself, once, when more than half of it is on the screen, or when it takes more than half of the screen (a telephone held sideways); out of sight, it waits
  const scenes = new Map([...(both ? [[root.querySelector('.picture'), film]] : []), [root.querySelector('.window'), drive]]), seen = new Set()
  let awake = true
  const settle = () => { for (const [e, scene] of scenes) if (awake && !document.hidden && seen.has(e)) { scene.resume(); scene.met() } else scene.pause() }
  const eye = new IntersectionObserver(all => {
    let other = false
    for (const e of all) { const now = e.intersectionRatio > .55 || e.intersectionRect.height > innerHeight * .55; if (now !== seen.has(e.target)) { other = true; seen[now ? 'add' : 'delete'](e.target) } }
    if (other) settle()
  }, { threshold: [0, .2, .4, .56, .8, 1] })
  for (const e of scenes.keys()) eye.observe(e)
  document.addEventListener('visibilitychange', settle)
  return { pause() { awake = false; settle() }, resume() { awake = true; settle() }, film, agent: drive }
}
