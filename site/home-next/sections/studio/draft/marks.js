// What is drawn over a page: the frame and the pin of each proposed piece, what an assistant looks at or types, what the visitor
// points at and chose, with the edges that can be pulled. All of it is measured on the page as it is laid out at that moment.
import { elementsOf, drawn } from './project.js'
import { nameOf } from './requests.js'
import { keyed } from './page.js'
import { grips, LIMITS } from './grips.js'

const { max, min, abs, round } = Math
export function marksOver(app, f, { toggle, light, pull, nudge }) {
  const { t, lang } = app

  const make = m => {
    const el = document.createElement('div')
    if (m.piece) {
      el.innerHTML = '<button type="button" class="pin" tabindex="-1"></button>'; const pin = el.firstChild // the keyboard uses the list, where each piece has its box
      pin.onclick = e => { e.stopPropagation(); toggle(el.piece) }; pin.onpointerenter = () => light(el.piece); pin.onpointerleave = () => light(null)
    } else if (m.grip) { el.innerHTML = '<b></b>'; el.tabIndex = 0; el.setAttribute('role', 'slider'); el.onpointerdown = e => pull(e, el.grip); el.onkeydown = e => nudge(e, el.grip) }
    else if (m.tag) el.innerHTML = '<span class="tag"></span>'
    else if (m.sides) el.innerHTML = '<i></i><b></b><u></u>'
    return el
  }
  const update = (el, m) => {
    const cls = `mark ${m.cls}`; if (el.className !== cls) el.className = cls
    el.style.transform = `translate(${m.x.toFixed(1)}px,${m.y.toFixed(1)}px)`; el.style.width = `${m.w.toFixed(1)}px`; el.style.height = `${m.h.toFixed(1)}px`
    if (m.piece) { const pin = el.firstChild; el.piece = m.piece; pin.hidden = !m.pin; if (pin.textContent !== String(m.pin)) pin.textContent = m.pin; pin.style.marginTop = `${m.down ?? 0}px`; pin.style.marginLeft = app.narrow && m.x < 6 ? '6px' : ''; pin.title = m.piece.title[lang]; pin.setAttribute('aria-pressed', m.piece.kept) }
    if (m.tag && el.firstChild.textContent !== m.tag) el.firstChild.textContent = m.tag
    if (m.sides) m.sides.forEach((n, i) => { el.children[i].textContent = n })
    if (m.grip) {
      const { is, side, value } = el.grip = m.grip, [least, most] = LIMITS[is]; el.firstChild.textContent = m.label ? value : ''
      const says = { 'aria-label': is === 'pad' ? t.grip.pad[side] : t.grip[is], 'aria-valuemin': least, 'aria-valuemax': most, 'aria-valuenow': round(value), 'aria-orientation': is === 'pad' && side % 2 === 0 ? 'vertical' : 'horizontal' }
      for (const name in says) el.setAttribute(name, says[name])
    }
  }
  const show = keyed(f.el.querySelector('.marks'), make, update)

  /** What the element is called on its tag: its words, or the name of its style. */
  const label = e => { const words = e.kids.find(x => typeof x === 'string'); return words ? (words.length > 28 ? `${words.slice(0, 26).trimEnd()}…` : words) : nameOf(app.styleOf(e), lang) }
  /** Something is written just above: the tag goes under the element. */
  const crowded = b => { const n = f.page.node(app.chosen.e.key).previousElementSibling; return b.y - f.pan < 24 || !!n && b.y - (n.getBoundingClientRect().bottom - f.page.host.getBoundingClientRect().top) < 22 }

  const proposed = (add, files) => {
    app.open?.pieces.forEach((p, i) => {
      if (!p.frame || p.phone && !f.phone) return
      for (const style of p.on) elementsOf(files, style).forEach((e, j, { length }) => {
        const b = f.page.box(e.key); add(`${app.open.id}/${i}/${style}/${j}`, `ai${p.kept && !app.held ? '' : ' off'}${p === app.lit ? ' lit' : ''}${j ? ' also' : ''}${b.h ? '' : ' gone'}`, b, { piece: p, pin: p.done && !j ? i + 1 : 0 }, 3, length > 1 || b.h < 14 ? 0 : 3)
      })
    })
    for (const c of Object.values(app.agents)) {
      if (c.look?.f === f) add(`look/${c.who}`, 'look', f.page.box(c.look.key), {}, 3)
      if (!c.at) continue; const { key, from, to } = c.at
      if (from < to) f.page.words(key, from, to).forEach((b, i) => add(`words/${c.who}/${i}`, 'select', b))
      else { const b = f.page.words(key, max(0, from - 1), max(1, from)).at(-1); if (b) add(`caret/${c.who}`, 'caret', { ...b, x: from ? b.x + b.w : b.x, w: 0 }) }
    }
  }
  const visitor = (add, files) => {
    const { chosen, over, hint } = app; if (over?.f === f && over.e.key !== chosen?.e.key) add('over', 'over', f.page.box(over.e.key), {}, 1); if (!chosen) return
    const b = f.page.box(chosen.e.key), style = chosen.e.style, s = f.scale; if (f !== chosen.f) return add('twin', 'twin', b, {}, 1)
    const e = drawn(files).list.find(e => e.key === chosen.e.key) // its words as they are now
    add('chosen', `chosen${crowded(b) ? ' under' : ''}`, b, { tag: hint ? t.pull : label(e) }, 1); if (f.page.editing || !style) return
    for (const g of grips(files, style, f.phone)) {
      const v = g.value * s, right = b.x + b.w, low = b.y + b.h
      const at = g.is === 'pad' ? [{ ...b, h: v }, { ...b, x: right - v, w: v }, { ...b, y: low - v, h: v }, { ...b, w: v }][g.side] : { x: right, y: { radius: b.y, size: low, width: b.y + b.h / 2 }[g.is], w: 0, h: 0 }
      add(`grip/${g.is}/${g.side ?? ''}`, `grip ${g.is}${g.is === 'pad' ? ` s${g.side}` : ''}${hint && g.side === 3 ? ' hint' : ''}`, at, { grip: g, label: g.is === 'pad' && min(at.w, at.h) > 13 })
    }
  }

  const tall = page => Math.floor(page.host.getBoundingClientRect().height)
  return () => {
    const list = [], files = app.files(), wide = f.el.clientWidth, high = app.room; f.sheet.style.height = `${min(high, max(tall(f.page), app.range ? tall(f.older) : 0))}px`
    const add = (key, cls, b, more = {}, grow = 0, up = grow) => { // `grow` and `up` go round the element, never out of the page
      const top = b.y - f.pan; if (top > high || top + b.h < -4) return; const edge = grow && 2, x = max(edge, b.x - grow), y = max(edge, top - up)
      list.push({ key, cls, x, y, w: max(0, min(wide - edge, b.x + b.w + grow) - x), h: max(0, min(high - edge, top + b.h + up) - y), ...more })
    }
    if (app.range) { const { a, b, at } = app.range; f.older.host.style.clipPath = `inset(0 ${((1 - at) * f.page.width).toFixed(1)}px 0 0)`; list.push({ key: 'curtain', cls: 'curtain', x: at * wide, y: 0, w: 0, h: f.sheet.clientHeight || high, sides: [a.n, b.n] }) }
    else { proposed(add, files); visitor(add, files) }
    const put = [] // two pins on the same corner: the second one goes down along its own frame
    for (const m of list.filter(m => m.pin).sort((a, b) => a.y - b.y || a.pin - b.pin)) { m.down = 0; while (put.some(p => abs(p.x - m.x) < 22 && abs(p.y + p.down - m.y - m.down) < 22)) m.down++; put.push(m) }
    show(list)
  }
}
