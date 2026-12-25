// What the hand does at each moment of a run (play.js calls these): it takes the words of a line where they are written, carries them to the page, types them there or
// holds them against what the page says. Alike, the line gets its mark; if not, what the page says is brought back and laid under what was expected.
import { aim } from './reader.js'
import { FRAME, PATIENCE } from './play.js'
import { safe } from './code.js'

/** The texts and numbers of a statement, in the order they are written. */
const values = v => v.is === 'str' || v.is === 'num' ? [v] : v.is === 'object' ? v.v.flatMap(([, x]) => values(x)) : v.is === 'chain' ? v.v.flatMap(c => (c.args ?? []).flatMap(values)) : []
/** What the page says, with what is not as expected set apart, unless nearly all of it is. */
function differing(says, want) {
  if (!says) return '&nbsp;'; if (typeof want !== 'string') return safe(says)
  const most = Math.min(says.length, want.length); let a = 0, b = 0
  while (a < most && says[a] === want[a]) a++; while (b < most - a && says.at(-1 - b) === want.at(-1 - b)) b++
  return a + b < says.length * .4 ? safe(says) : `${safe(says.slice(0, a))}<u>${safe(says.slice(a, says.length - b))}</u>${safe(says.slice(says.length - b))}`
}
const TYPES = /^(fill|type|pressSequentially|keyboard\.(type|insertText))$/, KEYS = /^(press|keyboard\.press)$/

