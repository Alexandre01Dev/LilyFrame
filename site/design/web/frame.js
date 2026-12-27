// The running diary, the real one, in its frame: half a window, half a browser, and the pink line between them.
import { edge } from '../edge/edge.js'
import { relief } from './relief.js'
const dots = '<i></i><i></i><i></i>'
export const window_ = t => `<div class="web-window"><p>${dots}${t.name}</p></div>`, browser_ = t => `<div class="web-browser"><p class="tab">${t.name}</p><p class="field"><span>${t.address}</span></p></div>`

/** Keeps the frame true to the app inside: the title of its tab, its address, and the map of a run when there is one. `ready` when it can be used. */
export function follow(root, t, calm, ready) {
  const app = root.querySelector('iframe'), tab = root.querySelector('.tab'), field = root.querySelector('.field span'), done = new WeakSet
  const start = () => {
    const doc = app.contentDocument, win = app.contentWindow; if (!doc?.querySelector('main') || done.has(doc)) return !!doc && done.has(doc); done.add(doc)
    const tell = () => { if (tab) { tab.textContent = doc.title; field.textContent = t.address + win.location.hash.replace(/^#\/?$/, '').replace('#', '') } const map = doc.querySelector('canvas'); if (map && !done.has(map)) { done.add(map); relief(map, calm) } }
    new win.MutationObserver(tell).observe(doc.documentElement, { childList: true, characterData: true, subtree: true }); win.addEventListener('hashchange', tell); tell(); ready?.(app); return true
  }
  // the app is made for 402 pixels of height when it is one column: where there is less, all of it is drawn smaller, but never so small that it would take its two columns
  const box = app.parentElement, fit = () => { const bar = parseFloat(getComputedStyle(app).top), k = box.clientWidth < 520 ? Math.min(1, Math.max(box.clientWidth / 518, (box.clientHeight - bar) / 402)) : 1; app.style.cssText = k < 1 ? `width:${100 / k}%;height:${(box.clientHeight - bar) / k}px;transform:scale(${k});transform-origin:0 0` : '' }; new ResizeObserver(fit).observe(box)
  const wait = () => { if (!start()) setTimeout(wait, 60) }; app.addEventListener('load', wait); if (app.contentDocument?.readyState === 'complete') wait()
}

/** Both frames, one on the other, and the app under them. */
export function frame(t, lang, id) { return `<div class="split web-both" style="--cut:50%"><div class="before" aria-labelledby="${id}-app">${window_(t)}</div><div class="after" aria-labelledby="${id}-page">${browser_(t)}</div><iframe src="app/?lang=${lang}" title="${t.name}"></iframe><input class="slide" type="range" min="0" max="100" value="50" aria-label="${t.pick}"><div class="edge" aria-hidden="true"><i></i></div></div>` }
export const cut = root => edge(root)
