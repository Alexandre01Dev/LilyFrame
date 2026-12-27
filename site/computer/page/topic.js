import { address, bar, sections, titles } from './bar.js'
import { mount, options } from './pieces.js'

const lang = document.documentElement.lang, id = document.body.dataset.section
const fr = lang === 'fr', names = titles(lang), pos = sections.indexOf(id)
const root = document.getElementById(id), home = address(null, lang)
document.title = names[pos] + ' · Unbound'
document.querySelector('h1').textContent = document.title
bar(document.querySelector('.site-bar'), document.querySelector('.site-foot'), { lang, home: '../../home/' })
const adjacent = document.querySelector('.topic-links')
adjacent.ariaLabel = fr ? 'Parcourir Unbound' : 'Explore Unbound'
for (const n of [pos - 1, pos + 1]) {
  const before = n < pos, label = before ? (fr ? 'Précédent' : 'Previous') : (fr ? 'Suivant' : 'Next')
  const link = document.createElement('a')
  link.href = address(sections[n], lang)
  link.innerHTML = `<span aria-hidden="true">${before ? '←' : '→'}</span><small>${label}</small>${names[n] ?? 'Unbound'}`
  adjacent.append(link)
}
try {
  const piece = await mount(id, root, lang, options(lang, () => location.assign(home))[id])
  let visible = false
  const update = () => visible && !document.hidden ? piece?.resume?.() : piece?.pause?.()
  new IntersectionObserver(rows => { visible = rows.at(-1).isIntersecting; update() }).observe(root)
  document.addEventListener('visibilitychange', update)
  window.all = { pieces: { [id]: piece } }
} catch (error) {
  console.error(error)
  const retry = document.createElement('a')
  retry.href = location.href
  retry.textContent = fr ? 'Réessayer le chargement' : 'Try loading again'
  root.replaceChildren(retry)
} finally {
  root.removeAttribute('aria-busy')
}
const guides = {script:'electron',scalpel:'scalpel',depth:'checks',browser:'browser',motion:'checks',soon:'automation'}
if (guides[id]) {
  const guide = document.createElement('a')
  guide.className = 'topic-guide'
  guide.href = address('docs',lang)+'&topic='+guides[id]
  guide.textContent = fr ? 'Lire le guide dans la documentation Unbound →' : 'Read the guide in Unbound Docs →'
  adjacent.before(guide)
}
