// The ropes: what LilyFrame takes less of. Each is two ropes tied together, one from each post, in the colour of its side, and each is as long as what that side
// takes: the knot is in the middle when both take as much. The paper sign hangs there and says the difference.
import { CHAT, NAMES, amount, gap as less, wins } from './data.js'
const WORDS = {
  en: { title: 'The same app, with less memory.', leads: { electron: 'Electron ships the whole of Chromium. LilyFrame draws with its own engine.', cef: 'CEF ships the whole of Chromium. LilyFrame draws with its own engine.', tauri: 'Tauri borrows the web engine of each system. Ours is the same everywhere.' }, rows: { memory: 'Memory', disk: 'On disk', processes: 'Processes' }, less: 'less', one: ['Just one', 'process'], boxed: ['with its engine', 'without an engine'], answer: ['Tauri borrows', 'the Mac’s engine'], same: 'the same',
    note: 'The same small chat on both sides, 27\u00a0December\u00a02026, M1\u00a0Pro Mac, macOS\u00a027, window open, ten seconds at rest, five runs.', v8: 'LilyFrame Unbound with V8.', by: { electron: 'Electron\u00a044.', tauri: 'Tauri\u00a02.12, with the WebKit processes that macOS starts for it.', cef: 'CEF\u00a0127, of 2024.' }, wins: (n, l) => `LilyFrame against ${n}: ${l.join(', ')}.` },
  fr: { title: 'La même app, avec moins de mémoire.', leads: { electron: 'Electron embarque Chromium en entier. LilyFrame dessine avec son propre moteur.', cef: 'CEF embarque Chromium en entier. LilyFrame dessine avec son propre moteur.', tauri: 'Tauri emprunte le moteur web de chaque système. Le nôtre est le même partout.' }, rows: { memory: 'Mémoire', disk: 'Sur le disque', processes: 'Processus' }, less: 'de moins', one: ['Un seul', 'processus'], boxed: ['avec son moteur', 'sans moteur'], answer: ['Tauri emprunte', 'le moteur du Mac'], same: 'autant',
    note: 'Le même petit chat des deux côtés, le 27\u00a0décembre\u00a02026, Mac M1\u00a0Pro, macOS\u00a027, fenêtre ouverte, dix secondes au repos, cinq essais.', v8: 'LilyFrame Unbound avec V8.', by: { electron: 'Electron\u00a044.', tauri: 'Tauri\u00a02.12, avec les processus de WebKit que macOS lance pour lui.', cef: 'CEF\u00a0127, de 2024.' }, wins: (n, l) => `LilyFrame face à ${n}\u00a0: ${l.join(', ')}.` },
}
const KEYS = Object.keys(WORDS.en.rows)

