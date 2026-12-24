// Unbound's page under the computer: its pieces, one after the other, each mounted by its own interface when one comes near it. Only one
// of those that draw with WebGL runs at a time, the one that is most in view; nothing runs when nothing is seen.
// under(root, { lang, first }) fills an empty element. `first`: the computer, or anything with pause() and resume(), and `firstPlace`, where it stands.
import { strings } from './words.js'
import { script } from './script/script.js'

const here = import.meta.url
const sheet = (address) => new Promise((yes, no) => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL(address, here).href, onload: yes, onerror: no })))

/** The pieces of others: their module, what mounts them, their sheet (none: it brings its own). One that is not there leaves its place hidden. */
const PIECES = {
  scalpel: ['../../scalpel/scalpel.js', 'scalpel', '../../scalpel/scalpel.css'],
  depth: ['./depth.js', 'depth'],
  piece: ['../piece/piece.js', 'piece', '../piece/piece.css'],
  soon: ['../soon/soon.js', 'soon', '../soon/soon.css'],
}
const mount = async (id, place, lang) => {
  const [address, name, style] = PIECES[id], [module] = await Promise.all([import(address), style && sheet(style).catch(() => {})])
  place.hidden = false
  return module[name](place, { lang })
}

export function under(root, { lang = 'en', first = null, firstPlace = null } = {}) {
  const t = strings[lang] || strings.en, { browser, begin } = t
  root.innerHTML = `<section id="script"></section><section id="scalpel"></section><section id="depth"></section>
<section id="browser" class="told"><h2>${browser.title}</h2><div>${browser.text.map((text) => `<p>${text}</p>`).join('')}</div></section>
<section id="piece" hidden></section><section id="soon" hidden></section>
<section id="begin" class="told"><h2>${begin.title}</h2><div><ul>${begin.ways.map(([name, text, to]) => `<li><a href="${{ home: `../../home/?lang=${lang}` }[to] ?? '#'}">${name}</a><p>${text}</p></li>`).join('')}</ul><p class="licence">${begin.licence}</p></div></section>
<div class="still-pond" aria-hidden="true"></div>`
  const $ = (id) => root.querySelector('#' + id), all = new Map()

  // ---- One at a time: each piece says how much of the window it takes, the largest runs ----
  const rooms = new Map(); let running = null
  const choose = () => {
    let best = null, most = 0
    for (const [piece, room] of rooms) if (room > most) { best = piece; most = room }
    if (best === running) return
    running?.pause?.(); best?.resume?.(); running = best
  }
  const watch = new IntersectionObserver((seen) => { for (const { target, isIntersecting, intersectionRect } of seen) rooms.set(all.get(target), isIntersecting ? intersectionRect.height : 0); choose() }, { threshold: [0, .05, .1, .2, .3, .4, .5, .6, .7, .8, .9, 1] })
  const enters = (place, piece) => { if (!piece) return; all.set(place, piece); piece.pause?.(); watch.observe(place) }

  // ---- When one comes near ----
  const near = (id, then) => new IntersectionObserver(([{ isIntersecting }], one) => { if (isIntersecting) { one.disconnect(); then($(id)) } }, { rootMargin: '900px' }).observe($(id))
  if (first && firstPlace) { all.set(firstPlace, first); watch.observe(firstPlace); running = first }
  const pieces = { script: script($('script'), { lang }) }
  enters($('script'), pieces.script)
  for (const id of ['scalpel', 'depth']) near(id, async (place) => { try { enters(place, pieces[id] = await mount(id, place, lang)) } catch (error) { place.hidden = true; console.warn(id, 'is not shown.', error) } })
  // (these two take their place once their folder is there)
  const next = {}, bring = (id) => (next[id] ||= mount(id, $(id), lang).then((piece) => enters($(id), pieces[id] = piece)).catch(() => { $(id).hidden = true }))
  for (const id of ['piece', 'soon']) near('browser', () => bring(id))

  // An address can name one of these places (`#soon`, from the home page): one goes there once it is laid out.
  const go = async () => { const id = location.hash.slice(1); if (!id || !$(id)) return; await Promise.all(['piece', 'soon'].map(bring)); $(id).scrollIntoView() }
  addEventListener('hashchange', go); go()

  return { pieces, pause() { watch.disconnect(); running?.pause?.(); running = null }, resume() { for (const place of all.keys()) watch.observe(place) } }
}