export function showing({ clock, hand, code, view, calm, words, say, file, shelf }) {
  let test = null, held = false // whether the hand has a strip with it: the finger is on the lower edge of its words, which stay in sight
  const wide = () => hand.strip.offsetWidth - 18, tall = () => hand.strip.offsetHeight - 6, counts = o => o.verb === 'toHaveCount'
  const font = () => { const c = getComputedStyle(code.area); return `${c.fontSize}/${code.rect(0, 1).height}px ${c.fontFamily}` }
  const carry = (p, how) => hand.go(hand.holding(p), how), empty = () => { hand.drop(); held = false }
  const beside = o => view.beside(o.nodes, wide(), tall(), counts(o)), expected = o => o.args?.[0]?.is === 'str' ? o.args[0].from + 1 : undefined

  /** Takes the words of a value from its line. */
  async function take(v) {
    const q = v.is === 'str' ? 1 : 0; code.reach(v.to); const r = code.rect(v.from + q, v.to - q), p = view.at(r.x, r.y)
    await hand.go({ x: p.x + r.width / 2, y: p.y + r.height }, { lift: .8 })
    hand.take(String(v.v), p, font()); code.gone(v.from + q, v.to - q); held = true; await clock.run(110)
  }
  /** Where a field's words begin, on the page. */
  const start = n => { const b = view.page.box(n), c = view.page.win.getComputedStyle(n); return { x: b.x + parseFloat(c.paddingLeft) + parseFloat(c.borderLeftWidth), y: b.y + b.h / 2, end: b.x + b.w - 14, font: c.font } }
  /** The letters go from the strip into the field, one by one, as the finger passes. */
  async function transfer(text, n) {
    const f = n && view.page.box(n) && start(n), pen = document.createElement('canvas').getContext('2d'), all = [...text], pace = Math.max(16, Math.min(46, 900 / all.length)); if (f) pen.font = f.font
    for (const [i, letter] of all.entries()) {
      view.page.letter(letter); view.page.pass(FRAME)
      if (f && held) {
        hand.strip.textContent = all.slice(i + 1).join(''); hand.strip.hidden = i + 1 === all.length
        const p = view.onPage(Math.min(f.x + pen.measureText(view.page.value(n)).width, f.end), f.y); hand.hold(4, tall()); hand.put({ x: p.x + 17, y: p.y + tall() / 2 })
      }
      if (!calm) await clock.run(pace)
    }
    empty()
  }
  /** The mark flies from the page to its line. */
  function mark(n, from) {
    const end = () => { e.remove(); code.mark(n, 'ok') }, e = Object.assign(document.createElement('i'), { className: 'tick' }), r = code.number(n), to = view.at(r.x + r.width / 2, r.y + r.height / 2)
    hand.strip.after(e); if (calm) return end()
    clock.run(420, k => { const s = k * k * (3 - 2 * k); e.style.transform = `translate(${from.x + (to.x - from.x) * s}px,${from.y + (to.y - from.y) * s - Math.sin(Math.PI * s) * 30}px) scale(${1.5 - .5 * s})` }).then(end, end)
  }

  return {
    empty,
    async test(_, t) { test = t; empty(); view.clean(); code.light(); code.mark(t.line, 'now'); code.show(t.from, t.to); await clock.run(calm ? 60 : 160) },

    // a line begins: it is lit, what it looks for is marked on the page; what it expects goes there and waits with it
    async line(line, o) {
      code.show(line.from, line.to); code.light(line.from, line.to); code.mark(line.line, 'now'); view.outline(o.nodes, '', counts(o))
      const a = aim(line), v = values(line.value).at(-1); if (a) code.underline(a.from, a.to)
      if (o.expects && v) { await take(v); await carry(beside(o)) } else if (o.wait) await hand.go(view.onPage(view.w / 2, view.h / 2))
    },
    trying(line, o, spent) {
      view.outline(o.nodes, '', counts(o))
      if (o.expects && held) { const to = hand.holding(beside(o)); hand.put({ x: hand.x + (to.x - hand.x) * .2, y: hand.y + (to.y - hand.y) * .2 }) }
      if (o.wait) code.note(line.line, words.waits(Math.min(spent, PATIENCE) / 1000), { kind: 'soft', at: line.to, below: expected(o) })
    },

    // it can be done: the hand goes there, with the words if there are some
    async reached(line, o) {
      code.note(line.line); if (o.expects) return
      const v = values(line.value).at(-1), n = o.node ?? view.page.caret; view.outline(o.nodes)
      if ((TYPES.test(o.verb) || KEYS.test(o.verb)) && v?.v) {
        await take(v); if (n && view.page.box(n)) { const f = start(n), p = view.onPage(f.x, f.y); await carry({ x: p.x, y: p.y - tall() / 2 }) } else await carry(beside({ nodes: [] }))
      } else if (o.box) await hand.go(view.onPage(o.box.x + o.box.w / 2, o.box.y + o.box.h / 2), { lift: .7 })
    },
    async act(page, a, _, o) {
      if (a.do === 'click') for (let n = 1; n <= a.count; n++) {
        if (!held) await hand.go(view.onPage(a.x, a.y))
        await hand.press(true); page.pushed(a.x, a.y, n); view.press(); await clock.run(calm ? 30 : 100); page.let_go(a.x, a.y, n); await hand.press(false)
      } else if (a.do === 'move') { await hand.go(view.onPage(a.x, a.y)); page.move(a.x, a.y) }
      else if (a.do === 'type') await transfer(a.text, o.node ?? page.caret)
      else if (a.do === 'press') { const shown = KEYS.test(o.verb); if (shown) await hand.press(true); if (!page.press(a.keys)) say(`        press: unknown key ${a.keys}`); if (shown) await hand.press(false) }
      else if (a.do === 'size') view.narrow(a.w)
      else say(`        ${a.path}: ${words.unplayed}`, 'soft')
    },
    async passed(line, o) {
      code.note(line.line); if (!o.expects || !held) { empty(); code.mark(line.line, 'ok'); return }
      const p = beside(o), to = hand.holding(p); if (o.nodes.length && Math.hypot(to.x - hand.x, to.y - hand.y) > 12) await hand.go(to, { lift: .3 }) // the page has moved meanwhile: a shorter list
      hand.strip.classList.add('good'); view.turn('good'); await clock.run(calm ? 200 : 300); empty(); mark(line.line, { x: p.x + 20, y: p.y + 12 })
    },

    async tested(i, result, wrong) {
      if (result.ok) { say(`  ok  ${result.name}`, 'ok'); await clock.run(calm ? 60 : 420); code.mark(test.line, 'ok'); return }
      const { statement: s, outcome: o } = wrong, page = view.page, n = o.nodes?.[0]
      code.note(s.line); code.mark(s.line, 'bad'); code.mark(test.line, 'bad'); hand.strip.classList.add('bad'); view.turn('bad'); view.picture(shelf, `${file()}.${i}.failure.bmp`)
      say(`  FAIL  ${result.name}`, 'bad'); say(`        ${file()}:${s.line}: ${result.message}`, 'why'); await clock.run(calm ? 60 : 420); code.show(s.from, s.to)
      if (held && n && o.got?.startsWith('"')) { // what the page says is brought back
        const b = view.said(n), says = o.verb === 'toHaveValue' ? page.value(n) : page.text(n).trim(), slip = code.note(s.line, `got <b class="slip">${differing(says, o.args[0]?.v)}</b>`, { below: expected(o), at: s.to, kind: 'bad' })
        slip.style.visibility = 'hidden'
        if (b) { const p = view.onPage(b.x, b.y + b.h / 2 - tall() / 2); hand.lay({ x: -999, y: 0 }); await hand.go({ x: p.x + Math.min(b.w / 2, 60), y: p.y + tall() }, { lift: .4 }); hand.take(says || ' ', p, font(), 'bad') }
        const to = slip.querySelector('b').getBoundingClientRect(); await carry(view.at(to.x, to.y)); slip.style.visibility = ''; empty()
      } else { empty(); code.note(s.line, safe(o.got ? `got ${o.got}` : result.message.replace(/^.*?\)(\.nth\(.*?\))?: /, '')), { at: s.to, kind: 'bad' }) }
      await clock.run(calm ? 100 : 650)
    },
  }
}
