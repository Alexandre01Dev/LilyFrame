// The revisions, under the page: a small true picture of each one, who made it, what it changed, and a thread to the one it was
// made from. A click goes back to it; a drag from one to another compares the two.
import { Page, keyed } from './page.js'
import { elementOf } from './project.js'

const WIDE = 153, HIGH = 84, GAP = 14, STEP = WIDE + GAP, RAIL = 15, S = WIDE / 1200, SMALL = 46 / 390

export function timeline(box, t, { go, compare }) {
  box.innerHTML = `<svg class="rail" height="22" aria-hidden="true"><path class="all"/><path class="way"/><path class="span"/></svg><ol></ol><p class="about"><span>${t.hint}</span><span>${t.tap}</span></p>`
  const [rail, list, about] = box.children, [all, way, span] = rail.children; let state, dragged = false
  const make = r => {
    const li = document.createElement('li'); li.innerHTML = '<button type="button" class="rev"><span class="shot" aria-hidden="true"></span><i class="dot"></i><b><i></i> <span></span></b><span class="what"></span></button>'
    const [button] = li.children, [shot] = button.children; li.page = new Page(); li.page.host.style.transform = `scale(${S})`; li.page.host.inert = true; shot.append(li.page.host); li.spots = document.createElement('span'); li.spots.className = 'spots'; shot.append(li.spots)
    button.onclick = () => { if (!dragged) go(li.of) }; return li
  }
  const draw = keyed(list, make, (li, r) => {
    const [button] = li.children, [, , name, what] = button.children, [n, who] = name.children; li.of = r.of; li.page.show(r.files)
    button.className = `rev ${r.by}${r.waiting ? ' waiting' : ''}${r.end ? ' end' : ''}`; r.now ? button.setAttribute('aria-current', 'true') : button.removeAttribute('aria-current')
    n.textContent = r.key; if (who.textContent !== r.who) who.textContent = name.title = r.who; if (what.textContent !== r.what) what.textContent = what.title = r.what
    if (r.phone && !li.small) { li.small = new Page(true); li.small.host.classList.add('small'); li.small.host.style.transform = `scale(${SMALL})`; li.small.host.inert = true; li.spots.before(li.small.host) }
    li.small?.show(r.files); const on = li.small ?? li.page, k = li.small ? SMALL : S, x = li.small ? WIDE - 390 * SMALL : 0
    const boxes = r.on.map(style => elementOf(r.files, style)).filter(e => e && e.style !== 'page').map(e => on.box(e.key)), first = boxes.length ? Math.min(...boxes.map(b => b.y)) : 0
    const down = boxes.some(b => b.y + Math.min(b.h, 20) < HIGH) ? 0 : Math.max(0, Math.min(first - HIGH / 3, on.host.offsetHeight * k - HIGH)) // what changed is lower: the picture shows that place
    on.host.style.transform = `translateY(${-down}px) scale(${k})`
    const html = boxes.filter(b => b.h && b.y - down < HIGH).map(b => `<i style="left:${b.x + x - 1.5}px;top:${b.y - down - 1.5}px;width:${b.w + 3}px;height:${b.h + 3}px"></i>`).join('')
    if (li.html !== html) li.spots.innerHTML = li.html = html
  })
  const x = i => i * STEP + 5, line = (a, b) => b === a + 1 ? `M${x(a)} ${RAIL}H${x(b)}` : `M${x(a)} ${RAIL}q0 -11 12 -11H${x(b) - 12}q12 0 12 11`
  /** `items`: { key, of, files, by, who, what, on, phone, up: the place of the one it comes from, now, waiting, end }; `range`: { from, to, start }. */
  const show = (items, range) => {
    const more = state && items.length > state.items.length; state = { items, range }; draw(items)
    const end = items.length * STEP, room = box.clientWidth - end - 22 // the explanation takes what is left beside the pictures, and leaves when it is too narrow
    rail.setAttribute('width', end); about.hidden = room < 170; about.style.left = `${end + 14}px`; about.style.width = `${Math.min(290, room)}px`; all.setAttribute('d', items.map((r, i) => i && r.up >= 0 ? line(r.up, i) : '').join(''))
    let i = items.findIndex(r => r.now), d = ''; while (i > 0) { d += line(items[i].up, i); i = items[i].up } way.setAttribute('d', d)
    span.setAttribute('d', range ? `M${x(range.from)} ${RAIL}H${x(range.to)}` : '')
    if (more) box.scrollTo({ left: box.scrollWidth, behavior: 'smooth' })
  }
  // dragging from one picture to another, with a mouse or a pen; a finger scrolls, and uses the "Compare" button
  const at = e => { const r = list.getBoundingClientRect(); return Math.max(0, Math.min(state.items.length - 1, Math.floor((e.clientX - r.left + GAP / 2) / STEP))) }
  list.onpointerdown = down => {
    dragged = false; if (down.pointerType === 'touch' || down.button) return; const from = at(down)
    const move = e => { if ((dragged || Math.abs(e.clientX - down.clientX) > 12) && at(e) !== from) { dragged = true; compare(state.items[from].of, state.items[at(e)].of) } }, end = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', end); removeEventListener('pointercancel', end) }
    addEventListener('pointermove', move); addEventListener('pointerup', end); addEventListener('pointercancel', end)
  }
  list.ondragstart = e => e.preventDefault()
  list.onkeydown = e => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key], all = [...list.querySelectorAll('.rev')], i = all.indexOf(e.target.closest('.rev')); if (!step || i < 0) return; e.preventDefault()
    const j = Math.max(0, Math.min(all.length - 1, i + step)); all[j].focus(); if (e.shiftKey) { const start = state.range?.start ?? i; compare(state.items[start].of, state.items[j].of) }
  }
  return { show, element: of => [...list.children].find(li => li.of === of) }
}
