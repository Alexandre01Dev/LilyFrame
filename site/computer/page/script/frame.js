// The page of the demonstration in the visitor's own browser, in a frame. It takes the pointer, the keys and the focus, and it is what one
// sees until LilyFrame's drawing is over it (engine.js), or when there is none. Each run is a new page: its script is given to it as it was
// written, with the functions of trace.js around the page's own.
import { trace, LINE } from './trace.js'
import { guarded, ENDLESS } from './guard.js'

/** The page loaded beforehand, out of sight and without its script: so that a line one changes is followed at once. */
const spares = new WeakMap()
function load(place, address, title) {
  const frame = Object.assign(document.createElement('iframe'), { src: address, title, className: 'coming' })
  frame.loaded = new Promise((yes, no) => { frame.onload = yes; frame.onerror = no })
  place.append(frame)
  return frame
}

/** One writes in the script: the next page is made ready, once this one runs. */
export function ready(place, address, title) { if (!spares.has(place)) spares.set(place, load(place, address, title)) }

/** `open({ place, address, title, code, heard })` → a page that runs, not shown yet. Its elements are known by their number.
 *  `heard`: `press(number, line, x, y)`, somebody pressed, and the press is held until `page.press`; `step({ line, what, number })`;
 *  `move(x, y)`; `focus(number)`; `fault({ line, text, syntax })`. */
export async function open({ place, address, title, code, heard }) {
  const frame = spares.get(place) || load(place, address, title)
  spares.delete(place)
  await frame.loaded
  const window = frame.contentWindow, page = window.document, all = [page.body, ...page.body.querySelectorAll('*')], numbers = new Map(all.map((one, i) => [one, i]))
  const number = (element) => { while (element && !numbers.has(element)) element = element.parentElement; return element ? numbers.get(element) : -1 }
  let live = true

  const answers = trace(window, ({ element, ...step }) => live && heard.step({ ...step, number: element ? number(element) : -1 }))
  window.addEventListener('error', (event) => {
    event.preventDefault()
    const { error, message, lineno } = event, lines = [...String(error?.stack).matchAll(RegExp(LINE, 'g'))].map((one) => +one[1])
    heard.fault({ line: message.includes(ENDLESS) ? lines.at(1) : lineno, text: said(message), syntax: error instanceof window.SyntaxError })
  })
  window.addEventListener('unhandledrejection', (event) => { event.preventDefault(); heard.fault({ line: 0, text: said(String(event.reason?.message ?? event.reason)) }) })
  // A press the script listens to waits for the light: it is given back by `press`, once the light has reached the line.
  let given = null
  window.addEventListener('click', (event) => {
    const line = event !== given && answers(event.target, 'click')
    if (!line) return
    event.preventDefault(); event.stopImmediatePropagation()
    heard.press(number(event.target), line, event.clientX, event.clientY)
  }, true)

  // What the engine's page over this one needs to know: where the pointer is, and which element has the keys.
  window.addEventListener('pointermove', (event) => heard.move?.(event.clientX, event.clientY))
  page.documentElement.addEventListener('pointerleave', () => heard.move?.(-1, -1))
  const keys = () => { const at = page.activeElement; heard.focus?.(at && at !== page.body && at.matches(':focus-visible') ? number(at) : -1) }
  page.addEventListener('focusin', keys); page.addEventListener('focusout', () => setTimeout(keys))

  const script = page.createElement('script')
  script.textContent = `${guarded(code)}\n//# sourceURL=order.js`
  page.body.append(script)

  return {
    /** A press on an element, at once. */
    press(at, clientX = 0, clientY = 0) { all[at]?.dispatchEvent(given = new window.MouseEvent('click', { bubbles: true, cancelable: true, composed: true, view: window, clientX, clientY })) },
    /** Where an element is in the page, and how round; for what is in a button, the button. */
    box(at) {
      const one = all[at]?.closest('button, a') || all[at], box = one?.getBoundingClientRect()
      if (!box?.width) return null
      const { borderRadius: round, transform, rotate } = window.getComputedStyle(one), { a, b } = new window.DOMMatrix(transform), turn = Math.atan2(b, a) + (parseFloat(rotate) || 0) * Math.PI / 180
      const part = round === '50%' ? 1 / (Math.abs(Math.cos(turn)) + Math.abs(Math.sin(turn))) : 1, width = box.width * part, height = box.height * part   // (a disc that was turned is no larger)
      return { x: box.x + (box.width - width) / 2, y: box.y + (box.height - height) / 2, width, height, round }
    },
    /** The number of the first element a selector finds. */
    find: (selector) => number(page.querySelector(selector)),
    /** Whether a gesture there is heard, and from which line. */
    line: (at) => answers(all[at], 'click'),
    /** Without its transitions, for as long as what was done before is done again. */
    still(on) { if (on) page.head.append(this.sheet = Object.assign(page.createElement('style'), { textContent: '*, ::before, ::after { transition: none !important }' })); else this.sheet?.remove() },
    show() { frame.classList.remove('coming') },
    close() { live = false; frame.remove() },
  }
}
const said = (text) => text.replace(/^Uncaught (\w*Error: )?/, '').replace(/^Failed to execute '\w+' on '\w+': /, '')
