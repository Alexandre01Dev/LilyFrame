// What comes next on Unbound's page, two scenes one after the other: a film made with code, and a browser an agent drives.
//   soon(section, { lang }) fills the empty section and gives { pause, resume }.
import { strings } from './strings.js'
import { player } from './player.js'
import { agent } from './agent.js'

const SHEET = new URL('soon.css', import.meta.url).href

export function soon(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, still = matchMedia('(prefers-reduced-motion: reduce)').matches
  if (![...document.styleSheets].some(s => s.href === SHEET)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: SHEET }))
  root.classList.add('soon-section')
  root.innerHTML = '<div class="soon-film"></div><div class="soon-agent"></div>'
  const [one, two] = root.children, film = player(one, { ...t.film, soon: t.soon }, lang, still), drive = agent(two, { ...t.agent, soon: t.soon }, lang, still)

  // a scene begins by itself, once, when more than half of it is on the screen; out of sight, it waits
  const scenes = new Map([[root.querySelector('.picture'), film], [root.querySelector('.window'), drive]]), seen = new Set()
  let awake = true
  const settle = () => { for (const [e, scene] of scenes) if (awake && seen.has(e)) { scene.resume(); scene.met() } else scene.pause() }
  const eye = new IntersectionObserver(all => { for (const e of all) seen[e.isIntersecting ? 'add' : 'delete'](e.target); settle() }, { threshold: .55 })
  for (const e of scenes.keys()) eye.observe(e)
  return { pause() { awake = false; settle() }, resume() { awake = true; settle() }, film, agent: drive }
}
