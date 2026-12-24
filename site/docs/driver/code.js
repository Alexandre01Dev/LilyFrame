// The editor: a real text area, its letters transparent, over the same text in colour. One box scrolls them both, so nothing has to be kept in step.
// Its lines have a number, then a mark; a statement can be lit, a few words said beside it, and a caret of the assistant's own writes in it.
export const safe = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;')
const TEST = /(\/\/.*)|("(?:\\.|[^"\\\n])*"?|'(?:\\.|[^'\\\n])*'?)|(\b\d[\d.]*)|(\b(?:test|expect|const|await)\b)|([A-Za-z_]\w*)(?=\()|([^\sA-Za-z_\d"'/]+)/g
const PAGE = /(<!--[\s\S]*?-->|\/\*[\s\S]*?\*\/)|("[^"\n]*"|'[^'\n]*')|((?<![\w#.-])\d[\d.]*)|(\b(?:const|let|function|return|if|else|new)\b)|([A-Za-z_]\w*)(?=\()|(<\/?[A-Za-z][\w-]*|(?<![=\s])>)/g
const KINDS = ['c-co', 'c-st', 'c-nu', 'c-kw', 'c-fn', 'c-pu']
const paint = (text, words) => { let out = '', at = 0; for (const m of text.matchAll(words)) { out += safe(text.slice(at, m.index)) + `<span class="${KINDS[m.slice(1).findIndex(g => g !== undefined)]}">${safe(m[0])}</span>`; at = m.index + m[0].length } return out + safe(text.slice(at)) + '\n' }

