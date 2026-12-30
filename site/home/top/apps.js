// The apps that one uses on an open device: the conversations, the notebook, the run, the charging post, the thermostat, the car.
// The scene (design/ecrans/froglet) shows each app as a poster and opens its device. Once the device has come, its screen is no longer inert:
// this file then lays the whole app over the poster, at the size of that screen, and takes it away when the device leaves. An app is made once,
// so what one did in it is still there the next time. If its files do not come, the poster stays, with the few things it does by itself.
const pond = document.querySelector('#pond'), lang = document.documentElement.lang === 'fr' ? 'fr' : 'en'
const here = path => new URL(path, import.meta.url).href

/** Where each app is, the colour behind it, and its page on a screen of `w` by `h`: how wide, how high. Nothing: the poster is the right one there. */
const wideScreen = kind => kind === 'mac' || kind === 'web' || kind === 'windows'
const APPS = {
  talk: { js: '../pond/apps/talk.js', css: '../pond/apps/talk.css', ground: '#17B26A', page: (kind, w, h) => { const W = wideScreen(kind) ? 500 : kind === 'tablet' ? 390 : 300; return [W, W * h / w] } },
  run: { js: '../pond/apps/run.js', css: '../pond/apps/run.css', ground: '#1F4FD8', page: (kind, w, h) => { const k = Math.min(w / 200, h / 244); return [w / k, h / k] } },
  notebook: { js: '../pond/apps/next/notebook.js', css: '../pond/apps/next/notebook.css', ground: '#FFF3D3', page: (kind, w, h) => wideScreen(kind) ? [Math.max(760, 475 * w / h), 475] : kind === 'tablet' ? [440, 440 * h / w] : kind !== 'watch' && [320, 320 * h / w] },
  charge: { js: '../pond/apps/next/charge.js', css: '../pond/apps/next/charge.css', ground: '#22154B', page: () => [236, 268] },
  heat: { js: '../pond/apps/next/heat.js', css: '../pond/apps/next/heat.css', ground: '#FFF0D4', page: kind => kind !== 'dial' && [240, 384] },
  drive: { js: '../pond/apps/next/drive.js', css: '../pond/apps/next/drive.css', ground: '#0C1F2B', page: (kind, w, h) => wideScreen(kind) || kind === 'tablet' ? [760, Math.max(262, 760 * h / w)] : (kind === 'iphone' || kind === 'android') && [320, 320 * h / w] },
}

const sheet = href => new Promise((ok, no) => { const l = Object.assign(document.createElement('link'), { rel: 'stylesheet', href, onload: ok, onerror: () => { l.remove(); no(Error('no ' + href)) } }); document.head.append(l) })
let common; const coming = {}
/** Its files, once. */
const bring = id => coming[id] ??= Promise.all([import(here(APPS[id].js)), sheet(here(APPS[id].css)), common ??= sheet(here('../pond/six.css'))]).then(([m]) => m.default).catch(e => { delete coming[id]; common = undefined; throw e })

const made = {}
/** The app itself, once: what one has done in it stays. */
const make = (id, app) => made[id] ??= (() => {
  const s = document.createElement('section'), text = app.words?.[lang] ?? app.words?.en, name = app.name[lang] ?? app.name.en
  s.className = `app six ${id} small`; s.setAttribute('aria-label', name); s.tabIndex = -1; s.innerHTML = app.html(text, name); s.style.width = app.small[0] + 'px'; s.style.height = app.small[1] + 'px'
  return { id, app, s, handle: app.mount(s, () => {}, text, lang) ?? {} }
})()
const wear = (one, mode, [w, h]) => { const { s, handle } = one; for (const m of ['small', 'device']) s.classList.toggle(m, m === mode); s.style.width = w + 'px'; s.style.height = h + 'px'; s.style.setProperty('--high', h + 'px'); handle.shape?.(mode) }

