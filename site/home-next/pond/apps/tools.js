// What the six applications share: a few numbers, colours, icons, and the frogs of the chat.
export const { PI, sin, cos, min, max, round, floor, atan2 } = Math, clamp = (v, a, b) => max(a, min(b, v)), mix = (a, b, t) => a + (b - a) * t
export const $ = (s, e) => e.querySelector(s), $$ = (s, e) => [...e.querySelectorAll(s)], calm = matchMedia('(prefers-reduced-motion: reduce)').matches
export const rgb = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16)), blend = (a, b, t) => { const B = rgb(b); return '#' + rgb(a).map((v, i) => round(mix(v, B[i], t)).toString(16).padStart(2, '0')).join('') }
/** The colour of `v` on a scale of [value, colour]. */
export const shade = (S, v) => { let i = 1; while (i < S.length - 1 && v > S[i][0]) i++; const [a, A] = S[i - 1], [b, B] = S[i]; return blend(A, B, clamp((v - a) / (b - a), 0, 1)) }
export const number = (v, lang, low = 1, high = low) => v.toLocaleString(lang === 'fr' ? 'fr-FR' : 'en-GB', { minimumFractionDigits: low, maximumFractionDigits: high }), clock = h => { const m = round(h * 60) % 1440; return `${String(floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}` }
/** Goes from some numbers to others, quick then slow; gives what stops it. */
export const glide = (from, to, ms, draw) => { const t0 = performance.now(); let id = 0; const go = now => { const t = calm ? 1 : clamp((now - t0) / ms, 0, 1), k = 1 - (1 - t) ** 3; draw(from.map((v, i) => mix(v, to[i], k))); if (t < 1) id = requestAnimationFrame(go) }; id = requestAnimationFrame(go); return () => cancelAnimationFrame(id) }
/** An icon: `d` is what is drawn in a square of 24. */
export const line = d => `<svg viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`

// ---- the friends: Froglet's mascot, its own paths (froglet-identite/mascotte/01-debout.svg), told apart by one flat thing each
const HEAD = 'M102.3 292C111.4 236.1 123.2 181.5 137.1 128.5C143.9 102.7 166.9 84.5 193.6 83.8L568.4 74C577.7 73.8 586.2 79.4 589.5 88.1C592.9 96.8 590.4 106.7 583.3 112.7C512 172 343.7 238.9 215.4 283.7C189.4 292.7 178 302 170 324C152 350 106.3 336 102.3 292Z'
const petals = Array.from({ length: 6 }, (_, i) => `<path transform="rotate(${i * 60})" d="M0 0Q15-10 0-22Q-15-10 0 0"/>`).join('')
/** A water lily seen from above, around 0 0. */
export const flower = `<g fill="#F78BB6">${petals}</g><circle r="6" fill="#FFD25A"/>`
const GREEN = '#86C440', HAS = {
  lily: [GREEN, `<g transform="translate(168 108) scale(3.6)">${flower}</g>`],
  moss: ['#6FAE33', '<path fill="#B9E37A" d="M112 206A33 33 0 0 1 106 146A35 35 0 0 1 138 88A36 36 0 0 1 206 64A30 30 0 0 1 214 116Q160 122 146 190A30 30 0 0 1 112 206Z"/>'],
  dew: [GREEN, '<path fill="#6CC5E8" d="M172 6Q214 66 214 98A42 42 0 0 1 130 98Q130 66 172 6Z"/>'],
  mint: ['#35C2AE', ''], you: [GREEN, ''],
}
const head = who => `<path fill="${HAS[who][0]}" d="${HEAD}"/><circle cx="282" cy="104" r="62" fill="#FFD25A"/><rect x="272" y="78" width="54" height="54" rx="9" fill="#173D2B"/><circle cx="312" cy="92" r="8.8" fill="#fff"/>${HAS[who][1]}`
const FRIENDS = Object.keys(HAS)
/** The paw of one of them, which takes something at 72 0 and whose arm goes far to the right; a band at the wrist, or another green, says whose it is. Filled, never stroked: Chrome gets the width of a stroke wrong on the tilted telephone. */
const PAWS = [['#86C440', '#4A8420', '#F78BB6'], ['#86C440', '#4A8420', ''], ['#35C2AE', '#0B5F54', ''], ['#6FAE33', '#37651A', '']], FINGERS = [[78, -22, -6], [66, -8, 0], [66, 8, 0], [78, 22, 6]]
export const hand = i => {
  const [skin, edge, band] = PAWS[i % 4], dot = (x, y, r) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`
  const paw = (c, r) => `<path fill="${c}" stroke="none" d="${FINGERS.map(([x, y, Y]) => { const l = Math.hypot(108 - x, Y - y), a = (y - Y) / l * r, b = (108 - x) / l * r; return `${dot(x, y, r + 3)}M${x + a} ${y + b}L${108 + a} ${Y + b}L${108 - a} ${Y - b}L${x - a} ${y - b}Z${dot(108, Y, r)}M108 ${Y + r}H420V${Y - r}H108Z` }).join('')}"/>`
  return `<g class="hand">${paw(edge, 5.5)}${paw(skin, 4)}${band && `<path fill="${band}" stroke="none" d="M138-10H146V10H138Z"/>`}</g>`
}
const FACES = Object.fromEntries(FRIENDS.map(who => [who, `<circle cx="50" cy="50" r="34" fill="#F8FBF2"/><g transform="translate(8.6 27.6) scale(.119)">${head(who)}</g>`]))
export const face = who => `<svg class="face" viewBox="0 0 100 100" aria-hidden="true">${FACES[who]}</svg>`
export const HULL = '<path fill="#FFC42B" d="M144 40V110H104Z"/><path fill="#fff" d="M155 22L213 110H155Z"/><path fill="#EF4A31" d="M82 118H224L200 150H106Z"/>'
