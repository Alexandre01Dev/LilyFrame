// Plays the tests of a file as FrogLight does: a fresh page for each test, one line after the other, each line tried again until it holds or until five
// seconds of the page's own time have passed (pwtest.rs: 300 frames, 60 a second). The first line that fails ends its test. What is shown meanwhile is `show`'s.
import { step } from './reader.js'

export const PATIENCE = 5000, FRAME = 1000 / 60

/** One act of the user on the page. `rest(kind)` is waited for between two gestures: a held button, a letter. */
export async function act(page, a, rest = () => {}) {
  if (a.do === 'move') page.move(a.x, a.y)
  else if (a.do === 'click') for (let n = 1; n <= a.count; n++) { page.pushed(a.x, a.y, n); await rest('press'); page.let_go(a.x, a.y, n); if (n < a.count) await rest('again') }
  else if (a.do === 'type') for (const c of a.text) { page.letter(c); await rest('letter') }
  else if (a.do === 'press') return page.press(a.keys)
}

/** `fresh()` gives a new page, `beat(page, spent)` lets one moment pass and says how long it was for the page (`spent`: for how long a line has been waiting, if one is). Gives [{ name, ok, line, message }]. */
export async function play(tests, { fresh, beat, rest, show = {} }) {
  const results = []
  for (const [index, test] of tests.entries()) {
    const page = await fresh(); await beat(page); await show.test?.(index, test, page)
    let wrong = null
    for (const line of test.body) {
      let spent = 0, o = step(line, page); await show.line?.(line, o, page)
      while (o.wait && spent < PATIENCE) { spent += await beat(page, spent); o = step(line, page); show.trying?.(line, o, spent, page) }
      if (o.done) { await show.reached?.(line, o, page); for (const a of o.acts) { if (a.do === 'nothing') for (let left = a.ms; left > 0;) left -= await beat(page); else await (show.act ?? act)(page, a, rest, o, line); await beat(page) } }
      if (!o.done) { wrong = { line: line.line, message: o.wait ?? o.stop, statement: line, outcome: o }; break }
      await show.passed?.(line, o, page)
    }
    const result = { name: test.name, ok: !wrong, line: wrong?.line ?? null, message: wrong?.message ?? null }; results.push(result); await show.tested?.(index, result, wrong, page)
  }
  return results
}
