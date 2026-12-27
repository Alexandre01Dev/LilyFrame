// By hand: choosing an element, pulling its edges, typing in the page itself, with a mouse, a finger or the keyboard. What is
// pulled is written in the files while it moves. It makes a revision, unless it corrects a piece that is being proposed.
import { performAll } from './project.js'
import { nameOf } from './requests.js'
import { pulled, stepped, LIMITS } from './grips.js'
import { fill } from './words.js'

const { max, min, abs } = Math, YOU = { who: 'you' }, words = e => e.kids.find(x => typeof x === 'string'), DRAWING = ['g', 'circle', 'path']
export { YOU }

export function hands(app, { show, card, marks, bring }) {
  const { t, lang } = app, titleOf = (is, e) => fill(t.did[is], nameOf(app.styleOf(e), lang)), noHint = () => { app.hint = false; app.started = true }; let told = false // how to write in the page is said once

  /** Writes what was done by hand. `gesture` names it: the same one going on writes the same revision again. */
  function commit({ ops, title, on }, gesture) {
    const same = (a, b) => ['kind', 'style', 'name', 'line'].every(k => a[k] === b[k]) && (a.at || '') === (b.at || '')
    const rest = ops.filter(op => { // a value that a piece was about to write is corrected in that piece
      const p = app.open?.pieces.find(p => p.kept && p.done && p.ops.some(o => same(o, op))); if (p) p.now = p.ops = p.ops.map(o => same(o, op) ? { ...o, value: op.value } : o); return !p
    })
    const h = app.history, files = performAll(app.base(), rest, YOU), change = [{ who: 'you', title, on, ops: rest }]
    if (files !== app.base()) { h.now.gesture === gesture && h.last ? h.again(files, change) : h.add(files, change); h.now.gesture = gesture; app.dropped = null; app.said = told ? '' : t.type[+matchMedia('(hover: none)').matches]; told = true; if (app.open) app.open.base = h.now }
    app.hand = null; show()
  }

  // ---- Pulling. The edge follows the hand exactly, whatever the scale the page is shown at.
  const start = (f, e, grip) => grip.is === 'width' ? min(grip.value, f.page.box(e.key).w / f.scale) : grip.value // a text is as wide as it is, not as it may be
  function pull(ev, grip) {
    if (ev.button) return; ev.preventDefault(); ev.stopPropagation(); noHint()
    const el = ev.currentTarget, { f, e } = app.chosen, { is, side } = grip, files = app.proposed(), first = start(f, e, grip), hand = { title: titleOf(is, e), on: [e.style] }; el.setPointerCapture(ev.pointerId); el.classList.add('held')
    let out = 1; if (is === 'pad' && side === 1) { // does the element grow with its right side? Then the hand pulls outwards, else inwards
      const wide = () => f.page.box(e.key).w, w = wide(); f.page.show(performAll(files, pulled(files, e.style, f.phone, grip, first + 20))); out = wide() > w + 1 ? 1 : -1; f.page.show(files)
    }
    el.onpointermove = m => {
      const dx = (m.clientX - ev.clientX) / f.scale, dy = (m.clientY - ev.clientY) / f.scale, d = is === 'pad' ? [dy, dx * out, dy, dx][side] : is === 'radius' ? (dy - dx) / 2 : is === 'size' ? (dx + dy) / 2 : dx
      if (app.hand || abs(d) >= 1) { app.hand = { ...hand, ops: pulled(files, e.style, f.phone, grip, stepped(is, first + d), m.altKey) }; show() }
    }
    el.onpointerup = el.onpointercancel = () => { el.classList.remove('held'); el.onpointermove = el.onpointerup = el.onpointercancel = null; if (app.hand) commit(app.hand, `${f.name}/${e.style}/${is}`) }
  }
  function nudge(ev, grip) {
    const { is, side } = grip, { f, e } = app.chosen, upright = is === 'pad' && side % 2 === 0, way = upright ? { ArrowDown: 1, ArrowUp: -1 }[ev.key] : { ArrowRight: 1, ArrowLeft: -1, ...(is === 'pad' ? {} : { ArrowUp: 1, ArrowDown: -1 }) }[ev.key]
    if (!way) return; ev.preventDefault(); ev.stopPropagation(); noHint()
    commit({ ops: pulled(app.proposed(), e.style, f.phone, grip, stepped(is, start(f, e, grip) + way * LIMITS[is][2]), ev.altKey), title: titleOf(is, e), on: [e.style] }, `${f.name}/${e.style}/${is}`)
  }

  // ---- Typing in the page. Enter or a click elsewhere keeps the words, Escape gives the old ones back.
  function type(f, e) {
    if (!words(e)) return; noHint(); app.said = ''; if (!e.fixed) { app.said = t.computed; return card() }
    const n = f.page.node(e.key), was = n.textContent, change = value => ({ ops: [{ kind: 'text', line: e.line, value }], title: titleOf('text', e), on: [app.styleOf(e)] })
    const read = () => [...n.childNodes].map(x => x.nodeType === 3 ? x.data : ` ${x.textContent} `).join('').replace(/\s+/g, ' ').trim() // pasted lines become one, with a space between them
    f.page.editing = n; try { n.contentEditable = 'plaintext-only' } catch { n.contentEditable = 'true' } n.focus({ preventScroll: true }); getSelection().selectAllChildren(n)
    n.oninput = () => { app.hand = change(read() || was); show() }
    const end = keep => {
      app.endText = () => {}; n.oninput = n.onblur = n.onkeydown = null; n.removeAttribute('contenteditable'); f.page.editing = f.page.drawn = null; const now = read(); if (!now) app.said = t.empty
      n.replaceChildren(keep && now ? now : was); app.hand = null; keep && now && now !== was ? commit(change(now), now) : show()
    }
    app.endText = () => end(true); n.onblur = () => end(true); show()
    n.onkeydown = ev => { ev.stopPropagation(); if (ev.key === 'Enter' || ev.key === 'Escape') { ev.preventDefault(); end(ev.key === 'Enter'); f.el.focus({ preventScroll: true }) } }
  }

  // ---- Choosing: with the pointer, or with the arrows once the page has the focus.
  const under = (f, ev) => { for (const n of ev.composedPath()) { const i = f.page.nodes.indexOf(n); if (i >= 0) { let e = f.page.drawn.list[i]; while (DRAWING.includes(e.tag)) e = e.up; return e.up ? e : null } } return null }
  let touch = false
  for (const f of app.frames) {
    f.el.addEventListener('pointerdown', ev => { touch = ev.pointerType === 'touch' })
    f.el.onpointermove = ev => {
      if (ev.pointerType === 'touch' || ev.buttons || app.range || app.hand) return
      const e = under(f, ev); if (e?.key !== app.over?.e.key || app.over?.f !== f) { app.over = e && { f, e }; marks() }
    }
    f.el.onpointerleave = () => { if (app.over) { app.over = null; marks() } }
    f.el.onclick = ev => {
      ev.preventDefault(); if (app.range || f.page.editing || ev.target.closest?.('.marks')) return; noHint(); const e = under(f, ev), again = e && app.chosen?.f === f && app.chosen.e.key === e.key
      app.chosen = e && { f, e }; again && touch ? type(f, e) : show() // a second tap types, as a double click does
    }
    f.el.ondblclick = ev => { const e = under(f, ev); if (e && !app.range && !f.page.editing) { app.chosen = { f, e }; type(f, e) } }
    f.el.onkeydown = ev => {
      const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[ev.key]; if (ev.target !== f.el) return
      if (app.range && step) { ev.preventDefault(); app.range.at = max(0, min(1, app.range.at + step * .04)); marks() }
      else if (step) {
        const list = f.page.drawn.list.filter(e => e.up && !DRAWING.includes(e.tag) && (e.style || e.fixed) && f.page.node(e.key).getBoundingClientRect().height), i = list.findIndex(e => e.key === app.chosen?.e.key)
        ev.preventDefault(); noHint(); app.chosen = { f, e: list[max(0, min(list.length - 1, i < 0 ? 0 : i + step))] }; bring(app.chosen.e.key); show()
      } else if (ev.key === 'Enter' && app.chosen && !app.range) { ev.preventDefault(); type(app.chosen.f, app.chosen.e) }
    }
  }
  return { pull, nudge }
}
