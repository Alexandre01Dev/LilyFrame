// LilyFrame in a web page: the engine (lilyframe_wasm.wasm) lays out and draws a page of its own; this gives it its files, the
// time and the input, and its picture to a WebGL 2 texture. Nothing of the page is an element of the browser's.
const text = new TextEncoder(), said = new TextDecoder()

/** Loads the engine. `world`: what runs the page's scripts ({ call(name, arg), changed(), changes() }), or none. */
export async function engine(address, world = null) {
  let answer = new Uint8Array(0), e
  const read = (at, length) => said.decode(new Uint8Array(e.memory.buffer, at, length))
  const env = {
    now: () => performance.now(), today: () => Date.now(),
    log: (at, length) => console.warn('LilyFrame:', read(at, length)),
    call: (name, n, arg, a) => { answer = text.encode(world?.call(read(name, n), read(arg, a)) ?? ''); return answer.length },
    changed: () => world?.changed() ? 1 : 0,
    changes: () => { const all = world?.changes() ?? []; answer = all.length ? text.encode(JSON.stringify(all)) : new Uint8Array(0); return answer.length },
    take: (into) => new Uint8Array(e.memory.buffer, into, answer.length).set(answer),
  }
  const times = {}, t0 = performance.now()
  const bytes = await (await fetch(address)).arrayBuffer(); times.fetched = performance.now() - t0
  const t1 = performance.now(), { instance } = await WebAssembly.instantiate(bytes, { env }); e = instance.exports; times.compiled = performance.now() - t1
  return new Engine(e, world, times, read)
}

class Engine {
  constructor(e, world, times, read) { Object.assign(this, { e, world, times, read, size: [0, 0], scale: 1, drawn: 0, uploaded: 0 }) }

  /** Bytes or a text copied where the engine takes them. */
  give(what) { const bytes = typeof what === 'string' ? text.encode(what) : new Uint8Array(what), at = this.e.lf_room(bytes.length); new Uint8Array(this.e.memory.buffer, at, bytes.length).set(bytes); return [at, bytes.length] }
  said() { return this.read(this.e.lf_text(), this.e.lf_text_length()) }

  /** A file of the site (`/site`), before the page is opened. */
  put(path, bytes) { this.e.lf_put(...this.give('/site/' + path), ...this.give(bytes)) }

  /** A font for the texts whose page has none for them: there is no system's to take. */
  font(bytes) { if (!this.e.lf_font(...this.give(bytes))) throw Error('not a font') }

  open(page, width, height, scale, { clear = 0 } = {}) {
    const t = performance.now(), ok = this.e.lf_open(...this.give(page), width, height, scale, clear, this.world ? 1 : 0)
    if (!ok) throw Error(this.said())
    this.size = [width, height]; this.scale = scale; this.times.opened = performance.now() - t
  }

  resize(width, height, scale) { this.size = [width, height]; this.scale = scale; this.e.lf_resize(width, height, scale) }

  /** Whether there is a reason to draw: something changed outside, or the page moves by itself. */
  wanted() { if (this.world?.changed()) return true; const wait = this.e.lf_wait(); return wait >= 0 && wait <= 1 }

  /** A frame: laid out, drawn where it changed. The rectangles drawn. */
  frame() {
    const t0 = performance.now(); if (this.e.lf_lay_out()) throw Error(this.said())
    const t1 = performance.now(), count = this.e.lf_draw(), t2 = performance.now()
    this.last = { layout: t1 - t0, paint: t2 - t1 }; if (count) this.drawn++
    return count ? new Uint32Array(this.e.memory.buffer.slice(this.e.lf_changed(), this.e.lf_changed() + count * 16)) : null
  }

  get width() { return this.e.lf_width() }
  get height() { return this.e.lf_height() }
  /** The picture's bytes, blue first, alpha last, multiplied by it: in place, until the next call. */
  pixels() { return new Uint8Array(this.e.memory.buffer, this.e.lf_pixels(), this.width * this.height * 4) }

