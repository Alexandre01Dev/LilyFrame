// worker.js: the film painted, and exported, beside the page: whatever it takes, the page stays free (motion.js uses it at the level 'still').
//   in:  { start, score, canvas, faces }  { write }  { show: n }  { play: n }  { stop }  { film }      out: { at: n }  { end }  { lit: n }  { made: Blob | null, wrong }
import { film } from './film.js'
import { COUNT, RATE } from './score.js'
import { able, exporting } from '../export.js'
let story = null, c = null, canvas = null, going = 0, wanted = -1
const paint = n => { c.setTransform(1, 0, 0, 1, 0, 0); story.paint(c, n, canvas.width) }
self.onmessage = async ({ data: m }) => {
  if (m.start) { canvas = m.canvas; c = canvas.getContext('2d', { alpha: false }); await Promise.all(m.faces.map(([weight, url]) => { const f = new FontFace('Fira', `url(${url})`, { weight }); self.fonts.add(f); return f.load().catch(() => {}) })); story = film(m.score); await story.ready; if (wanted >= 0) paint(wanted) }
  if (m.write) { if (story) story.write(m.write) }
  if (m.stop) { going++; return }
  if (m.show !== undefined) { going++; wanted = m.show; if (story) paint(wanted) }
  if (m.play !== undefined) { const mine = ++going, from = performance.now() - m.play / RATE * 1000; let before = -1; while (mine === going) { const n = Math.min(COUNT - 1, Math.floor((performance.now() - from) / 1000 * RATE)); if (n !== before && story) { paint(n); if (n % 6 === 0 || n === COUNT - 1 || n - before > 5) postMessage({ at: n }); before = n } if (n >= COUNT - 1) { postMessage({ end: true }); break } await new Promise(r => setTimeout(r, 8)) } }
  if (m.film) { try { const how = await able(); postMessage({ made: how && await exporting(story, how, { lit: n => postMessage({ lit: n }) }) }) } catch (e) { postMessage({ made: null, wrong: e.message }) } }
}
