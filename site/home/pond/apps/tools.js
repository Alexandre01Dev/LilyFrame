// What the six applications share: a few numbers, colours, icons, and four friends.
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

// ---- four friends: a moon, a pebble, an orange, a paper boat
const slices = Array.from({ length: 7 }, (_, i) => { const a = i / 7 * 2 * PI, p = (t, r) => `${(50 + sin(t) * r).toFixed(1)} ${(50 - cos(t) * r).toFixed(1)}`; return `M${p(a, 5)}L${p(a - .34, 22.5)}A22.5 22.5 0 0 1 ${p(a + .34, 22.5)}Z` }).join('')
const FACES = {
  nour: '<circle cx="50" cy="50" r="31" fill="#FFE08A"/><circle cx="39" cy="41" r="6.5" fill="#EFBF4F"/><circle cx="60" cy="56" r="8.5" fill="#EFBF4F"/><circle cx="41" cy="64" r="4.5" fill="#EFBF4F"/>',
  basile: '<path fill="#F6F2E8" d="M18 57C18 39 36 29 55 30C73 31 83 44 82 57C81 70 65 74 48 74C32 74 18 71 18 57Z"/><path fill="#CBC1AB" d="M22 47Q48 37 78 45L81 53Q49 45 19 56Z"/>',
  ines: `<circle cx="50" cy="50" r="32" fill="#FF6A13"/><circle cx="50" cy="50" r="27.5" fill="#FFF3DA"/><path fill="#FF8F2E" d="${slices}"/>`,
  you: '<path fill="#fff" d="M50 20L72 57H28Z"/><path fill="#FFD0C9" d="M50 20V57H28Z"/><path fill="#fff" d="M12 57H88L72 80H28Z"/>',
}
export const face = who => `<svg class="face" viewBox="0 0 100 100" aria-hidden="true">${FACES[who]}</svg>`
export const HULL = '<path fill="#FFC42B" d="M144 40V110H104Z"/><path fill="#fff" d="M155 22L213 110H155Z"/><path fill="#EF4A31" d="M82 118H224L200 150H106Z"/>'
