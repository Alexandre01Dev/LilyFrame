// The same page drawn by LilyFrame itself: its engine (../../../unbound/gl/), in a worker, lays the page out and gives what to draw in
// WebGL; the visitor's script runs there too, on LilyFrame's own document. It lies over the browser's page (frame.js), which stays under
// it to take the pointer, the keys and the focus, and to speak to screen readers. If the engine stops, that page is simply seen again.
const HOME = '../../../unbound/gl/', here = import.meta.url
let ready = null, engine = null

/** The engine's two modules, brought once. */
const bring = () => (ready ||= Promise.all([import(HOME + 'engine.js'), import(HOME + 'surface.js')]))

/** Whether this browser can, and whether the way to it is wide enough (the engine weighs three megabytes). */
export const possible = () => typeof WebGL2RenderingContext === 'function' && typeof DecompressionStream === 'function' && typeof OffscreenCanvas === 'function'
  && !navigator.connection?.saveData && !/2g/.test(navigator.connection?.effectiveType)

/** The canvas over each place, for all the pages drawn there one after the other: it is long to make ready, a page is not. It is clear, and
 *  the browser's page is seen through it, as long as no page of it is shown. */
const views = new WeakMap()
async function view(place) {
  const [{ Engine }, { Surface }] = await bring()
  engine ||= new Engine()
  if (!views.has(place)) {
    const canvas = document.createElement('canvas')
    canvas.setAttribute('aria-hidden', 'true')
    place.append(canvas)
    try {
      const surface = new Surface(canvas), one = { canvas, surface }
      surface.input.end(); canvas.removeAttribute('tabindex')   // (the page under it has the pointer and the keys)
      one.sized = new Promise((then) => { surface.onsize = (...size) => { if (!size[0] || !size[1]) return; one.size = size; for (const { page } of surface.layers) page.resize(...size); then() } })
      views.set(place, one)
    } catch (error) { canvas.remove(); throw error }
  }
  const one = views.get(place)
  await one.sized
  return one
}
/** The canvas goes, and its memory with it. */
export function leave(place) {
  const { canvas, surface } = views.get(place) || {}
  if (!surface) return
  views.delete(place)
  for (const { page } of [...surface.layers]) page.close()
  surface.end(); surface.gl.getExtension('WEBGL_lose_context')?.loseContext(); canvas.remove()
}

/** `open({ place, address, code, presses, heard })` → `{ press, move, show, close }`, with the page's first picture there but not shown;
 *  null when one left meanwhile. `presses`: the gestures done before, done again there. `heard`: `step({ line, what, number })`,
 *  `fault(text)`, `stopped()`. */
export async function open({ place, address, code, presses, heard }) {
  const one = await view(place), { canvas, surface } = one, [width, height, scale] = one.size, ends = new AbortController()
  const page = engine.open({ address, width, height, scale, program: new URL('program.js', here).href, given: { address, code, presses } })
  const layer = surface.add(page), close = () => page.close(), stopped = () => { if (!ends.signal.aborted) { close(); heard.stopped() } }
  layer.shown = false
  page.on('message', ({ data }) => { if (ends.signal.aborted) return; if (data.step) heard.step(data.step); if (data.fault) heard.fault(data.fault) })
  const closed = new Promise((then) => page.on('closed', () => { ends.abort(); then() }))
  try {
    await Promise.race([closed, Promise.all([page.ready, new Promise((then) => page.on('frame', then))]), new Promise((_, no) => setTimeout(no, 12000, Error('The engine did not answer.')))])
  } catch (error) { close(); throw error }
  if (ends.signal.aborted) return null
  page.resize(...one.size)                                    // (what is said while a document opens is not always heard)
  page.on('failed', stopped)
  canvas.addEventListener('webglcontextlost', stopped, { signal: ends.signal })
  return {
    press: (...at) => page.send({ press: at }),
    move: (x, y) => (x < 0 ? page.leave() : page.pointer(0, x, y)),
    show() { layer.shown = true; if (surface.inSight) page.resume(); surface.paint() },
    close,
  }
}
