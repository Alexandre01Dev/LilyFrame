// The ropes: one for each thing measured, tied to a post on each side. The paper sign slides to the side of the one that takes less;
// what is not measured hangs loose.
import { CHAT, NAMES, known, amount, gap as less } from './data.js'
const WORDS = {
  en: { title: 'Which one takes less?', lead: 'The same small chat on both sides. On each rope, the sign goes to the one that takes less. The farther from the middle, the smaller it is beside the other.', rows: { memory: 'Memory', graphics: 'Graphics', disk: 'Disk', opening: 'Opening', answer: 'Response time' }, soon: 'Being measured', less: 'less', even: 'almost the same', same: 'the same', wins: (n, l) => `${n} takes less: ${l.join(', ')}.`,
    note: '27\u00a0December\u00a02026, M1\u00a0Pro Mac, macOS\u00a027, window open, ten seconds at rest, five runs. Graphics are part of the memory.', v8: 'On the left, LilyFrame Unbound, with V8 and without Node.', by: { electron: 'Electron\u00a044, taken from an installed app.', tauri: 'Tauri\u00a02.12, with the three WebKit processes that macOS starts for it.', cef: 'CEF\u00a0127, of 2024: a recent version may weigh something else.' } },
  fr: { title: 'Qui prend le moins\u00a0?', lead: 'Le même petit chat des deux côtés. Sur chaque corde, la pancarte va vers celui qui prend le moins. Plus elle est loin du milieu, plus il est petit à côté de l’autre.', rows: { memory: 'Mémoire', graphics: 'Graphismes', disk: 'Disque', opening: 'Ouverture', answer: 'Temps de réponse' }, soon: 'Mesure en cours', less: 'de moins', even: 'presque autant', same: 'autant', wins: (n, l) => `${n} prend le moins\u00a0: ${l.join(', ')}.`,
    note: '27\u00a0décembre\u00a02026, Mac M1\u00a0Pro, macOS\u00a027, fenêtre ouverte, dix secondes au repos, cinq essais. Les graphismes font partie de la mémoire.', v8: 'À gauche, LilyFrame Unbound, avec V8 et sans Node.', by: { electron: 'Electron\u00a044, repris d’une app installée.', tauri: 'Tauri\u00a02.12, avec les trois processus de WebKit que macOS lance pour lui.', cef: 'CEF\u00a0127, de 2024\u00a0: une version récente peut peser autrement.' } },
}
const KEYS = Object.keys(WORDS.en.rows), FAR = Math.log2(26)

