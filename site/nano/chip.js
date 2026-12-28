// The chip's own program, compiled to WebAssembly: the page gives it the two functions that a board would, a window to fill and its pixels
// (RGB565), and the finger. `bands` are the windows it asked for, in order, each with its pixels.
export const SIZE = 240, FROM = 16, STEP = .5, COUNT = 21, START = 11
export async function chip(lang) {
  let memory, at; const out = { bands: [], bytes: 0 }
  const env = {
    nano_window(x, y, w, h) { at = { x, y, w, h, filled: 0, picture: new ImageData(w, h) }; out.bands.push(at) },
    nano_pixels(from, count) { const p = new Uint16Array(memory.buffer, from, count), to = at.picture.data; for (let i = 0; i < count; i++) { const c = p[i], o = 4 * at.filled++; to[o] = (c >> 11) * 255 / 31; to[o + 1] = (c >> 5 & 63) * 255 / 63; to[o + 2] = (c & 31) * 255 / 31; to[o + 3] = 255 } out.bytes += 2 * count },
  }
  const code = await (await fetch(new URL(lang === 'fr' ? 'thermostat.wasm' : 'thermostat-en.wasm', import.meta.url))).arrayBuffer(), { instance: { exports: c } } = await WebAssembly.instantiate(code, { env }); memory = c.memory
  /** What the chip draws while `f` runs: its bands, and how many bytes they are. */
  const told = f => { out.bands = []; out.bytes = 0; f(); return { bands: out.bands, bytes: out.bytes, value: c.value() } }
  return { start: () => told(() => c.start()), set: v => told(() => c.set(v)), press: (x, y, down) => told(() => c.touch(x, y, down ? 1 : 0)) }
}
