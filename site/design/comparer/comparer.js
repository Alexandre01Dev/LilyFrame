// Compare: the ropes. What was measured, and nothing else: measures/comparer-donnees.md (27 December 2026).
import { choice } from '../choice/choice.js'
const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', calm = matchMedia('(prefers-reduced-motion: reduce)').matches, $ = s => document.querySelector(s)
// memory and its share for graphics in MB of 1,048,576 bytes, disk in MB of a million bytes. null: not measured
const APPS = {
  froglet: { name: 'LilyFrame', memory: 28.6, graphics: 7.5, disk: 26.4, processes: 1 }, unbound: { name: 'LilyFrame Unbound', memory: 33.6, graphics: 7.4, disk: 76.6, processes: 1 },
  electron: { name: 'Electron', memory: 92.6, graphics: 6.9, disk: 300.6, processes: 4 }, tauri: { name: 'Tauri', memory: 62.6, graphics: 7.9, disk: 3.2, processes: 4 }, cef: { name: 'CEF' },
}
const t = {
  en: { rows: { memory: 'Memory', graphics: 'Graphics', disk: 'Disk', processes: 'Processes', opening: 'Opening', answer: 'Response time' }, soon: 'Being measured', absent: 'Not measured', less: 'less', fewer: 'fewer', mb: '\u00a0MB', times: n => n === 1 ? 'the same' : `${n} times less`, wins: (n, l) => `${n} takes less: ${l.join(', ')}.`,
    note: { electron: 'Measured on 27\u00a0December\u00a02026 on an M1\u00a0Pro Mac, macOS\u00a027, window open, ten seconds at rest, five runs. Graphics are part of the memory. Electron\u00a044, taken from an installed app.', tauri: 'Measured on 27\u00a0December\u00a02026 on an M1\u00a0Pro Mac, macOS\u00a027, window open, ten seconds at rest, five runs. Graphics are part of the memory. Tauri\u00a02.12, weighed in a second series; the three WebKit processes that macOS starts for it are counted.', cef: 'CEF has not been measured yet. Its ropes hang loose until it is.' } },
  fr: { rows: { memory: 'Mémoire', graphics: 'Graphismes', disk: 'Disque', processes: 'Processus', opening: 'Ouverture', answer: 'Temps de réponse' }, soon: 'Mesure en cours', absent: 'Pas mesuré', less: 'de moins', fewer: 'de moins', mb: '\u00a0Mo', times: n => n === 1 ? 'autant' : `${n} fois moins`, wins: (n, l) => `${n} prend le moins\u00a0: ${l.join(', ')}.`,
    note: { electron: 'Mesuré le 27\u00a0décembre\u00a02026 sur un Mac M1\u00a0Pro, macOS\u00a027, fenêtre ouverte, dix secondes au repos, cinq essais. Les graphismes font partie de la mémoire. Electron\u00a044, repris d’une app installée.', tauri: 'Mesuré le 27\u00a0décembre\u00a02026 sur un Mac M1\u00a0Pro, macOS\u00a027, fenêtre ouverte, dix secondes au repos, cinq essais. Les graphismes font partie de la mémoire. Tauri\u00a02.12, pesé dans une seconde série\u00a0; les trois processus de WebKit que macOS lance pour lui sont comptés.', cef: 'CEF n’a pas encore été mesuré. Ses cordes pendent en attendant.' } },
}[lang]
document.title = lang === 'fr' ? 'Comparer' : 'Compare'
const WHOLE = { processes: true }, KEYS = Object.keys(t.rows), FAR = Math.log2(26), chosen = { ours: 'froglet', rival: 'electron' }
const say = (k, v) => WHOLE[k] ? String(v) : v.toLocaleString(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + t.mb

const list = $('.ropes'); list.innerHTML = '<i aria-hidden="true"></i>' + KEYS.map(k => `<li data-k="${k}"><h2>${t.rows[k]}</h2><b></b><div class="span"><em></em><p class="sign tied"><b></b><span>${WHOLE[k] ? t.fewer : t.less}</span></p><svg class="rope" aria-hidden="true"><path/><path/><path/></svg></div><b></b></li>`).join('')
const rows = KEYS.map(k => { const e = list.querySelector(`[data-k=${k}]`), [, ours, span, theirs] = e.children; return { k, e, ours, theirs, span, word: span.children[0], sign: span.children[1], gap: span.querySelector('.sign b'), lines: [...span.querySelectorAll('path')], x: 0, loose: 1, to: { x: 0, loose: 1 }, from: { x: 0, loose: 1 } } })

/** Where each sign goes: on each side of the middle, as far as it is times less (a doubling is always the same step). */
const aim = () => {
  const a = APPS[chosen.ours], b = APPS[chosen.rival]
  for (const r of rows) {
    const u = a[r.k], v = b[r.k], both = u !== undefined && v !== undefined, gap = both ? Math.round(Math.abs(u - v) * 10) / 10 : 0; r.from = { x: r.x, loose: r.loose }; r.to = both ? { x: Math.log2(u / v) / FAR, loose: 0 } : { x: r.x * .4, loose: 1 }
    r.ours.textContent = u === undefined ? '' : say(r.k, u); r.theirs.textContent = v === undefined ? '' : say(r.k, v); r.ours.classList.toggle('least', both && u < v); r.theirs.classList.toggle('least', both && v < u)
    r.sign.hidden = !both; r.sign.classList.toggle('back', r.to.x > 0); r.word.textContent = both ? '' : r.k === 'opening' || r.k === 'answer' ? chosen.rival === 'cef' ? t.absent : t.soon : t.absent
    if (both) r.gap.textContent = (WHOLE[r.k] ? String(gap) : gap.toLocaleString(lang) + t.mb)
  }
  $('.pull .measured').textContent = t.note[chosen.rival]
}
const tell = () => { const won = n => rows.filter(r => !r.to.loose && (n ? r.to.x > 0 : r.to.x < 0)).map(r => t.rows[r.k].toLowerCase()), l = [chosen.ours, chosen.rival].map((n, i) => won(i).length ? t.wins(APPS[n].name, won(i)) : '').join(' '); $('.pull .aloud').textContent = l.trim() || t.note.cef }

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
const marks = () => { const W = $('.marks').clientWidth, half = W / 2 - 68; $('.marks').innerHTML = (W < 500 ? [-16, 1, 16] : [-16, -4, 1, 4, 16]).map(n => `<span style="--at:${(W / 2 + Math.sign(n) * Math.log2(Math.abs(n)) / FAR * half).toFixed(1)}px">${t.times(Math.abs(n))}</span>`).join('') }
for (const e of document.querySelectorAll('.face .choice')) choice(e, v => { chosen[e.dataset.side] = v; go(); tell() })
new ResizeObserver(() => { marks(); rows.forEach(draw) }).observe(list)
marks(); aim(); rows.forEach(draw); new IntersectionObserver((l, o) => { if (l[0].isIntersecting) { o.disconnect(); go() } }, { threshold: .3 }).observe(list)
