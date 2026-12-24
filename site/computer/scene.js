// The picture: WebGL 2, no library. It draws the solids, the water that mirrors them, the glass, then the film.
import { tan, max, min, mix, times, undo, at, along } from './math.js'
import { model, CODES } from './model.js'
import * as G from './glsl.js'

const WIDE = 512 // the baked light lies in pictures this wide: one point for each corner of the solids, then a map of the planks
const DECKMAP = 384

export async function scene(canvas, { lang = 'en', tall: upright = false } = {}) {
  const g = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, powerPreference: 'high-performance' }); if (!g) return null
  if (!g.getExtension('EXT_color_buffer_float') && !g.getExtension('EXT_color_buffer_half_float')) return null // (the light is baked in numbers a plain texture cannot hold)
  const aniso = g.getExtension('EXT_texture_filter_anisotropic'), clock = g.getExtension('EXT_disjoint_timer_query_webgl2'), wait = g.getExtension('KHR_parallel_shader_compile')

  // ---- Programs: made all at once, and what they want is asked from them.
  const make = (v, f) => { const id = g.createProgram(), parts = [[g.VERTEX_SHADER, v], [g.FRAGMENT_SHADER, f]].map(([t, s]) => { const o = g.createShader(t); g.shaderSource(o, s); g.compileShader(o); g.attachShader(id, o); return o }); g.linkProgram(id); return { id, parts } }
  const M = model(lang, upright), PICTURE = M.measures.picture, { hull } = M
  const P = { solid: make(G.SOLID_V, G.SOLID_F({ ...M.measures.front, FACE_H: M.measures.face.h, WELL_X: hull[4] - 1.75, WELL_Z: hull[6] - 1.6 })), water: make(G.WATER_V, G.WATER_F), night: make(G.FULL, G.NIGHT_F), emit: make(G.EMIT_V, G.EMIT_F), glass: make(G.GLASS_V, G.GLASS_F), blur: make(G.FULL, G.BLUR_F), film: make(G.FULL, G.FILM_F), wood: make(G.FULL, G.WOOD_F), grain: make(G.FULL, G.GRAIN_F), bake: make(G.FULL, G.BAKE_F) }
  if (wait) for (;;) { if (Object.values(P).every(p => g.getProgramParameter(p.id, wait.COMPLETION_STATUS_KHR))) break; await new Promise(r => setTimeout(r, 8)) }
  for (const [name, p] of Object.entries(P)) {
    if (!g.getProgramParameter(p.id, g.LINK_STATUS)) throw Error(name + ': ' + (p.parts.map(o => g.getShaderInfoLog(o)).join('\n') || g.getProgramInfoLog(p.id)))
    p.want = []; const n = g.getProgramParameter(p.id, g.ACTIVE_UNIFORMS); let unit = 0
    for (let i = 0; i < n; i++) { const a = g.getActiveUniform(p.id, i), where = g.getUniformLocation(p.id, a.name), key = a.name.replace('[0]', ''); p.want.push([key, where, a.type, a.type === g.SAMPLER_2D ? unit++ : 0]) }
  }
  const SET = { [g.FLOAT]: (w, v) => g.uniform1f(w, v), [g.INT]: (w, v) => g.uniform1i(w, v), [g.FLOAT_VEC2]: (w, v) => g.uniform2fv(w, v), [g.FLOAT_VEC3]: (w, v) => g.uniform3fv(w, v), [g.FLOAT_VEC4]: (w, v) => g.uniform4fv(w, v), [g.INT_VEC4]: (w, v) => g.uniform4iv(w, v), [g.FLOAT_MAT3]: (w, v) => g.uniformMatrix3fv(w, false, v), [g.FLOAT_MAT4]: (w, v) => g.uniformMatrix4fv(w, false, v) }
  const use = (p, values) => { g.useProgram(p.id); for (const [key, where, type, unit] of p.want) { const v = values[key]; if (v === undefined) throw Error('no value for ' + key); if (type === g.SAMPLER_2D) { g.activeTexture(g.TEXTURE0 + unit); g.bindTexture(g.TEXTURE_2D, v); g.uniform1i(where, unit) } else SET[type](where, v) } }

  // ---- Textures and targets.
  const texture = (w, h, format, { data = null, mips = false, nearest = false, repeat = false, sharp = false } = {}) => {
    const t = g.createTexture(), [layout, type] = { [g.RGBA32F]: [g.RGBA, g.FLOAT], [g.RGBA16F]: [g.RGBA, g.HALF_FLOAT], [g.DEPTH_COMPONENT24]: [g.DEPTH_COMPONENT, g.UNSIGNED_INT] }[format] || [g.RGBA, g.UNSIGNED_BYTE]
    g.bindTexture(g.TEXTURE_2D, t); if (mips) g.texStorage2D(g.TEXTURE_2D, Math.floor(Math.log2(max(w, h))) + 1, format, w, h); else g.texImage2D(g.TEXTURE_2D, 0, format, w, h, 0, layout, type, data)
    for (const [k, v] of [[g.TEXTURE_MIN_FILTER, nearest ? g.NEAREST : mips ? g.LINEAR_MIPMAP_LINEAR : g.LINEAR], [g.TEXTURE_MAG_FILTER, nearest ? g.NEAREST : g.LINEAR], [g.TEXTURE_WRAP_S, repeat ? g.REPEAT : g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, repeat ? g.REPEAT : g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v)
    if (sharp && aniso) g.texParameterf(g.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, min(12, g.getParameter(aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT))); return t
  }
  const target = (color, depth) => { const f = g.createFramebuffer(); g.bindFramebuffer(g.FRAMEBUFFER, f); [].concat(color).forEach((t, i) => g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0 + i, g.TEXTURE_2D, t, 0)); if (depth) g.framebufferTexture2D(g.FRAMEBUFFER, g.DEPTH_ATTACHMENT, g.TEXTURE_2D, depth, 0); return f }
  const mips = t => { g.bindTexture(g.TEXTURE_2D, t); g.generateMipmap(g.TEXTURE_2D) }
  const none = g.createVertexArray(), fill = (p, values) => { g.bindVertexArray(none); use(p, values); g.drawArrays(g.TRIANGLES, 0, 3) }

  // ---- The solids go to the card.
  const S = M.solid, vao = g.createVertexArray(); g.bindVertexArray(vao)
  const put = (i, n, a) => { g.bindBuffer(g.ARRAY_BUFFER, g.createBuffer()); g.bufferData(g.ARRAY_BUFFER, new Float32Array(a), g.STATIC_DRAW); g.enableVertexAttribArray(i); g.vertexAttribPointer(i, n, g.FLOAT, false, 0, 0) }
  const index = a => { g.bindBuffer(g.ELEMENT_ARRAY_BUFFER, g.createBuffer()); g.bufferData(g.ELEMENT_ARRAY_BUFFER, new Uint32Array(a), g.STATIC_DRAW) }
  put(0, 3, S.where); put(1, 3, S.way); put(2, 3, S.own); put(3, 4, S.what); index(S.faces)
  const lens = g.createVertexArray(); g.bindVertexArray(lens); put(0, 3, M.glass.where); put(1, 3, M.glass.way); index(M.glass.faces)
  const quad = g.createVertexArray(); g.bindVertexArray(quad); put(0, 2, [0, 0, 1, 0, 0, 1, 1, 1]); g.bindVertexArray(null)
  const corners = [S.faces.length, M.glass.faces.length]

  // ---- Matter: wood, moulded plastic, the letters of the keys.
  g.disable(g.BLEND); g.disable(g.DEPTH_TEST)
  const wood = texture(2048, 1024, g.RGBA8, { mips: true, sharp: true }), relief = texture(2048, 1024, g.RGBA8, { mips: true, sharp: true }), grain = texture(256, 256, g.RGBA8, { mips: true, repeat: true })
  target([wood, relief]); g.drawBuffers([g.COLOR_ATTACHMENT0, g.COLOR_ATTACHMENT1]); g.viewport(0, 0, 2048, 1024); fill(P.wood, {}); mips(wood); mips(relief); target(grain); g.viewport(0, 0, 256, 256); fill(P.grain, {}); mips(grain)
  const caps = texture(768, 512, g.RGBA8, { mips: true, sharp: true })
  const letters = () => {
    const c = document.createElement('canvas'), x = c.getContext('2d'); c.width = 768; c.height = 512; x.fillStyle = '#000'; x.fillRect(0, 0, 768, 512); x.fillStyle = '#fff'; x.textBaseline = 'middle'
    M.keys.forEach(({ label, w }, i) => { const X = i % 12 * 64, Y = (i / 12 | 0) * 64, long = label.length > 1; if (!label) return; x.font = `500 ${long ? (/^F\d/.test(label) ? 26 : 19) : 34}px Fira,Inter,sans-serif`; x.textAlign = 'left'; x.save(); x.translate(X + 9, Y + (long ? 20 : 25)); x.fillText(label, 0, 0, 52); x.restore() })
    g.bindTexture(g.TEXTURE_2D, caps); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, false); g.texSubImage2D(g.TEXTURE_2D, 0, 0, 0, g.RGBA, g.UNSIGNED_BYTE, c); g.generateMipmap(g.TEXTURE_2D)
  }
  letters(); document.fonts?.load('500 20px Fira').then(letters)

  // ---- The light, baked: what the lamp cannot reach, and what bounces. It is made a little at a time while the tube warms up.
  const rows = Math.ceil(S.count / WIDE), tall = rows + DECKMAP, where = new Float32Array(WIDE * tall * 4), way = new Float32Array(WIDE * tall * 4)
  for (let i = 0; i < S.count; i++) { for (let k = 0; k < 3; k++) { where[i * 4 + k] = S.where[i * 3 + k]; way[i * 4 + k] = S.way[i * 3 + k] } where[i * 4 + 3] = 1 }
  const deck = M.deck, up = along(deck.frame, [0, 1, 0]), ax = along(deck.frame, [1, 0, 0]), az = along(deck.frame, [0, 0, 1]), o = at(deck.frame, [0, deck.y + .03, 0]), big = [deck.w + 6, deck.deep + 4]
  for (let j = 0, i = rows * WIDE * 4; j < DECKMAP; j++) for (let q = 0; q < WIDE; q++, i += 4) { const x = ((q + .5) / WIDE - .5) * big[0], z = ((j + .5) / DECKMAP - .5) * big[1]; where[i] = o[0] + ax[0] * x + az[0] * z; where[i + 1] = o[1]; where[i + 2] = o[2] + ax[2] * x + az[2] * z; where[i + 3] = 1; way[i + 1] = 1 }
  const boxes = [0, 1, 2].map(k => S.boxes.filter(b => b.group === k)), flat = new Float32Array(S.boxes.length * 8), ends = [boxes[0].length, boxes[0].length + boxes[1].length, S.boxes.length, 0]; boxes.flat().forEach((b, i) => flat.set([...b.c, b.tone, ...b.h, 0], i * 8))
  const W0 = texture(WIDE, tall, g.RGBA32F, { data: where, nearest: true }), W1 = texture(WIDE, tall, g.RGBA32F, { data: way, nearest: true }), BX = texture(2, S.boxes.length, g.RGBA32F, { data: flat, nearest: true })
  const B0 = texture(WIDE, tall, g.RGBA16F), B1 = texture(WIDE, tall, g.RGBA16F), baked = target([B0, B1]); g.drawBuffers([g.COLOR_ATTACHMENT0, g.COLOR_ATTACHMENT1])
  delete M.solid; delete M.glass // (they are on the card now)
  const HP = [PICTURE.w / 2, PICTURE.h / 2], SW = M.screen, SC = undo(SW), LAMP = at(SW, [0, 0, 7]), PART = 8, PARTS = 28; let part = 0
  const bake = () => {
    if (part >= PARTS) return false
    g.bindFramebuffer(g.FRAMEBUFFER, baked); g.viewport(0, 0, WIDE, tall); g.disable(g.DEPTH_TEST); if (part) { g.enable(g.BLEND); g.blendColor(0, 0, 0, 1 / (part + 1)); g.blendFunc(g.CONSTANT_ALPHA, g.ONE_MINUS_CONSTANT_ALPHA) }
    fill(P.bake, { WHERE: W0, WAY: W1, BOX: BX, G: M.groups.flat(), GI: M.groups.map(undo).flat(), R: ends, HULL: hull, SW, HP, FIRST: part * PART + 1, MANY: PART }); g.disable(g.BLEND); if (++part === PARTS) for (const t of [W0, W1, BX]) g.deleteTexture(t); return true
  }

  // ---- The page on the tube, as the water and the case see it.
  const pic = texture(512, Math.round(512 * PICTURE.h / PICTURE.w), g.SRGB8_ALPHA8, { mips: true }); let mean = [.4, .45, .45], exposure = 1, wanted = 1
  const small = document.createElement('canvas').getContext('2d', { willReadFrequently: true }); small.canvas.width = 16; small.canvas.height = 12
  const picture = c => {
    g.bindTexture(g.TEXTURE_2D, pic); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, false); g.texSubImage2D(g.TEXTURE_2D, 0, 0, 0, g.RGBA, g.UNSIGNED_BYTE, c); g.generateMipmap(g.TEXTURE_2D)
    small.drawImage(c, 0, 0, 16, 12); const d = small.getImageData(0, 0, 16, 12).data, s = [0, 0, 0]; for (let i = 0; i < d.length; i += 4) for (let k = 0; k < 3; k++) s[k] += (d[i + k] / 255) ** 2.2; mean = s.map(v => v / 192); const k = .5 / max(.004, .21 * mean[0] + .72 * mean[1] + .07 * mean[2]); wanted = k > 1 ? min(2.9, k ** .42) : max(.64, k ** .85) // (a dark page: the film is exposed longer, though not enough to hide that it is dark; a white one: less, or the letters of the keys would drown)
  }

  // ---- The size of everything that depends on the window.
  let w = 0, h = 0, dpr = 1, main, soft, color, depth, mirror, mirrored, halo = [], ref, samples = min(4, g.getParameter(g.MAX_SAMPLES)), kept = []
  const forget = () => { for (const [kind, o] of kept) g['delete' + kind](o); kept = [] }
  const keep = (kind, o) => { kept.push([kind, o]); return o }
  function resize(W, H, D) {
    w = max(2, Math.round(W * D)); h = max(2, Math.round(H * D)); dpr = D; if (canvas.width !== w) canvas.width = w; if (canvas.height !== h) canvas.height = h; forget()
    main = keep('Framebuffer', g.createFramebuffer()); g.bindFramebuffer(g.FRAMEBUFFER, main)
    for (const [f, a] of [[g.SRGB8_ALPHA8, g.COLOR_ATTACHMENT0], [g.DEPTH_COMPONENT24, g.DEPTH_ATTACHMENT]]) { const r = keep('Renderbuffer', g.createRenderbuffer()); g.bindRenderbuffer(g.RENDERBUFFER, r); g.renderbufferStorageMultisample(g.RENDERBUFFER, samples, f, w, h); g.framebufferRenderbuffer(g.FRAMEBUFFER, a, g.RENDERBUFFER, r) }
    color = keep('Texture', texture(w, h, g.SRGB8_ALPHA8)); depth = keep('Texture', texture(w, h, g.DEPTH_COMPONENT24, { nearest: true })); soft = keep('Framebuffer', target(color, depth))
    const rw = Math.ceil(min(w, W * 1.1) * .6), rh = Math.ceil(min(h, H * 1.1) * .6); ref = [rw, rh]; mirrored = keep('Texture', texture(rw, rh, g.SRGB8_ALPHA8, { mips: true })); const rd = keep('Renderbuffer', g.createRenderbuffer()); mirror = keep('Framebuffer', target(mirrored)); g.bindRenderbuffer(g.RENDERBUFFER, rd); g.renderbufferStorage(g.RENDERBUFFER, g.DEPTH_COMPONENT24, rw, rh); g.framebufferRenderbuffer(g.FRAMEBUFFER, g.DEPTH_ATTACHMENT, g.RENDERBUFFER, rd)
    const hw = Math.ceil(W / 9), hh = Math.ceil(H / 9); halo = [0, 1].map(() => { const t = keep('Texture', texture(hw, hh, g.RGBA16F)); return { t, f: keep('Framebuffer', target(t)), hw, hh } })
  }


  // ---- One picture.
  const timer = []; let cost = 0
  /** `rows`: the first and the last row that are seen, from the top; the others stay empty. */
  function draw({ view, eye, fov, shift, tape, cut: CUT, fill: FILL, glow, time, live, pxy, rings, focus, lensing, led, pressed = [], rows: seen = [0, 1e5] }) {
    const from = max(0, Math.floor(seen[0] * dpr)), to = min(h, Math.ceil(seen[1] * dpr)), only = on => { if (on) { g.enable(g.SCISSOR_TEST); g.scissor(0, h - to, w, max(1, to - from)) } else g.disable(g.SCISSOR_TEST) }
    const a = w / h, fy = 1 / tan(fov / 2), fx = fy / a, n = 3, f = 20000, A = -(f + n) / (f - n), B = -2 * f * n / (f - n), V = undo(view)
    const lens0 = k => [fx * k, 0, 0, 0, 0, fy * k, 0, 0, -shift[0] * k, -shift[1] * k, A, -1, 0, 0, B, 0]
    const VP = times(lens0(1), V), MV = times(times(lens0(.9), V), [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]), X = view.slice(0, 3), Y = view.slice(4, 7), Z = view.slice(8, 11)
    const RAY = [...X.map(v => v / fx), ...Y.map(v => v / fy), ...Z.map((v, i) => -v - X[i] * shift[0] / fx - Y[i] * shift[1] / fy)]
    exposure = live ? mix(exposure, wanted, .05) : wanted; const light = { SC, HP, LAMP, PIC: pic, AVG: mean, EYE: eye, GLOW: glow, TIME: time, KEY: 26 * exposure }
    if (clock && timer.length < 3) { const q = g.createQuery(); g.beginQuery(clock.TIME_ELAPSED_EXT, q); timer.push(q); draw.timed = q } else draw.timed = null
    const more = part < PARTS; if (more) { bake(); bake() }
    g.enable(g.DEPTH_TEST); g.depthFunc(g.LEQUAL); g.disable(g.BLEND)
    const down = [0, 1, 2, 3].flatMap(i => (pressed[i] ? [pressed[i].i, pressed[i].v] : [-9, 0])), solids = (vp, e, flip) => { g.bindVertexArray(vao); use(P.solid, { ...light, VP: vp, EYE: e, B0, B1, WOOD: wood, RELIEF: relief, GRAIN: grain, CAPS: caps, DK: undo(deck.frame), DECK: [...big, rows / tall, 1], MIRROR: flip, LED: led, DOWN: down, KEYS: along(M.groups[2], [0, 1, 0]) }); g.drawElements(g.TRIANGLES, corners[0], g.UNSIGNED_INT, 0) }
    g.bindFramebuffer(g.FRAMEBUFFER, mirror); g.viewport(0, 0, ...ref); g.clearColor(0, 0, 0, 0); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT); solids(MV, [eye[0], -eye[1], eye[2]], 1)
    g.bindVertexArray(quad); use(P.emit, { VP: MV, SW, HP, PIC: pic, GLOW: glow, SOFT: .4 }); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); mips(mirrored)
    g.bindFramebuffer(g.FRAMEBUFFER, main); g.viewport(0, 0, w, h); only(true); g.clearColor(0, 0, 0, 1); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT)
    solids(VP, eye, 0); g.bindVertexArray(quad); use(P.water, { ...light, VP, REF: mirrored, MV, RING: rings, PLANE: [2, -46], DK: undo(deck.frame), HALF: [deck.w / 2, deck.deep / 2], LIVE: live }); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); fill(P.night, { ...light, RAY })
    g.bindVertexArray(lens); use(P.glass, { ...light, VP, TAPE: tape, LINE: (devicePixelRatio || 1) > 1.4 ? 2.3 : 3, CUT, PXY: pxy, FILL, BOW: M.bow }); g.drawElements(g.TRIANGLES, corners[1], g.UNSIGNED_INT, 0)
    g.bindFramebuffer(g.READ_FRAMEBUFFER, main); g.bindFramebuffer(g.DRAW_FRAMEBUFFER, soft); g.blitFramebuffer(0, 0, w, h, 0, 0, w, h, g.COLOR_BUFFER_BIT, g.NEAREST); g.blitFramebuffer(0, 0, w, h, 0, 0, w, h, g.DEPTH_BUFFER_BIT, g.NEAREST)
    g.invalidateFramebuffer(g.READ_FRAMEBUFFER, [g.COLOR_ATTACHMENT0, g.DEPTH_ATTACHMENT]); g.disable(g.DEPTH_TEST); only(false)
    // the halo: the picture alone, small, blurred twice
    const { hw, hh } = halo[0]; g.bindFramebuffer(g.FRAMEBUFFER, halo[0].f); g.viewport(0, 0, hw, hh); g.clearColor(0, 0, 0, 0); g.clear(g.COLOR_BUFFER_BIT); g.bindVertexArray(quad); use(P.emit, { VP, SW, HP, PIC: pic, GLOW: glow * .06, SOFT: 3.5 }); g.drawArrays(g.TRIANGLE_STRIP, 0, 4)
    for (const k of [1, 2.2, 4]) for (const [i, d] of [[1, [k / hw, 0]], [0, [0, k / hh]]]) { g.bindFramebuffer(g.FRAMEBUFFER, halo[i].f); fill(P.blur, { A: halo[1 - i].t, STEP: d }) }
    g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, w, h); only(true); fill(P.film, { A: color, Z: depth, HALO: halo[0].t, SIZE: [w, h], PROJ: [A, B], FOCUS: focus, LENS: lensing, TIME: time, LIVE: live, DPR: dpr }); only(false)
    if (draw.timed) g.endQuery(clock.TIME_ELAPSED_EXT)
    while (timer.length && g.getQueryParameter(timer[0], g.QUERY_RESULT_AVAILABLE)) { const q = timer.shift(), ms = g.getQueryParameter(q, g.QUERY_RESULT) / 1e6; g.deleteQuery(q); if (!g.getParameter(clock.GPU_DISJOINT_EXT)) cost = cost ? mix(cost, ms, .1) : ms }
    return more
  }
  return { g, M, SW, SC, draw, resize, picture, key: code => CODES.indexOf(code), get cost() { return cost }, get baking() { return part < PARTS }, get size() { return [w, h, dpr] } }
}
