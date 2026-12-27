import { address } from './bar.js'
const here = import.meta.url
const sheet = (address) => new Promise((yes, no) => document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL(address, here).href, onload: yes, onerror: no })))

/** The pieces of others: their module, what mounts them, their sheet (none: it brings its own). One that is not there leaves its place hidden. */
export const PIECES = {
  script: ['./script/script.js', 'script'],
  scalpel: ['../memory/memory.js', 'memory'],
  depth: ['./depth.js', 'depth'],
  browser: ['./far/far.js', 'far'],
  motion: ['../motion/motion.js', 'motion', '../motion/motion.css'],
  soon: ['../soon/soon.js', 'soon', '../soon/soon.css'],
  begin: ['./box/box.js', 'box'],
}
export const mount = async (id, place, lang, also) => {
  const [address, name, style, more] = PIECES[id], [module] = await Promise.all([import(address), style && sheet(style).catch(() => {})])
  place.hidden = false
  return module[name](place, { lang, ...more, ...also })
}

export const options = (lang, back) => ({ browser: { back }, begin: { to: { docs: address('docs', lang), home: `../../home/?lang=${lang}`, firms: `../../site/${lang}/enterprise.html` } } })
