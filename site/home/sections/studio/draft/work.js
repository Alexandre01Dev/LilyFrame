// The assistants at work on a proposal. Each one takes its own pieces, in order; one that depends on another waits for it. They
// stop at once when something else is asked.
import { elementOf, textsOf, lowest } from './project.js'
import { doPiece } from './cursors.js'
import { fill, decimal } from './words.js'

const { max, min } = Math, GLIDE = 300 // how long a change of size takes, in milliseconds
export function assistants(app, { show, card, bring }) {
  const { t, lang, clock, agents, frames } = app, [desk, phone] = frames, number = n => decimal(n, lang)
  const leave = async c => { if (await c.go(clock, c.seat)) { c.wake(false); card() } }

  /** A place given by a page, in the pixels of the canvas; asked again at each moment, it follows the page. */
  const spot = (f, get) => () => { const o = app.canvas.getBoundingClientRect(), p = f.page.host.getBoundingClientRect(), b = get(); return { x: b.x + p.left - o.left, y: min(b.y - f.pan, app.room - 30) + f.pan + p.top - o.top } }
  const PLACES = {
    beside: b => ({ x: b.x + min(b.w * .66, 230), y: b.y + b.h + 14 }), corner: b => ({ x: b.x + b.w - 1, y: b.y + 1 }),
    edge: b => ({ x: b.x + min(b.w * .8, 260), y: b.y + b.h - 5 }), middle: b => ({ x: b.x + b.w * .55, y: b.y + b.h * .55 }),
  }
  async function one(c, piece) {
    const f = app.narrow ? app.shown() : piece.phone || piece.who === 'layout' ? phone : desk, key = elementOf(app.files(), piece.on[0]).key
    const place = (kind, n) => spot(f, () => {
      if (kind === 'ground') return { x: f.page.box(key).w * .56, y: f.page.box(elementOf(app.files(), 'heading').key).y - 6 } // the bare page, above the list
      if (PLACES[kind]) return PLACES[kind](f.page.box(key))
      const at = kind === 'caret' ? c.at?.to ?? 0 : n, b = f.page.words(key, max(0, at - 1), max(1, at)).at(-1) ?? f.page.box(key); return { x: b.x + (at ? b.w : 0) + 3, y: b.y + b.h * .72 }
    })
    c.wake(true); card(); await bring(key)
    c.look = { f, key }; await c.go(clock, place('beside')); await clock.run(300); c.look = null; piece.frame = true; show() // it hesitates beside the thing, then takes it
    await doPiece({ cursor: c, piece, files: app.files(), clock, place, words: t, number, write: ops => { piece.now = ops; show(ops === piece.ops ? GLIDE : piece.ops[0].kind === 'text' ? 220 : 0); return app.files() } })
    piece.done = true; piece.finish(); c.say(''); show(GLIDE); await clock.run(380)
  }
  /** Whoever watches the contrast measures every text on the files, points at the title and at the palest one when they are in sight, and says the lowest number. */
  async function reads(open) {
    const c = agents.contrast, f = app.narrow ? app.shown() : desk, files = app.files(), texts = textsOf(files).filter(e => lowest(files, e) < 99)
    const palest = texts.reduce((a, b) => lowest(files, b) < lowest(files, a) ? b : a), title = texts.find(e => e.style === 'title') ?? palest, least = lowest(files, palest); open.reading = true; card(); c.wake(true)
    for (const e of new Set([title, palest])) {
      const n = lowest(files, e), b = f.page.box(e.key); if (b.y < f.pan || b.y + b.h > f.pan + app.room) continue // the page does not slide: somebody may be deciding
      c.look = { f, key: e.key }; await c.go(clock, spot(f, () => PLACES.edge(f.page.box(e.key)))); c.say(fill(t.contrast, number(n)), n < 4.5); await clock.run(950); c.say('')
    }
    c.look = null; Object.assign(open, { remark: fill(least < 4.5 ? t.low : t.read, number(least)), bad: least < 4.5 }); card(); leave(c)
  }

  return {
    /** Starts on a proposal: { pieces: [{ who, on, ops, done, finished… }], working }. */
    async work(open) {
      const { pieces } = open, theme = pieces[0].on[0] === 'page', queues = new Map(); for (const p of pieces) queues.set(p.who, [...(queues.get(p.who) ?? []), p])
      await Promise.all([...queues.values()].map(async (list, i) => {
        const c = agents[list[0].who]; await clock.run(260 + 1100 * i)
        for (const p of list) { const first = pieces.slice(0, pieces.indexOf(p)); if (theme || p.reads) await Promise.all(first.filter(x => x.who !== p.who || theme).map(x => x.finished)); await one(c, p) }
        leave(c)
      }))
      open.working = false; show(); if (open.checks) await reads(open); clock.hurry = app.calm
    },
    stop() { clock.drop(); clock.hurry = app.calm; for (const c of Object.values(agents)) { c.at = c.look = null; c.say(''); if (c.hold !== c.seat) leave(c); else c.wake(false) } },
  }
}