  /** The rectangles drawn copied to a texture of `g`, a WebGL 2 context's. */
  upload(g, texture, changed) {
    const { width, height } = this, t = performance.now(); g.bindTexture(g.TEXTURE_2D, texture)
    g.pixelStorei(g.UNPACK_ALIGNMENT, 4); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, false); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)
    if (texture.w !== width || texture.h !== height) {
      g.texImage2D(g.TEXTURE_2D, 0, g.RGBA8, width, height, 0, g.RGBA, g.UNSIGNED_BYTE, this.pixels()); texture.w = width; texture.h = height
      for (const [name, value] of [[g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, name, value)
    } else {
      const all = new Uint8Array(this.e.memory.buffer), from = this.e.lf_pixels(); g.pixelStorei(g.UNPACK_ROW_LENGTH, width)
      for (let i = 0; i < changed.length; i += 4) { const [x, y, w, h] = changed.subarray(i, i + 4); g.texSubImage2D(g.TEXTURE_2D, 0, x, y, w, h, g.RGBA, g.UNSIGNED_BYTE, all, from + (y * width + x) * 4) }
      g.pixelStorei(g.UNPACK_ROW_LENGTH, 0)
    }
    this.last.upload = performance.now() - t
  }

  /** The pointer: 'move', 'down', 'up', 'leave' or 'wheel' at a point of the page. */
  pointer(kind, x, y, button = 0, mods = 0, notches = 0) { this.e.lf_pointer({ move: 0, down: 1, up: 2, wheel: 3, leave: 4 }[kind], x, y, button, notches, mods) }
  /** A key as the browser tells it: whether the page took it. */
  key(event, down = event.type === 'keydown') {
    const number = KEYS[event.code] ?? (event.key.length === 1 ? event.key.toUpperCase().charCodeAt(0) : -1); if (number < 0) return false
    const mods = event.shiftKey | event.ctrlKey << 1 | event.altKey << 2 | event.metaKey << 3
    return !!this.e.lf_key(number, down ? event.repeat ? 2 : 1 : 0, mods, event.key.length === 1 ? event.key.codePointAt(0) : 0)
  }
  /** HTML read by the engine: `["tag", [name, value, …], [children]]`, or a string for a text. */
  parse(html, within = 'div') { this.e.lf_read(...this.give(html), ...this.give(within)); return JSON.parse(this.said()) }
}

/** The keys that type nothing, by GLFW's numbers. */
const KEYS = { Escape: 256, Enter: 257, Tab: 258, Backspace: 259, Insert: 260, Delete: 261, ArrowRight: 262, ArrowLeft: 263, ArrowDown: 264, ArrowUp: 265, PageUp: 266, PageDown: 267, Home: 268, End: 269, Space: 32, ShiftLeft: 340, ControlLeft: 341, AltLeft: 342, MetaLeft: 343, ShiftRight: 344, ControlRight: 345, AltRight: 346, MetaRight: 347 }

/** Draws a texture of the engine's over a whole WebGL 2 picture. */
export function over(g) {
  const shader = (kind, code) => { const s = g.createShader(kind); g.shaderSource(s, '#version 300 es\n' + code); g.compileShader(s); if (!g.getShaderParameter(s, g.COMPILE_STATUS)) throw Error(g.getShaderInfoLog(s)); return s }
  const p = g.createProgram(); g.attachShader(p, shader(g.VERTEX_SHADER, 'out vec2 at; void main(){ vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1); at = vec2(c.x, 1. - c.y); gl_Position = vec4(c * 2. - 1., 0, 1); }'))
  g.attachShader(p, shader(g.FRAGMENT_SHADER, 'precision mediump float; uniform sampler2D page; in vec2 at; out vec4 color; void main(){ color = texture(page, at).bgra; }')); g.linkProgram(p)
  const texture = g.createTexture(), none = g.createVertexArray()
  const show = () => {
    g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, g.drawingBufferWidth, g.drawingBufferHeight); g.disable(g.DEPTH_TEST); g.disable(g.CULL_FACE); g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA)
    g.useProgram(p); g.bindVertexArray(none); g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, texture); g.drawArrays(g.TRIANGLE_STRIP, 0, 4)
    g.disable(g.BLEND); g.enable(g.DEPTH_TEST); g.bindVertexArray(null)
  }
  return { texture, show }
}
