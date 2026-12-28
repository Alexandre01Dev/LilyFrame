// The list beside its code. One ticks a task: in the code the lines that work light up, one after the other, and in the app a ring goes round
// what was really drawn again (the page of the app is watched, nothing is guessed).
import { choice } from '../design/choice/choice.js'
import { paint } from '../home/code.js'

const FILES = ['tasks.fletx', 'row.fletx', 'tasks.moss'], STEP = 260
/** What the extract leaves out of each file: the rest is the file, line for line. */
const CUT = {
  'tasks.fletx': [[/^include[^]*?(?=^export)/m, ''], [/^ +state title.*\n/m, ''], [/^ +fun add[^]*?^    }\n\n/m, ''], [/^( +)<h1[^]*?<\/form>\n/m, '$1…\n']],
  'row.fletx': [],
  'tasks.moss': [[/^page \{[^]*?^\}\n\n/m, ''], [/^style page.*\n\nstyle name[^]*?(?=^style row)/m, ''], [/^style label[^]*/m, '']],
}
/** The lines that work, in their order: what is on the line, and its word (see `does`). `add`: only when a task arrives, `toggle`: only for a tick. */
const WORKS = {
  'tasks.fletx': [[/fun toggle/, 'called', 'toggle'], [/fun add/, 'sent', 'add'], [/state tasks/, 'changes'], [/derived left/, 'counts'], [/<Row /, 'row'], [/\{left\}/, 'number']],
  'row.fletx': [[/onChange/, 'ticked', 'toggle'], [/s\.row/, 'row'], [/checked=/, 'box', 'toggle']],
  'tasks.moss': [[/variant done/, 'variant', 'toggle'], [/style row/, 'row', 'add']],
}

// Froglet's colours, with three rules the shared code.js does not have: a tag closed right after a word, `class` in a tag, accents
const colours = (source, file) => file.endsWith('.moss') ? paint(source, 'moss') : paint(source, 'froglet')
  .replace(/<span class="c-op">&lt;<\/span><span class="c-op">\/<\/span>(\w+)/g, '<span class="c-tg">&lt;/$1</span>')
  .replace(/<span class="c-kw">class<\/span>(?=<span class="c-op">=)/g, '<span class="c-at">class</span>')
  .replace(/<span class="c-op">([À-ÿ’…])<\/span>/g, '$1')

/** The ticked row is a new one: the keyboard stays on its box. */
export function hold(frame) {
  const page = frame.contentDocument; let at = -1
  page.addEventListener('change', e => { at = e.target === page.activeElement ? [...page.querySelectorAll('[type=checkbox]')].indexOf(e.target) : -1 }, true)
  new MutationObserver(() => { if (at >= 0 && page.activeElement === page.body) page.querySelectorAll('[type=checkbox]')[at]?.focus({ preventScroll: true }); at = -1 }).observe(page.querySelector('ul'), { childList: true })
}
/** Calls `then` when the app in the frame has drawn its list. */
export const ready = (frame, then, tries = 80) => frame.contentDocument?.querySelector('li') ? then() : tries && setTimeout(() => ready(frame, then, tries - 1), 100)

