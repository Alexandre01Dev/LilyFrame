// The workshop's page: the <main> of each piece's own page, one after the other, with its sheet and its script.
import { choice } from './choice/choice.js'
const PIECES = ['choice', 'button', 'edge', 'window', 'panel', 'sign', 'number', 'compare'], root = document.querySelector('#pieces')
const sheet = name => new Promise(done => { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = `${name}/${name}.css`; l.onload = l.onerror = done; document.head.append(l) })
await Promise.all(PIECES.map(sheet))
for (const name of PIECES) {
  const page = await fetch(`${name}/`); if (!page.ok) continue
  const main = new DOMParser().parseFromString(await page.text(), 'text/html').querySelector('main')
  for (const e of [...main.children]) root.append(document.adoptNode(e))
}
// a piece has a script only when it moves or is clicked
const behaviour = { edge: 'edge', window: 'chat', compare: 'compare' }
for (const e of root.querySelectorAll('.choice')) choice(e)
for (const [name, run] of Object.entries(behaviour)) { const m = await import(`./${name}/${name}.js`).catch(e => console.error(e)); for (const e of root.querySelectorAll(`[data-piece=${name}]`)) m?.[run]?.(e) }
const language = document.querySelector('#language')
const say = v => { document.documentElement.lang = v; const u = new URL(location.href); u.searchParams.set('lang', v); history.replaceState(null, '', u); document.title = v === 'fr' ? 'La trousse' : 'The kit' }
choice(language, say, document.documentElement.lang); say(document.documentElement.lang)
document.documentElement.dataset.ready = ''
