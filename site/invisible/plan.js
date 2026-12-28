// What is on the laptop: the plan of a shared garden, on which somebody goes on with their work (their pointer moves trees), and the list that
// the invisible windows fill, on the right. plan(words) → { el, tick(seconds), list(title, names), put(i, words, gone), end(html, best), clear() }
const TREES = [[96, 150, 30], [168, 118, 24], [92, 236, 26], [330, 92, 28], [404, 128, 22], [452, 84, 30]], FREE = [[208, 196], [292, 178], [146, 330], [216, 346], [232, 108], [60, 330]]
const leaves = r => { const n = Math.round(r / 2.2); return Array.from({ length: n }, (_, i) => { const a = i / n * 2 * Math.PI, k = i % 2 ? .82 : .6; return `M${(Math.cos(a) * r * .16).toFixed(1)} ${(Math.sin(a) * r * .16).toFixed(1)}L${(Math.cos(a + .16) * r * k).toFixed(1)} ${(Math.sin(a + .16) * r * k).toFixed(1)}` }).join('') }
const tree = ([x, y, r], i) => `<g class="tree" transform="translate(${x} ${y})"><circle r="${r}" cx="4" cy="6" class="shade"/><circle r="${r}" class="crown c${i % 3}"/><path d="${leaves(r)}"/><circle r="2.4" class="heart"/></g>`
const rowsOf = (x, y, w, n, k) => Array.from({ length: n }, (_, i) => `<path class="crop k${(i + k) % 3}" d="M${x + 8} ${y + 11 + i * 13}h${w - 16}"/>`).join('')

/** The list that comes over the work, on the right of any screen: board(el) → { list(title, names), spot(i), put(i, words, gone), end(html, best), clear() } */
export function board(el) {
  const got = document.createElement('div'); got.className = 'got'; got.innerHTML = '<h3></h3><ol></ol><p></p>'; el.append(got); const [h3, ol, p] = got.children
  return {
    list(title, names) { h3.textContent = title; ol.innerHTML = names.map(s => `<li><span>${s}</span><b></b></li>`).join(''); p.innerHTML = ''; got.className = 'got on' },
    spot: i => ol.children[i].lastElementChild,
    put(i, words, gone) { const li = ol.children[i]; li.lastElementChild.textContent = words; li.className = gone ? 'in gone' : 'in' },
    end(html, best) { p.innerHTML = html; got.classList.add('done'); ol.children[best]?.classList.add('best') },
    clear() { got.className = 'got' },
  }
}
export function plan(w) {
  const el = document.createElement('section'); el.className = 'plan'; el.setAttribute('aria-label', w.laptop)
  el.innerHTML = `<header><b>${w.garden}</b><span>${w.scale}</span></header><svg viewBox="0 0 760 421" aria-hidden="true"><g class="grid">${Array.from({ length: 18 }, (_, i) => `<path d="M${i * 44} 0V421"/>`).join('')}${Array.from({ length: 10 }, (_, i) => `<path d="M0 ${i * 44}H760"/>`).join('')}</g>
  <path class="way" d="M-10 292C90 268 176 282 262 286S420 262 520 286 690 300 770 284"/><path class="way thin" d="M264 286C270 226 262 170 266 -10"/><path class="water" d="M330 182c34-20 88-14 100 14s-18 50-56 48-78-42-44-62z"/>
  ${[[34, 28, 92, 66, 4, 0], [142, 22, 92, 66, 4, 1], [300, 316, 104, 80, 5, 2], [420, 316, 104, 80, 5, 0]].map(([x, y, a, b, n, k]) => `<rect class="bed" x="${x}" y="${y}" width="${a}" height="${b}" rx="5"/>${rowsOf(x, y, a, n, k)}`).join('')}
  <g class="house"><path d="M560 34h148v112H560z"/><path d="M560 34l148 112M708 34L560 146"/></g><path class="size" d="M36 398h88M36 392v12M124 392v12"/><text x="80" y="388">5 m</text>${TREES.map(tree).join('')}</svg>
  <svg class="theirs" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 2l15 11.500-6.800.900 4 7.300-3.200 1.700-3.900-7.300L4 21z"/></svg>`
  const hand = el.querySelector('.theirs'), trees = [...el.querySelectorAll('.tree')], at = TREES.map(t => [t[0], t[1]]), free = FREE.map(f => [...f]), order = [1, 0, 3, 2] /* (the list, on the right, never covers their hand) */
  let t = 0, n = 0, from = [300, 250], to = at[order[0]], held = false, rest = .6
  const ease = k => k < .5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2, show = ([x, y]) => { hand.style.transform = `translate(${x - 4}px,${y + 52}px)` }
  show(from)
  return {
    el,
    /** Their work never waits: one tree after the other, taken and put somewhere else. */
    tick(h) {
      if (rest > 0) { rest -= h; return } const i = order[n % order.length]; t = Math.min(1, t + h / (held ? 1.5 : 1.05)); const k = ease(t), x = from[0] + (to[0] - from[0]) * k, y = from[1] + (to[1] - from[1]) * k - Math.sin(Math.PI * k) * 14; show([x, y])
      if (held) { at[i] = [x, y]; trees[i].setAttribute('transform', `translate(${x.toFixed(1)} ${(y - Math.sin(Math.PI * k) * 5).toFixed(1)})`) }
      if (t < 1) return; t = 0; from = [x, y]; if (held) { held = false; n++; trees[i].classList.remove('held'); to = at[order[n % order.length]]; rest = .7 } else { held = true; trees[i].classList.add('held'); trees[i].parentNode.append(trees[i]); const spot = free.shift(); free.push([...at[i]]); to = spot; rest = .22 }
    },
    ...board(el),
  }
}
