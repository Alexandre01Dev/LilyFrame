// The window with the page being tested in it: a fresh page behind the one shown, what the test finds marked on it, and the picture of an instant.
import { open } from './page.js'

const FIELDS = 'input,textarea,select', PLAIN = `${FIELDS},button`

export function pageWindow(box, air, { calm, clock, words }) {
  const $ = s => box.querySelector(s), sheet = $('.sheet'), marks = $('.marks'), flash = $('.flash'), frames = [...box.querySelectorAll('iframe')]
  let turn = 0, page = null
  /** A place of the screen, in pixels from the corner of the piece. */
  const at = (x, y) => { const o = air.getBoundingClientRect(); return { x: x - o.x, y: y - o.y } }

  const me = {
    sheet, at, get page() { return page }, get w() { return sheet.clientWidth }, get h() { return sheet.clientHeight },
    /** A place of the page, in pixels from the corner of the piece. */
    onPage(x, y) { const s = frames[turn].getBoundingClientRect(); return at(s.x + x, s.y + y) },
    /** Opens the page anew, behind the one shown. `still()` throws if it is no longer wanted once it is there. */
    async fresh(html, base, still) {
      const next = frames[turn ^ 1]; next.style.width = ''
      const p = await open(next, html, base); still()
      turn ^= 1; page = p; frames.forEach((f, i) => f.classList.toggle('on', i === turn)); me.title(); return p
    },
    title() { if (page) { $('header b').textContent = page.doc.title; $('header span').textContent = `${me.w} × ${me.h}` } },
    narrow(w) { frames[turn].style.width = `${Math.min(w, me.w)}px` },

    /** The box of what an element says: its letters take less room than itself. */
    said(n) {
      const b = page.box(n); if (!b || n.matches(PLAIN) || !n.textContent.trim()) return b
      const r = page.doc.createRange(); r.selectNodeContents(n); const w = r.getBoundingClientRect()
      return w.width ? { x: w.x, y: w.y, w: w.width, h: w.height } : b
    },
    /** Marks these elements; a number on each when they are counted. */
    outline(nodes = [], kind = '', counted = false) {
      marks.innerHTML = nodes.slice(0, 60).map((n, i) => {
        const b = counted ? page.box(n) : me.said(n); if (!b) return ''
        const p = n.matches(PLAIN) ? 2 : counted ? 0 : 5, place = `left:${b.x - p}px;top:${b.y - p}px;width:${b.w + 2 * p}px;height:${b.h + 2 * p}px`
        return `<i class="${kind}${counted ? ' counted' : ''}" style="${place}">${counted ? `<b>${i + 1}</b>` : ''}</i>`
      }).join('')
    },
    turn(kind) { for (const e of marks.children) e.classList.add(kind) }, press() { marks.firstChild?.classList.add('press') }, clean() { marks.replaceChildren() },

    /** Where to lay words of this size so that they read against what the page says: at its right, else under it, else over it. Under the last one when they are counted. */
    beside(nodes, w, h, counted) {
      const n = counted ? nodes.at(-1) : nodes[0], b = n && (counted ? page.box(n) : me.said(n)), inside = (v, most) => Math.max(14, Math.min(v, most - 14))
      if (!b) return me.onPage(me.w / 2 - w / 2, me.h * .56)
      if (!counted && b.x + b.w + 26 + w < me.w - 14) return me.onPage(b.x + b.w + 26, inside(b.y + b.h / 2 - h / 2, me.h - h))
      const under = b.y + b.h + 14; return me.onPage(inside(b.x, me.w - w), counted || under + h < me.h - 10 ? inside(under, me.h - h) : inside(b.y - h - 12, me.h - h))
    },

    /** The page as it is at this instant, without its scripts, taken out of the window and left in `shelf`. A click brings it back over the window. */
    picture(shelf, name) {
      const copy = page.doc.documentElement.cloneNode(true), live = page.doc.querySelectorAll(FIELDS), f = document.createElement('figure'), first = !shelf.children.length
      copy.querySelectorAll(FIELDS).forEach((e, i) => { // what was typed and chosen is written down
        if (e.localName === 'textarea') e.textContent = live[i].value
        else if (e.localName === 'select') [...e.options].forEach((o, k) => o.toggleAttribute('selected', k === live[i].selectedIndex))
        else { e.setAttribute('value', live[i].value); e.toggleAttribute('checked', live[i].checked) }
      })
      copy.querySelectorAll('script').forEach(s => s.remove())
      f.innerHTML = `<button type="button" aria-expanded="false" aria-label="${words.larger}"><span><iframe inert tabindex="-1" sandbox="allow-same-origin"></iframe></span></button><figcaption>${name.replace(/\.\d+\.f/, '<br>$&')}</figcaption>`
      shelf.append(f); shelf.dataset.n = shelf.children.length
      const room = shelf.clientHeight > 90 ? shelf.clientHeight - 42 : 124, k = Math.min(150 / me.w, room / me.h) / (first ? 1 : 1.45) // beside the output, no higher than it
      for (const e of shelf.children) { Object.assign(e.firstChild.style, { width: `${me.w * k}px`, height: `${me.h * k}px` }); Object.assign(e.querySelector('iframe').style, { width: `${me.w}px`, height: `${me.h}px`, transform: `scale(${k})` }) }
      f.querySelector('iframe').srcdoc = '<!doctype html>' + copy.outerHTML

      const button = f.firstChild, print = button.firstChild
      const over = () => { const s = sheet.getBoundingClientRect(), r = button.getBoundingClientRect(); return { x: s.x - r.x, y: s.y - r.y, k: s.width / r.width } }
      const put = (o, far) => { const k = 1 + (o.k - 1) * far; print.style.transform = `translate(${o.x * far}px,${o.y * far}px) scale(${k})`; print.style.setProperty('--k', k) }
      button.addEventListener('click', () => { const big = f.classList.toggle('big'); button.setAttribute('aria-expanded', big); button.setAttribute('aria-label', big ? words.smaller : words.larger); put(over(), big ? 1 : 0) })
      button.addEventListener('keydown', e => { if (e.key === 'Escape' && f.classList.contains('big')) button.click() })
      if (calm) return
      const from = over(), nothing = () => {}; f.classList.add('flying'); put(from, 1); flash.classList.add('on')
      clock.run(30).catch(nothing).then(() => flash.classList.remove('on'))
      clock.run(760, s => put(from, 1 - Math.max(0, (s - .2) / .8) ** .6)).catch(nothing).then(() => { put(from, 0); f.classList.remove('flying') })
    },
  }
  return me
}