export function ropes(root, { lang, calm }) {
const t = WORDS[lang], $ = s => root.querySelector(s); let chosen = {}
root.innerHTML = `<div class="words"><h1>${t.title}</h1><p>${t.lead}</p></div><ul class="ropes"></ul><p class="marks" aria-hidden="true">${t.same}</p><p class="measured"></p><p class="aloud" aria-live="polite"></p>`
const list = $('.ropes'); list.innerHTML = '<i aria-hidden="true"></i>' + KEYS.map(k => `<li data-k="${k}"><h2>${t.rows[k]}</h2><b></b><div class="span"><em></em><p class="sign tied"><b></b><span></span></p><svg class="rope" aria-hidden="true"><path/><path/><path/></svg></div><b></b></li>`).join('')
const rows = KEYS.map(k => { const e = list.querySelector(`[data-k=${k}]`), [, ours, span, theirs] = e.children; return { k, e, ours, theirs, span, word: span.children[0], sign: span.children[1], gap: span.querySelector('.sign b'), under: span.querySelector('.sign span'), lines: [...span.querySelectorAll('path')], x: 0, loose: 1, to: { x: 0, loose: 1 }, from: { x: 0, loose: 1 } } })

/** Where each sign goes: on each side of the middle, as far as it is times less (a doubling is always the same step). Under 1 MB apart, five runs do not
 *  tell one from the other: the sign has no point and stays in the middle. */
const aim = () => {
  const a = CHAT[chosen.ours], b = CHAT[chosen.rival]
  for (const r of rows) {
    const u = a[r.k], v = b[r.k], both = known(u) && known(v), gap = both ? Math.round(Math.abs(u - v) * 10) / 10 : 0, even = both && gap < 1; r.even = even; r.from = { x: r.x, loose: r.loose }; r.to = both ? { x: even ? 0 : Math.log2(u / v) / FAR, loose: 0 } : { x: r.x * .4, loose: 1 }
    r.ours.textContent = known(u) ? amount(r.k, u, lang) : ''; r.theirs.textContent = known(v) ? amount(r.k, v, lang) : ''; r.ours.classList.toggle('least', both && (even || u < v)); r.theirs.classList.toggle('least', both && (even || v < u))
    r.sign.hidden = !both; r.sign.classList.toggle('back', r.to.x > 0); r.sign.classList.toggle('even', even); r.word.textContent = both ? '' : t.soon
    if (both) { r.gap.textContent = even ? gap === 0 ? t.same : t.even : less(r.k, u, v, lang); r.under.textContent = even ? '' : t.less }
  }
  $('.measured').textContent = [t.note, chosen.ours === 'unbound' && t.v8, t.by[chosen.rival]].filter(Boolean).join(' ')
}
const tell = () => { const won = n => rows.filter(r => !r.to.loose && (n ? r.to.x > 0 : r.to.x < 0)).map(r => t.rows[r.k].toLowerCase()), l = [chosen.ours, chosen.rival].map((n, i) => won(i).length ? t.wins(NAMES[n], won(i)) : '').concat(rows.filter(r => r.even).map(r => `${t.rows[r.k]}${lang === 'fr' ? '\u00a0' : ''}: ${t.even}.`)).join(' '); $('.aloud').textContent = l.trim() || t.by[chosen.rival] }

const draw = r => {
  const W = r.span.clientWidth, y0 = 17, half = W / 2 - 68, x = W / 2 + r.x * half, sag = 34 * r.loose, dip = 5 * (1 - r.loose), at = X => { const s = X / W, k = X < x ? X / x : (W - X) / (W - x); return y0 + sag * 4 * s * (1 - s) + dip * k ** 1.6 }
  let d = `M-14 ${y0}`; for (let i = 0; i <= 40; i++) { const X = W * i / 40; d += `L${X.toFixed(1)} ${at(X).toFixed(1)}` } d += `L${W + 14} ${y0}`
  // two turns round each post
  for (const p of [-17, W + 1]) for (const o of [-8, 8]) d += `M${p} ${y0 + o - 2}L${p + 16} ${y0 + o + 2}`
  // the strands, across the rope
  let s = ''; for (let X = -11; X < W + 12; X += 6.5) { const y = X < 0 || X > W ? y0 : at(X); s += `M${(X - 2.2).toFixed(1)} ${(y + 2.9).toFixed(1)}l4.4 -5.8` }
  r.lines.forEach((l, i) => l.setAttribute('d', i === 2 ? s : d)); r.sign.style.setProperty('--x', x.toFixed(1) + 'px'); r.sign.style.setProperty('--y', (at(x) + 3).toFixed(1) + 'px')
}
let since = 0, raf = 0
const ease = k => 1 - (1 - k) ** 3, step = now => { raf = 0; since ||= now; let going = false; rows.forEach((r, i) => { const k = calm ? 1 : Math.max(0, Math.min(1, (now - since - i * 45) / 620)), e = ease(k); r.x = r.from.x + (r.to.x - r.from.x) * e; r.loose = r.from.loose + (r.to.loose - r.from.loose) * e; if (k < 1) going = true; draw(r) }); if (going) raf = requestAnimationFrame(step) }
const go = () => { aim(); since = 0; cancelAnimationFrame(raf); raf = requestAnimationFrame(step) }
new ResizeObserver(() => rows.forEach(draw)).observe(list)
// the first time, the ropes tighten when they come into sight
let seen = false; new IntersectionObserver((l, o) => { if (l[0].isIntersecting) { o.disconnect(); seen = true; go() } }, { threshold: .3 }).observe(list)
return next => { const first = !chosen.ours; chosen = next; if (seen) go(); else { aim(); rows.forEach(draw) } if (!first) tell() }
}