export function editor(frame, { typed, moved, left }) {
  frame.innerHTML = `<div class="code"><div class="nums" aria-hidden="true"></div><div class="text"><i class="band" hidden></i><i class="under" hidden></i><i class="gone" hidden></i><pre aria-hidden="true"></pre><textarea spellcheck="false" autocapitalize="off" autocomplete="off" autocorrect="off" wrap="off"></textarea><i class="caret" hidden></i><div class="notes" aria-hidden="true"></div></div></div>`
  const $ = s => frame.querySelector(s), box = $('.code'), nums = $('.nums'), text = $('.text'), pre = $('pre'), area = $('textarea'), band = $('.band'), under = $('.under'), gone = $('.gone'), caret = $('.caret'), notes = $('.notes'), range = document.createRange(); let words = TEST

  const draw = () => { pre.innerHTML = paint(area.value, words); const n = area.value.split('\n').length; frame.style.setProperty('--lines', n); while (nums.children.length < n) nums.append(document.createElement('i')); while (nums.children.length > n) nums.lastChild.remove(); [...nums.children].forEach((e, i) => { e.textContent = i + 1 }); frame.classList.toggle('long', box.scrollHeight > box.clientHeight + 2) }
  const letter = () => { const e = notes.appendChild(Object.assign(document.createElement('span'), { className: 'note', textContent: '0'.repeat(20) })), w = e.getBoundingClientRect().width / 20; e.remove(); return w } // how wide one is
  const spot = (at, end) => { const walk = document.createTreeWalker(pre, 4); let n, last = pre; while ((n = walk.nextNode())) { if (end ? at <= n.length : at < n.length) return [n, at]; at -= n.length; last = n } return [last, last.length ?? 0] }
  // where the letters from..to are on the screen: one box for each row
  function rects(from, to) {
    range.setStart(...spot(from)); range.setEnd(...spot(to, true)); const rows = []
    for (const r of range.getClientRects()) { if (!r.width) continue; const row = rows.at(-1); if (row && Math.abs(row.y - r.y) < 4) row.width = Math.max(row.right, r.right) - row.x; else rows.push(new DOMRect(r.x, r.y, r.width, r.height)) }
    return rows.length ? rows : [range.getBoundingClientRect()]
  }
  const place = (e, r, more = 0) => { const o = text.getBoundingClientRect(); e.hidden = false; Object.assign(e.style, { left: `${r.x - o.x - more}px`, top: `${r.y - o.y}px`, width: `${r.width + 2 * more}px`, height: `${r.height}px` }) }
  const row = n => nums.children[n - 1], col = at => at - area.value.lastIndexOf('\n', at - 1) - 1

  area.addEventListener('input', () => { draw(); me.clear(); typed() })
  for (const e of ['keyup', 'pointerup', 'focus']) area.addEventListener(e, () => moved(area.selectionStart))
  let pointed = false // the frame around the editor is for those who come to it by the keyboard: with a pointer, the caret is enough
  area.addEventListener('pointerdown', () => { pointed = true; frame.classList.remove('keys') }); area.addEventListener('focus', () => frame.classList.toggle('keys', !pointed)); area.addEventListener('blur', () => { pointed = false; frame.classList.remove('keys'); left() })

  const me = {
    area, get text() { return area.value }, set text(v) { if (v !== area.value) { area.value = v; draw() } },
    open(v, kind, label) { words = kind === 'page' ? PAGE : TEST; area.setAttribute('aria-label', label); area.value = v; draw(); box.scrollTo(0, 0) },
    /** Where these letters are, on the screen. */
    rect: (from, to) => rects(from, to)[0],
    line: at => area.value.slice(0, at).split('\n').length,
    /** What is being played: its lines lit, its locator underlined. */
    light(from, to) { gone.hidden = true; if (from === undefined) { band.hidden = under.hidden = true; return } const r = rects(from, to), a = r[0], b = r.at(-1); band.hidden = false; const o = text.getBoundingClientRect(); band.style.top = `${a.y - o.y}px`; band.style.height = `${b.bottom - a.y}px` },
    /** Letters that someone has taken away for a while. */
    gone(from, to) { place(gone, rects(from, to)[0]) },
    underline(from, to) { place(under, rects(from, to)[0]) },
    mark(n, state) { const e = row(n); if (e) e.className = state },
    number: n => row(n).getBoundingClientRect(),
    /** A few words beside line n: under the letters at `below` when there is room there, else at the end of the row where `at` is. */
    note(n, html, { below, at, kind = '' } = {}) {
      notes.querySelector(`[data-n="${n}"]`)?.remove(); if (!html) return
      const all = area.value.split('\n'), o = text.getBoundingClientRect(), high = row(1).getBoundingClientRect().height, wide = letter(), last = at === undefined ? n : me.line(at)
      const e = Object.assign(document.createElement('span'), { className: `note ${kind}`, innerHTML: html }); e.dataset.n = n; notes.append(e)
      if (below !== undefined && (all[me.line(below)] ?? '').length < col(below) - 5) { const r = rects(below, below + 1)[0], b = e.querySelector('b'); Object.assign(e.style, { left: `${r.x - o.x - (b ? b.offsetLeft + parseFloat(getComputedStyle(b).paddingLeft) : 0)}px`, top: `${me.line(below) * high}px` }) }
      else Object.assign(e.style, { left: `${(all[last - 1].length + 2) * wide}px`, top: `${(last - 1) * high}px` })
      return e
    },
    clear() { me.light(); caret.hidden = true; notes.replaceChildren(); for (const e of nums.children) e.className = '' },
    /** How many letters a line can have here without being cut. */
    room: () => Math.floor((box.clientWidth - nums.offsetWidth - 8) / letter()),
    /** Brings these lines into view, from their first letter, inside the box only. */
    show(from, to = from + 1) {
      box.scrollLeft = 0; const r = rects(from, to), o = box.getBoundingClientRect(), high = row(1).offsetHeight, top = r[0].y - o.y, bottom = r.at(-1).bottom - o.y
      const room = o.height - high - (frame.classList.contains('long') ? parseFloat(getComputedStyle(pre).paddingBottom) : 0), by = top < high ? top - high : bottom > room ? Math.min(bottom - room, top - high) : 0 // under them, a row for what is said of them, clear of the fade
      if (by) box.scrollTop = Math.ceil((box.scrollTop + by) / high) * high
    },
    /** Brings a letter into view sideways, a little of what follows with it. */
    reach(at) { const r = rects(Math.max(0, at - 1), at)[0], o = box.getBoundingClientRect(), right = r.right + 2 * r.width - o.right, left = r.x - o.x - nums.offsetWidth - 3 * r.width; if (right > 0) box.scrollLeft += right; else if (left < 0) box.scrollLeft += left },
    /** Writes `by` in the place of the letters from..to, as at a keyboard: only what differs. `rest(rect)` is waited for at each letter. */
    async write(from, to, by, rest) {
      const was = area.value.slice(from, to), most = Math.min(was.length, by.length); let a = 0, b = 0
      while (a < most && was[a] === by[a]) a++; while (b < most - a && was.at(-1 - b) === by.at(-1 - b)) b++
      let at = to - b; const put = async (v, n) => { me.text = v; at = n; const r = rects(Math.max(0, at - 1), at)[0]; place(caret, { x: at ? r.right : r.x, y: r.y, width: 0, height: r.height }); caret.style.width = ''; await rest(new DOMRect(at ? r.right : r.x, r.y, 1, r.height)) }
      me.show(from, to); await put(area.value, at)
      while (at > from + a) await put(area.value.slice(0, at - 1) + area.value.slice(at), at - 1)
      for (const c of by.slice(a, by.length - b)) await put(area.value.slice(0, at) + c + area.value.slice(at), at + 1)
      caret.hidden = true
    },
  }
  return me
}
