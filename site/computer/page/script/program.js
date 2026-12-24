// What runs in LilyFrame's worker beside the page: the page's document and window (the engine's own binding), then the visitor's script as
// it is written, with the functions of trace.js around it. It says each step to the page outside.
import { World } from '../../../unbound/gl/page.js'
import { trace } from './trace.js'
import { guarded } from './guard.js'

export async function start(instance, { address, code, presses }) {
  // The page's window takes the place of these: the worker goes on with its own.
  const { postMessage, close, setTimeout, clearTimeout, requestAnimationFrame, cancelAnimationFrame } = self, own = { postMessage, close, setTimeout, clearTimeout, requestAnimationFrame, cancelAnimationFrame }
  // (What the worker does not give yet to a program: INTERFACE.md, 3. A question without an answer is null, a style is taken as known.)
  instance.address ??= address
  instance.post ??= () => {}
  instance.question ??= (text) => (text.startsWith('supports') ? true : null)
  const world = new World(instance, {}), say = (data) => postMessage({ kind: 'event', name: 'message', data })
  Object.assign(self, own)
  /** A change waits for the next picture; a worker that does not ask by itself is asked here. */
  let due = false
  const flush = () => { due = false; const records = world.flush(); if (records.length) { instance.apply(records); instance.changed?.() } }
  instance.ask ??= () => { if (!due) { due = true; setTimeout(flush, 0) } }

  const all = [document.body, ...document.body.querySelectorAll('*')], numbers = new Map(all.map((one, i) => [one, i]))
  const number = (element) => { while (element && !numbers.has(element)) element = element.parentElement; return element ? numbers.get(element) : -1 }
  let still = true
  trace(self, ({ element, ...step }) => { if (!still) say({ step: { ...step, number: element ? number(element) : -1 } }) })
  world.view.addEventListener('error', ({ message }) => say({ fault: message }))
  const press = (at, clientX = 0, clientY = 0) => all[at]?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, composed: true, clientX, clientY }))

  await world.run()
  try { (0, eval)(`${guarded(code)}\n//# sourceURL=pizza.js`) } catch (error) { say({ fault: error.message }) }
  presses.forEach((at) => press(at))
  if (presses.length) await new Promise((then) => setTimeout(then, 60))
  flush(); still = false
  world.message = (data) => { if (!data.press) return; press(...data.press); flush() }
  return world
}
