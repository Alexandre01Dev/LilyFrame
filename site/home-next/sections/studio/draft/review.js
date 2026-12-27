// The files beside the page: the lines taken out, the lines put in, and the name of the rule they belong to, in the colours of
// code. All that did not change is folded, and a fold opens on the real lines.
import { compare, part, tokens } from './project.js'
import { moss, code } from '../../../code.js'
import { keyed } from './page.js'
import { fill } from './words.js'

const HEAD = /^(?:style|tokens|page)\b.*\{$/, TEXT = /^(.*?<[^>]*>)([^<]*)(<\/.*)$/, dent = t => t.length - t.trimStart().length
const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
function painted(file, text, names) {
  if (file.endsWith('.moss')) return moss(text, names)
  const m = TEXT.exec(text); return m ? code(m[1]) + `<span class="c-pl">${safe(m[2])}</span>` + code(m[3]) : code(text)
}
/** Puts a <mark> on some letters of a painted line, whatever the colours they are in. */
function underline(el, from, to) {
  const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), texts = []; let at = 0, n; while ((n = walk.nextNode())) { texts.push([n, at]); at += n.length }
  for (const [n, start] of texts) {
    const a = Math.max(0, from - start), b = Math.min(n.length, to - start); if (a >= b) continue
    const r = document.createRange(), m = document.createElement('mark'); r.setStart(n, a); r.setEnd(n, b); r.surroundContents(m)
  }
}

/** The rows to show for one file: what differs between `a` and `b`, the head of each rule touched, and folds for the rest. */
function rows(file, a, b, opened) {
  const all = compare(a, b), out = []; if (all.at(-1)?.is === 'same' && !all.at(-1).line.t) all.pop() // the end of the last line is not a line
  const plain = (r, is) => ({ key: `${is}${r.line.id}`, is, n: r.n, text: r.line.t })
  const fold = list => {
    if (!list.length || list.length === 1 && /^\s*[\w@:]/.test(list[0].line.t)) return out.push(...list.map(r => plain(r, 'same')))
    const id = list[0].line.id, open = opened.has(id); out.push({ key: `fold${id}`, is: 'fold', id, open, count: list.length }); if (open) out.push(...list.map(r => plain(r, 'same')))
  }
  let run = []
  for (const r of all) {
    if (r.is === 'same') { run.push(r); continue }
    let h = run.length - 1; while (h >= 0 && !HEAD.test(run[h].line.t)) { if (run[h].line.t === '}') h = 0; h-- }
    if (h >= 0) { fold(run.slice(0, h)); out.push(plain(run[h], 'head')); fold(run.slice(h + 1)) } else fold(run)
    run = []; const by = (r.is === 'in' ? r.line.by : r.pair?.by) ?? r.line.by ?? null
    out.push({ ...plain(r, r.is), by, mark: part(r.line.t, r.pair?.t) })
  }
  return { list: run.length === all.length ? (opened.has(file) ? run.map(r => plain(r, 'same')) : []) : (fold(run), out), changed: out.filter(r => r.is === 'in' || r.is === 'out' && !all.some(x => x.is === 'in' && x.line.id === r.key.slice(3))).length, total: all.length }
}

export function review(box, t, { light, toggle }) {
  const opened = new Set()
  const make = f => { const el = document.createElement('section'); el.innerHTML = '<button type="button" class="file"><b></b><span></span></button><div class="code"></div>'; el.lines = keyed(el.lastChild, line, update); el.firstChild.onclick = () => { if (!el.firstChild.disabled) { opened.has(f.file) ? opened.delete(f.file) : opened.add(f.file); draw() } }; return el }
  const line = r => {
    const el = document.createElement(r.is === 'fold' ? 'button' : 'div'); el.className = `line ${r.is}`
    if (r.is === 'fold') { el.type = 'button'; el.innerHTML = '<i></i><span></span>'; el.onclick = () => { opened.has(r.id) ? opened.delete(r.id) : opened.add(r.id); draw() } }
    else { el.innerHTML = '<i class="pin-of"></i><i class="n"></i><code></code>'; el.onpointerenter = () => el.piece && light(el.piece); el.onpointerleave = () => el.piece && light(null); el.onclick = () => el.piece && toggle(el.piece) }
    return el
  }
  const update = (el, r) => {
    if (r.is === 'fold') { el.lastChild.textContent = fill(t.unchanged, r.count); el.setAttribute('aria-expanded', r.open); return }
    const who = !r.by ? '' : r.by.who === 'you' ? ' you' : ' ai', cls = `line ${r.is}${who}${r.by?.now && !r.by.done && r.is === 'in' ? ' now' : ''}${r.lit ? ' lit' : ''}`; if (el.className !== cls) el.className = cls
    el.piece = r.piece; const [pin, n, c] = el.children; if (n.textContent !== String(r.n)) n.textContent = r.n; if (pin.textContent !== r.pin) pin.textContent = r.pin
    const stamp = `${r.text}|${r.mark}|${r.indent}|${r.names}`; if (el.stamp === stamp) return; el.stamp = stamp
    const d = dent(r.text); c.style.setProperty('--in', Math.max(0, d - r.indent)); c.innerHTML = painted(r.file, r.text.slice(d), r.names) || '&nbsp;'; if (r.mark) underline(c, r.mark[0] - d, r.mark[1] - d)
  }
  const files = keyed(box, make, (el, f) => {
    const [head, note] = [el.firstChild, el.firstChild.lastChild]; head.firstChild.textContent = f.file; note.textContent = f.note; el.classList.toggle('changed', f.changed > 0)
    head.disabled = f.changed > 0; head.setAttribute('aria-expanded', f.changed > 0 || opened.has(f.file)); el.lines(f.list)
  })
  let last
  /** Shows what changed from `a` to `b`. `open` is the proposal being decided, `lit` the piece pointed at. */
  const draw = (state = last) => {
    last = state; const { a, b, open, lit, first } = state, names = Object.keys(tokens(b))
    files(Object.keys(b).sort().map(file => {
      const { list, changed, total } = rows(file, a[file], b[file], opened), shown = list.filter(r => r.text?.trim()), indent = Math.min(...shown.map(r => dent(r.text)), 99); let before = null
      for (const r of list) { const i = open ? open.pieces.indexOf(r.by) : -1; Object.assign(r, { file, indent, names, piece: i < 0 ? null : r.by, lit: i >= 0 && r.by === lit, pin: i >= 0 && r.by !== before ? String(i + 1) : '' }); before = r.is === 'fold' ? before : r.by ?? null }
      const untouched = b[file].every((l, i) => l === first[file][i])
      return { key: file, file, list, changed, note: changed ? fill(open ? t.would : t.changed, changed) : fill(untouched ? t.asOpened : t.unchanged, total) }
    }))
    const now = box.querySelector('.line.now'); if (now) follow(now)
  }
  const follow = el => { const t = el.offsetTop - box.offsetTop, room = box.clientHeight; if (box.scrollHeight > room && (t < box.scrollTop + 20 || t + el.offsetHeight > box.scrollTop + room - 64)) box.scrollTo({ top: t - room * .45, behavior: 'smooth' }) }
  return { draw, follow: piece => { const el = [...box.querySelectorAll('.line.in,.line.out')].find(x => x.piece === piece); if (el) follow(el) } }
}