/** `root`: the section, already in the page. `from`: where the three files are. Gives `pick(file)`. */
export function code(root, { t, from, calm }) {
  const frame = root.querySelector('iframe'), text = root.querySelector('.create-text'), rings = root.querySelector('.create-rings'), tie = root.querySelector('.create-tie path'), all = root.querySelector('.create-tools .link'), said = root.querySelector('.aloud'), files = root.querySelector('.choice')
  let file = FILES[0], full = false, sources, last = null, touched = false

  function show() {
    const source = sources[file].trimEnd(), part = CUT[file].reduce((s, [what, by]) => s.replace(what, by), source).trimEnd()
    text.innerHTML = colours(full ? source : part, file).split('\n').map(l => { const n = l.match(/^ */)[0].length; return `<span class="create-line" style="--in:${n}">${l.slice(n) || ' '}</span>` }).join('')
    text.classList.toggle('create-whole', full); text.scrollTop = 0; all.hidden = part === source; all.textContent = full ? t.part : t.whole
    // only what scrolls is a stop for the keyboard
    if (full) { text.tabIndex = 0; text.setAttribute('role', 'region'); text.setAttribute('aria-label', file) } else for (const a of ['tabindex', 'role', 'aria-label']) text.removeAttribute(a)
    light()
  }

  /** The lines that worked for the last gesture, their words, and the rings. */
  function light() {
    root.classList.remove('create-lit'); if (!last) return
    for (const e of text.querySelectorAll('.create-on')) { e.classList.remove('create-on'); e.querySelector('small')?.remove() }
    const lines = [...text.children]; let n = 0
    for (const [what, word, only] of WORKS[file]) {
      const line = (!only || only === last.why) && lines.find(l => what.test(l.textContent)); if (!line) continue
      line.classList.add('create-on'); line.style.setProperty('--n', n++); line.insertAdjacentHTML('beforeend', `<small>${t.does[word](last)}</small>`)
    }
    root.style.setProperty('--last', n - 1); place(); root.getBoundingClientRect(); root.classList.add('create-lit')
    said.textContent = t.said(last)
  }

  /** The rings on what changed, and the line from the ticked row to the first line that works. */
  function place() {
    if (!last) return
    const at = root.getBoundingClientRect(), app = frame.getBoundingClientRect(), box = e => { const r = e.getBoundingClientRect(); return { x: app.left - at.left + r.left, y: app.top - at.top + r.top, w: r.width, h: r.height } }
    // (a digit has empty room over and under it)
    const shown = [...last.drawn].filter(e => e.isConnected).map(e => { const b = box(e), [x, y] = e.matches('li') ? [5, 5] : [9, -2]; return { x: b.x - x, y: b.y - y, w: b.w + 2 * x, h: b.h + 2 * y } }).filter(b => b.y > app.top - at.top && b.y + b.h < app.bottom - at.top)
    rings.innerHTML = shown.map(b => `<i style="left:${b.x}px;top:${b.y}px;width:${b.w}px;height:${b.h}px"></i>`).join('')
    const first = text.querySelector('.create-on[style*="--n: 0"],.create-on[style*="--n:0"]')?.getBoundingClientRect(), start = last.row?.isConnected && box(last.row)
    const y = first && first.top + Math.min(first.height, 20) / 2 - at.top, right = app.right - at.left, left = first && first.left - at.left - 10
    tie.setAttribute('d', first && start && left > right && y < text.getBoundingClientRect().bottom - at.top ? `M${start.x + start.w + 5} ${start.y + start.h / 2}H${right + 14}L${left - 22} ${y}H${left}` : '')
  }

  /** From here on the app is watched: a gesture says why, the changes of its page say what was drawn. */
  function watch() {
    const page = frame.contentDocument
    let why = null, drawn = new Set, clock = 0
    page.addEventListener('change', e => { if (e.target.type === 'checkbox') { why = 'toggle'; touched ||= e.isTrusted } }, true)
    page.addEventListener('submit', () => { why = 'add'; touched = true }, true)
    new MutationObserver(l => {
      if (!why) return
      for (const m of l) for (const e of m.type === 'childList' && m.target.matches?.('ul') ? m.addedNodes : [m.target]) { const el = e.nodeType === 1 ? e : e.parentElement, part = el?.closest('li') ?? el?.closest('b'); if (part) drawn.add(part) }
      clearTimeout(clock); clock = setTimeout(() => {
        const row = [...drawn].find(e => e.matches('li')) // (frog makes the ticked row anew: the box one clicked is gone)
        last = { why, row, drawn, done: !!row?.querySelector(':checked'), left: page.querySelector('p b').textContent }; why = null; drawn = new Set; light()
      }, 30)
    }).observe(page.body, { attributes: true, childList: true, characterData: true, subtree: true })
    page.addEventListener('scroll', place, true)
    // once, on arrival, the list ticks a task by itself, unless the visitor has done it
    const show = () => { if (!touched) page.querySelector('input[type=checkbox]:not(:checked)')?.click() }
    if (calm) show(); else new IntersectionObserver((l, eye) => { if (!l.some(e => e.isIntersecting)) return; eye.disconnect(); setTimeout(show, 700) }, { threshold: .8 }).observe(frame)
  }

  const pick = v => { file = v; full = false; if (sources) show() }
  choice(files, pick)
  all.addEventListener('click', () => { full = !full; show() })
  Promise.all(FILES.map(f => fetch(new URL(f, from)).then(r => r.ok ? r.text() : Promise.reject(new Error(`${f}: ${r.status}`))))).then(l => {
    sources = Object.fromEntries(FILES.map((f, i) => [f, l[i]])); show()
    ready(frame, watch)
    new ResizeObserver(place).observe(root); document.fonts.ready.then(place)
  }).catch(e => { console.error(e); text.textContent = t.lost })
  return { pick: v => { choice(files, pick, v); pick(v) } }
}