export function ropes(root, { lang, calm }) {
const t = WORDS[lang], $ = s => root.querySelector(s); let chosen = {}
root.innerHTML = `<div class="words"><h1>${t.title}</h1><p class="lead"></p></div><ul class="ropes"></ul><p class="marks" aria-hidden="true">${t.same}</p><p class="measured"></p><p class="aloud" aria-live="polite"></p>`
const list = $('.ropes'); list.innerHTML = '<i aria-hidden="true"></i>' + KEYS.map(k => `<li data-k="${k}"><h2>${t.rows[k]}</h2><b></b><div class="span"><p class="sign tied"><b></b><span></span></p><svg class="rope" aria-hidden="true">${'<path/>'.repeat(7)}</svg></div><b></b></li>`).join('')
const rows = KEYS.map(k => { const e = list.querySelector(`[data-k=${k}]`), [, ours, span, theirs] = e.children; return { k, e, ours, theirs, span, sign: span.children[0], gap: span.querySelector('.sign b'), under: span.querySelector('.sign span'), lines: [...span.querySelectorAll('path')], x: .5, loose: 1, to: { x: .5, loose: 1 }, from: { x: .5, loose: 1 } } })

/** Where each knot goes: our part of what both take together, exactly. A rope is there when it is won. Where we answer a figure of theirs there is no rope: the sign says it. */
const aim = () => {
  const a = CHAT[chosen.ours], b = CHAT[chosen.rival]
  for (const r of rows) {
    const u = a[r.k], v = b[r.k], won = wins(r.k, chosen.ours, chosen.rival), answered = !won && r.k === 'disk', both = [u, v].map((n, i) => amount(r.k, n, lang) + (answered ? `<small>${t.boxed[i]}</small>` : ''))
    r.e.hidden = !won && !answered; r.from = { x: r.x, loose: r.loose }; r.to = won ? { x: u / (u + v), loose: 0 } : { x: .5, loose: answered ? 0 : 1 }; if (r.e.hidden) continue
    r.e.classList.toggle('plain', answered);
    [r.ours.innerHTML, r.theirs.innerHTML] = both; r.sign.classList.toggle('even', answered);
    [r.gap.textContent, r.under.textContent] = answered ? t.answer : r.k === 'processes' && u === 1 ? t.one : [less(r.k, u, v, lang), t.less]
  }
  list.style.setProperty('--ropes', rows.filter(r => !r.e.hidden).length)
  $('.lead').textContent = t.leads[chosen.rival]; $('.measured').textContent = [t.note, chosen.ours === 'unbound' && t.v8, t.by[chosen.rival]].filter(Boolean).join(' ')
}
const tell = () => { $('.aloud').textContent = t.wins(NAMES[chosen.rival], rows.filter(r => !r.e.hidden).map(r => `${t.rows[r.k].toLowerCase()}, ${r.gap.textContent} ${r.under.textContent}`)) }

const draw = r => {
  const W = r.span.clientWidth; if (!W) return
  const wide = W > 500, T = wide ? 15 : 11, y0 = 17, knot = W * r.x, room = 68 * (wide ? 1.3 : 1), x = Math.max(room, Math.min(W - room, knot)), sag = 34 * r.loose, dip = 5 * (1 - r.loose)
  const at = X => { if (X < 0 || X > W) return y0; const s = X / W, k = X < x ? X / x : (W - X) / (W - x); return y0 + sag * 4 * s * (1 - s) + dip * k ** 1.6 }, f = n => n.toFixed(1)
  // one side: from its post to the knot, with two turns round the post; and its strands, across it
  const side = (from, to, post) => {
    let d = `M${f(from)} ${f(at(from))}`; for (let i = 1; i <= 24; i++) { const X = from + (to - from) * i / 24; d += `L${f(X)} ${f(at(X))}` }
    for (const o of [-1, 1]) d += `M${post} ${f(y0 + o * T * .62 - 2)}l16 4`
    let s = ''; const lean = T * .36, tall = T * .4; for (let X = Math.min(from, to) + 4; X < Math.max(from, to) - 2; X += T * .66) s += `M${f(X - lean)} ${f(at(X) + tall)}L${f(X + lean)} ${f(at(X) - tall)}`
    return [d, s]
  }
  const [theirs, b] = side(W + 14, knot, W + 1), [ours, a] = side(-14, knot, -17)
  // (their side, ours over it, the strands, and the twine that ties the two)
  const twine = [-3.6, 3.6].map(o => `M${f(knot + o - 1.5)} ${f(at(knot) - T * .66)}L${f(knot + o + 1.5)} ${f(at(knot) + T * .66)}`).join('')
  ;[theirs, theirs, ours, ours, b, a, twine].forEach((d, i) => r.lines[i].setAttribute('d', d)); r.sign.style.setProperty('--x', f(x) + 'px'); r.sign.style.setProperty('--y', (r.e.classList.contains('plain') ? 9 : f(at(x) + T / 2 - 1.5)) + 'px')
}
let since = 0, raf = 0
const ease = k => 1 - (1 - k) ** 3, step = now => { raf = 0; since ||= now; let going = false; rows.forEach((r, i) => { const k = calm ? 1 : Math.max(0, Math.min(1, (now - since - i * 45) / 620)), e = ease(k); r.x = r.from.x + (r.to.x - r.from.x) * e; r.loose = r.from.loose + (r.to.loose - r.from.loose) * e; if (k < 1) going = true; draw(r) }); if (going) raf = requestAnimationFrame(step) }
const go = () => { aim(); since = 0; cancelAnimationFrame(raf); raf = requestAnimationFrame(step) }
new ResizeObserver(() => rows.forEach(draw)).observe(list)
// the first time, the ropes tighten when they come into sight
let seen = false; new IntersectionObserver((l, o) => { if (l[0].isIntersecting) { o.disconnect(); seen = true; go() } }, { threshold: .3 }).observe(list)
return next => { const first = !chosen.ours; chosen = next; if (seen) go(); else { aim(); rows.forEach(draw) } if (!first) tell() }
}
