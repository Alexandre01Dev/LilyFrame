// A see-through window in which a page is opened, searched, clicked, typed in and read, with nobody in front of it. All of it is drawn: no site is opened.
//   const time = clock(calm), p = pane(element, { site: 'shop.example', html: '<b class="price">€17.40</b>', tint: '#2E8B62' }, time)
//   await p.play([['open'], ['load'], ['find', '.price'], ['read', '.price', 'price']], { read(e, key) { fly(time, layer, e, there) } })
// The steps, played one after the other:
//   ['open'] the window appears, with its page empty        ['load', ms] its content comes                ['wait', ms]
//   ['find', where] a thin frame goes around it              ['click', where, page => …] and what it changes ['type', where, words]
//   ['read', where, key] it is lit, `read(element, key)`     ['picture', key] a flash, `picture(element, key)`  ['alert', words] `alert(words)`
//   ['do', page => …] anything else
// Sizes inside are in em: --pane-font on the element says how large. link: pane.css
const { min } = Math

/** A story's own time: it stands still while it is held, and what a newer story replaces never goes on. */
export function clock(calm = false) {
  const waits = new Set(); let now = 0, last = 0, frame = 0, held = true, turn = 0
  const loop = t => { frame = 0; now += last ? min(50, t - last) : 0; last = t; for (const w of [...waits]) if (w()) waits.delete(w); wake() }
  const wake = () => { if (frame) return; if (waits.size && !held) frame = requestAnimationFrame(loop); else last = 0 }
  /** `f` from 0 to 1 in so many milliseconds. */
  const each = (ms, f) => new Promise(ok => { if (calm) { f?.(1); return ok() } const from = now, me = turn; waits.add(() => { if (me !== turn) return true; const k = min(1, (now - from) / ms); f?.(k); if (k === 1) ok(); return k === 1 }); wake() })
  return { calm, each, wait: ms => each(ms), hold(v) { held = v; wake() }, drop() { turn++; waits.clear() }, get held() { return held } }
}
const ease = k => k < .5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2

/** What was read leaves its window and lands in a list: a copy of the words of `from` flies to the place of `to`, over `layer`. */
export async function fly(time, layer, from, to, words = from.textContent) {
  if (time.calm) return
  const e = Object.assign(document.createElement('b'), { className: 'pane-fly', textContent: words }), at = q => { const r = q.getBoundingClientRect(), l = layer.getBoundingClientRect(); return [r.left - l.left + r.width / 2, r.top - l.top + r.height / 2] }
  e.setAttribute('aria-hidden', 'true'); layer.append(e); const [x, y] = at(from)
  await time.each(780, k => { const [X, Y] = at(to), q = ease(k), up = Math.sin(Math.PI * k) * 34; e.style.transform = `translate(${x + (X - x) * q}px,${y + (Y - y) * q - up}px) translate(-50%,-50%) scale(${1.12 - .22 * q})`; e.style.opacity = k > .9 ? (1 - k) * 10 : 1 }); e.remove()
}

export function pane(root, { site = '', html = '', tint = '#2E8B62' } = {}, time = clock()) {
  root.classList.add('pane'); root.style.setProperty('--tint', tint)
  root.innerHTML = `<p class="pane-bar"><span></span><i></i></p><div class="pane-page"></div><i class="pane-frame"></i><p class="pane-says"></p><i class="pane-flash"></i>`
  const $ = q => root.querySelector(q), page = $('.pane-page'), frame = $('.pane-frame'), bar = $('.pane-bar'), says = $('.pane-says'), is = (n, v = true) => root.classList.toggle(n, v)
  let on = {}, round = null
  const find = q => typeof q === 'string' ? page.querySelector(q) : q
  /** Where a part of the page is, in the window's own pixels, however the window is turned. */
  const box = e => { let x = 0, y = 0, n = e; while (n && n !== root) { x += n.offsetLeft - n.scrollLeft; y += n.offsetTop - n.scrollTop; n = n.offsetParent } return [x, y, e.offsetWidth, e.offsetHeight] }
  const hoop = () => { is('found', !!round); if (!round) return; const [x, y, w, h] = box(round), g = 5; Object.assign(frame.style, { transform: `translate(${x - g}px,${y - g}px)`, width: w + 2 * g + 'px', height: h + 2 * g + 'px' }) }
  const go = async q => { const e = find(q); if (round !== e) { round = e; hoop(); await time.wait(620) } return e }
  const DO = {
    async open() { is('away', false); await time.wait(460) },
    async load(ms = 1100) { is('busy'); await time.each(ms, k => bar.style.setProperty('--k', k)); is('busy', false); is('full'); await time.wait(420) },
    wait: ms => time.wait(ms),
    async find(q) { await go(q); await time.wait(180) },
    async click(q, then) { const e = await go(q); is('press'); await time.wait(190); is('press', false); then?.(page); hoop(); await time.wait(420) },
    async type(q, words) { const e = find(q); await go(e.closest('.field') ?? e); for (let i = time.calm ? words.length : 1; i <= words.length; i++) { e.textContent = words.slice(0, i); await time.wait(72) } await time.wait(240) },
    async read(q, key) { const e = await go(q); e.classList.add('lit'); await time.wait(240); await on.read?.(e, key) },
    async picture(key) { is('shot'); await time.wait(150); is('shot', false); await on.picture?.(page, key); await time.wait(260) },
    async alert(words) { says.textContent = words; is('warn'); await time.wait(300); await on.alert?.(says, words) },
    async do(then) { await then(page); hoop() },
  }
  const me = {
    root, page,
    /** Another page in the same window. */
    show(next) { ({ site = '', html = '', tint = '#2E8B62' } = next); root.style.setProperty('--tint', tint); $('.pane-bar span').textContent = site; page.className = 'pane-page'; page.innerHTML = html; round = null; hoop(); for (const n of ['full', 'busy', 'warn', 'press', 'shot']) is(n, false); says.textContent = ''; bar.style.setProperty('--k', 0); return me },
    away(v = true) { is('away', v); return me },
    async play(steps, hear = {}) { on = hear; for (const [what, ...given] of steps) await DO[what](...given); round = null; hoop() },
  }
  new ResizeObserver(hoop).observe(root)
  return me.show({ site, html, tint })
}
