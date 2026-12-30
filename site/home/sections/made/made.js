// This site is made with what it speaks of: the pink button of the first screen, as it is written, as frog compiles it, then as the browser receives it.
// Nothing here is written for the occasion: facts.js is taken from the files of the page by tools/made.mjs, each time the top of the page is compiled.
import { choice } from '../../../design/choice/choice.js'
import { FACTS } from './facts.js'
import { strings } from './words.js'

const GAP = '<em> … </em>', safe = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c])
const MARKS = /(\/\/[^\n]*)|("(?:[^"\\\n]|\\.)*")|(<\/?[A-Za-z]\w*|\/>)|\b(export|fun|return|const|let|if|else|style|variant|true|false)\b|(#[0-9A-Fa-f]{3,8}\b)/g, KINDS = ['off', 'str', 'tag', 'key', 'str']
const colour = s => { let out = '', at = 0; for (const m of s.matchAll(MARKS)) { const k = m.slice(1).findIndex(Boolean); out += safe(s.slice(at, m.index)) + `<i class="${KINDS[k]}">${safe(m[0])}</i>`; at = m.index + m[0].length } return out + safe(s.slice(at)) }

export function made(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, calm = matchMedia('(prefers-reduced-motion:reduce)').matches || document.documentElement.dataset.level === 'still', F = FACTS, number = v => v.toLocaleString(lang)
  const found = html => html.replaceAll(t.button, `<mark>${t.button}</mark>`), file = (name, code) => `<div><p>${name}</p><pre>${found(colour(code))}</pre></div>`, size = n => `${number(Math.round(n / 1000))} ${t.unit}`
  const figures = [number(F.lines), size(F.js), size(F.packed)].map((n, i) => t.says[i](n)), own = s => `<b>${found(safe(s))}</b>`
  root.classList.add('made')
  root.innerHTML = `<div class="words"><h2>${t.title} <small>${t.under}</small></h2><p class="lead">${t.lead}</p><p class="links"><a href="../web/?lang=${lang}">${t.web}</a> <a href="../froglet/?lang=${lang}">${t.froglet}</a></p></div>
  <div class="panel" data-stage="0"><div class="drawn"><span>${t.drawn}</span><a href="#start">${t.button}</a></div><div class="sheets">
    <div class="sheet source">${file('first.fletx', F.first)}${file('button.fletx', F.makes)}${file('button.moss', F.worn)}</div>
    <div class="sheet output" aria-hidden="true"><p>main.js, main.css${t.cut}</p><pre>${safe(F.around[0])}${own(F.call)}${safe(F.around[1].slice(0, 640))}${GAP}${own(F.maker)}${GAP}${own(F.face)}${GAP}${own(F.rules)}${GAP}${safe(F.around[1].slice(640))}</pre></div>
    <div class="sheet packed" aria-hidden="true"><p>main.js.gz</p><div class="bytes"><canvas></canvas></div><small>${t.bytes}</small></div></div></div>
  <div class="stages" role="radiogroup" aria-label="${t.stages}">${t.parts.map((n, i) => `<button type="button" role="radio" data-v="${i}" aria-checked="${!i}"><i>${i + 1}</i><span>${n}</span><b>${figures[i]}</b><small>${t.of[i]}</small></button>`).join('')}</div>
  <div class="small"><p>${t.note}</p></div>`
  const $ = s => root.querySelector(s), panel = $('.panel'), sheets = [...root.querySelectorAll('.sheet')], stages = $('.stages'), canvas = $('canvas'), wall = $('.output pre'); let waits = []

  // the bytes themselves, one square each
  const bytes = Uint8Array.from(atob(F.bytes), c => c.charCodeAt(0)), shades = ['#17414A', '#1D5A58', '#2A7D50', '#358F5D', '#4FB36B', '#7ED99A', '#B9EBC6', '#F78BB6']
  const draw = () => { const w = canvas.clientWidth, h = canvas.clientHeight; if (!w || !h) return; const D = Math.min(3, devicePixelRatio || 1), pen = canvas.getContext('2d'); canvas.width = Math.round(w * D); canvas.height = Math.round(h * D)
    const cell = Math.max(4, Math.floor(11 * D)), gap = Math.max(1, Math.round(cell * .2)), across = Math.floor((canvas.width + gap) / cell), down = Math.floor((canvas.height + gap) / cell); for (let i = 0; i < Math.min(bytes.length, across * down); i++) { pen.fillStyle = shades[bytes[i] >> 5]; pen.fillRect(i % across * cell, (i / across | 0) * cell, cell - gap, cell - gap) } }
  // the generated code is one long line: it is shown from where the button is
  const aim = () => { const b = wall.querySelector('b'); if (b) wall.scrollTop = b.offsetTop - wall.clientHeight * .2 }
  const show = v => { panel.dataset.stage = v; sheets.forEach((e, i) => { e.classList.toggle('past', i < v); e.inert = i !== +v }) ; if (+v === 1) aim(); if (+v === 2) draw() }
  const stop = () => { waits.forEach(clearTimeout); waits = [] }
  choice(stages, v => { stop(); show(v) }, '0'); show(0); stages.addEventListener('pointerdown', stop); panel.addEventListener('pointerdown', stop)
  new ResizeObserver(() => { draw(); aim() }).observe(panel)
  const go = v => { for (const b of stages.children) { b.setAttribute('aria-checked', b.dataset.v === String(v)); b.tabIndex = b.dataset.v === String(v) ? 0 : -1 } show(v) }
  if (!calm) new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); waits = [setTimeout(() => go(1), 2600), setTimeout(() => go(2), 5600)] }, { threshold: .6 }).observe(panel)
  return {}
}