/** How large a page of its own proportions is on a screen of `w` by `h` with corners of `r`: its corners stay inside the round ones. */
const fits = (w, h, [W, H], r) => { let k = Math.min(w / W, h / H); if (W * k > w - 1 && H * k > h - 1) return k; for (;; k *= .98) { const a = r - (w - W * k) / 2, b = r - (h - H * k) / 2; if (a <= 0 || b <= 0 || a * a + b * b <= r * r) return k } }

let on = null // what is laid now: the screen, the box over it, the app
const lay = async face => {
  const id = face.dataset.screen, kind = face.dataset.kind, hold = face.querySelector('[data-hold]'), spec = APPS[id]; if (!hold || !spec) return
  const w = hold.clientWidth, h = hold.clientHeight, page = spec.page(kind, w, h); if (!page) return
  let app; try { app = await bring(id) } catch (e) { console.warn('top:', e); return }
  if (face.inert || !face.isConnected || on?.face === face) return
  take(true)
  const box = document.createElement('div'), one = make(id, app), k = fits(w, h, page, parseFloat(getComputedStyle(hold).borderTopLeftRadius) || 0); box.className = 'used'; box.dataset.kind = kind; box.dataset.rich = box.dataset.keys = ''; box.style.background = spec.ground; box.append(one.s); hold.append(box)
  wear(one, 'device', page); one.handle.grow?.(1, ...page); one.s.style.transform = `translate(${((w - page[0] * k) / 2).toFixed(2)}px,${((h - page[1] * k) / 2).toFixed(2)}px) scale(${k.toFixed(5)})`
  // (the corners of the screen, on the app if it goes to all four of them, and on what is behind it)
  const round = getComputedStyle(hold), full = page[0] * k > w - 1 && page[1] * k > h - 1, corner = by => ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map(c => parseFloat(round[`border${c}Radius`]) / by + 'px').join(' '); box.style.borderRadius = corner(1); one.s.style.borderRadius = full ? corner(k) : '0'
  const win = face.closest('[data-win]'); win.dataset.uses = ''; on = { face, win, box, one, poster: face.querySelector('[data-app]') }; keys(box); rest(); box.offsetWidth; box.classList.add('here')
  const { poster } = on; setTimeout(() => { if (on?.box === box && poster) poster.style.visibility = 'hidden' }, 240)
}
/** The device leaves: the poster is under the app, which fades. */
const take = now => {
  if (!on) return; const { win, box, one, poster } = on; on = null; delete win.dataset.uses; if (poster) poster.style.visibility = ''; one.handle.pause?.(); box.classList.remove('here')
  const end = () => { if (on?.one === one) return; wear(one, 'small', one.app.small); box.remove() }; now ? end() : setTimeout(end, 240)
}
/** It lives while one sees it. */
let seen = true; const rest = () => on?.one.handle[seen && !document.hidden ? 'resume' : 'pause']?.()
new IntersectionObserver(l => { seen = l.at(-1).isIntersecting; rest() }).observe(pond); document.addEventListener('visibilitychange', rest)

/** Escape belongs first to the app: if it closed something with it, the device stays. */
const keys = box => {
  let used = false; const watch = new MutationObserver(() => { used = true })
  box.addEventListener('keydown', e => { if (e.key === 'Escape') { used = false; watch.observe(box, { subtree: true, childList: true, attributes: true }) } }, true)
  box.addEventListener('keydown', e => { if (e.key !== 'Escape') return; used ||= watch.takeRecords().length > 0; watch.disconnect(); if (used || e.defaultPrevented) e.stopPropagation() })
}

new MutationObserver(l => { for (const { target: face } of l) if (face.matches?.('[data-screen]')) { if (!face.inert) lay(face); else if (on?.face === face) take(false) } }).observe(pond, { subtree: true, attributes: true, attributeFilter: ['inert'] })
// (a hand comes near a device: its app is on its way before the device is)
for (const n of ['pointerover', 'focusin', 'pointerdown']) pond.addEventListener(n, e => { const face = e.target.closest?.('[data-win]')?.querySelector('[data-screen]'), id = face?.dataset.screen; if (APPS[id]?.page(face.dataset.kind, 1, 1)) bring(id).catch(() => {}) }, { passive: true })
