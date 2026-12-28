// The picture of the game: raw WebGL 2, no library. Each picture is drawn twice, first upside down for the water, then as it is.
import * as code from './shaders.js'
import { Cast } from './cast.js'
const { sin, cos, tan, min, max, round, floor, hypot, PI } = Math

/** Matrices by columns: a times b, then a few that place things. */
const times = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]; return o }
export const place = ([x, y, z], turn = 0, size = 1, lean = 0, roll = 0) => { const [s, c, sl, cl, sr, cr] = [sin(turn), cos(turn), sin(lean), cos(lean), sin(roll), cos(roll)]; const Y = [c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1], X = [1, 0, 0, 0, 0, cl, sl, 0, 0, -sl, cl, 0, 0, 0, 0, 1], Z = [cr, sr, 0, 0, -sr, cr, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], m = times(times(Y, X), Z); for (let i = 0; i < 12; i++) m[i] *= size; m[12] = x; m[13] = y; m[14] = z; return m }
const ONE = place([0, 0, 0]), FIELD = 60 * PI / 180

/** Others may stand in the picture too: `extras` holds them. Each may have any of these, and nothing else is asked of it.
 *    start(picture)             the card is new, or was lost: make programs (`picture.program`) and textures here
 *    shine(s, view)             a lit screen, once a picture: { at, power, tint, soon } or null. It lights what is around it (three at most)
 *    solids(part, s, turned)    part(name, matrix) draws a thing of the world's own mesh (see `things` in world.js); once for the water's mirror, once for good
 *    stand(picture, s, turned)  the same with a program of one's own, among the solids: the depth is there, so what is behind a wall is hidden
 *    draw(picture, s)           last of all, before the page's glass: what one holds
 *  `s` is the game (play.js), `picture.view` has right, up, ahead, VP and f. Leave the depth test on, blending off and no vertex array behind you. */
export class Picture {
  constructor(canvas, world) {
    const g = this.g = canvas.getContext('webgl2', { alpha: false, antialias: true, powerPreference: 'high-performance' }); if (!g) throw Error('no WebGL 2')
    Object.assign(this, { canvas, world, fine: 1, slow: 0, w: 0, h: 0, extras: [], cast: new Cast(world) }); this.start()
    canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); this.lost = true }); canvas.addEventListener('webglcontextrestored', () => { this.lost = false; this.w = 0; this.start(); this.size(...this.asked) })
  }
  /** A program for the card. All are asked for first, then waited for, so that the card can prepare them side by side. */
  program(v, f) {
    const { g } = this, p = g.createProgram(); for (const [type, text] of [[g.VERTEX_SHADER, v], [g.FRAGMENT_SHADER, f]]) { const s = g.createShader(type); g.shaderSource(s, text); g.compileShader(s); g.attachShader(p, s) }
    g.linkProgram(p); const one = { p, u: {} }; this.programs.push(one); this.set = false; return one
  }
  /** True once every program is there; before that nothing is drawn, and nothing waits. */
  ready() {
    if (this.set) return true; const { g, programs: all } = this, later = g.getExtension('KHR_parallel_shader_compile'); if (later && !all.every(({ p }) => g.getProgramParameter(p, later.COMPLETION_STATUS_KHR))) return false
    for (const { p, u } of all.splice(0)) this.names(p, u); return this.set = true
  }
  names(p, u) {
    const { g } = this; if (!g.getProgramParameter(p, g.LINK_STATUS)) throw Error(g.getAttachedShaders(p).map((s) => g.getShaderInfoLog(s)).join('\n') + g.getProgramInfoLog(p))
    for (let i = 0; i < g.getProgramParameter(p, g.ACTIVE_UNIFORMS); i++) { const { name } = g.getActiveUniform(p, i); u[name.replace('[0]', '')] = g.getUniformLocation(p, name) }
  }
  start() {
    const { g, world } = this; this.set = false; this.programs = []; this.known = new Set()
    this.solid = this.program(code.SOLID_V, code.SOLID_F); this.sky = this.program(code.SKY_V, code.SKY_F); this.water = this.program(code.WATER_V, code.WATER_F); this.glow = this.program(code.GLOW_V, code.GLOW_F); this.small = this.program(code.SKY_V, code.SMALL_F); this.soft = this.program(code.SKY_V, code.SOFT_F); this.glass = this.program(code.GLASS_V, code.GLASS_F)
    this.none = g.createVertexArray(); this.vao = g.createVertexArray(); g.bindVertexArray(this.vao); this.corners = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, this.corners); g.bufferData(g.ARRAY_BUFFER, world.mesh.data, g.STATIC_DRAW); g.bindBuffer(g.ELEMENT_ARRAY_BUFFER, g.createBuffer()); g.bufferData(g.ELEMENT_ARRAY_BUFFER, world.mesh.index, g.STATIC_DRAW)
    for (const [n, count, type, at] of [[0, 3, g.FLOAT, 0], [1, 4, g.UNSIGNED_BYTE, 12], [2, 4, g.UNSIGNED_BYTE, 16], [3, 4, g.UNSIGNED_BYTE, 20], [4, 4, g.UNSIGNED_BYTE, 24], [5, 2, g.FLOAT, 28]]) { g.enableVertexAttribArray(n); g.vertexAttribPointer(n, count, type, type !== g.FLOAT, 36, at) }
    this.flames = g.createVertexArray(); g.bindVertexArray(this.flames); this.flameData = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, this.flameData); g.bufferData(g.ARRAY_BUFFER, 32 * 32, g.DYNAMIC_DRAW); for (const n of [0, 1]) { g.enableVertexAttribArray(n); g.vertexAttribPointer(n, 4, g.FLOAT, false, 32, n * 16); g.vertexAttribDivisor(n, 1) } g.bindVertexArray(null)
    // (How high the ground is, one dot for a square metre: the water is thin over what is just under it.)
    this.ground = g.createTexture(); g.bindTexture(g.TEXTURE_2D, this.ground); this.soundings()
    for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v)
    this.cast.start(this); this.mirror = g.createTexture(); this.blank = g.createTexture(); g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.blank); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, 1, 1, 0, g.RGBA, g.UNSIGNED_BYTE, new Uint8Array(4)); this.frame = g.createFramebuffer(); this.depth = g.createRenderbuffer(); this.copy = null; this.softs = []
  }
  /** Tells the water how high the ground is now. */
  soundings() { const { g, world } = this, b = new Uint8Array(world.wide * world.long); world.top.forEach((v, i) => { b[i] = min(255, max(0, round((v + 2) / 5 * 255))) }); g.bindTexture(g.TEXTURE_2D, this.ground); g.pixelStorei(g.UNPACK_ALIGNMENT, 1); g.texImage2D(g.TEXTURE_2D, 0, g.R8, world.wide, world.long, 0, g.RED, g.UNSIGNED_BYTE, b); g.pixelStorei(g.UNPACK_ALIGNMENT, 4) }
  /** The light of the lamps, when it is ready: it comes a little after the first picture. */
  relight() { const { g, world } = this; g.bindBuffer(g.ARRAY_BUFFER, this.corners); g.bufferData(g.ARRAY_BUFFER, world.mesh.data, g.STATIC_DRAW) }

  size(width, height, dpr) {
    this.asked = [width, height, dpr]; const { g, canvas } = this, w = max(2, round(width * dpr * this.fine)), h = max(2, round(height * dpr * this.fine)); if (this.w === w && this.h === h) return
    this.w = canvas.width = w; this.h = canvas.height = h; const mw = this.mw = max(2, round(w * 0.5)), mh = this.mh = max(2, round(h * 0.5)), levels = floor(Math.log2(max(mw, mh))) + 1
    g.deleteTexture(this.mirror); this.mirror = g.createTexture(); g.bindTexture(g.TEXTURE_2D, this.mirror); g.texStorage2D(g.TEXTURE_2D, levels, g.RGBA8, mw, mh); for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v)
    g.bindRenderbuffer(g.RENDERBUFFER, this.depth); g.renderbufferStorage(g.RENDERBUFFER, g.DEPTH_COMPONENT24, mw, mh); g.bindFramebuffer(g.FRAMEBUFFER, this.frame); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, this.mirror, 0); g.framebufferRenderbuffer(g.FRAMEBUFFER, g.DEPTH_ATTACHMENT, g.RENDERBUFFER, this.depth); g.bindFramebuffer(g.FRAMEBUFFER, null)
    // for the glass: a copy of the picture, and two small ones to soften it
    const sheet = (w, h, kind) => { const t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); g.texStorage2D(g.TEXTURE_2D, 1, kind, w, h); for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v); return t }
    g.deleteTexture(this.copy); for (const v of this.softs) { g.deleteTexture(v.t); g.deleteFramebuffer(v.f) } this.copy = sheet(w, h, g.RGB8); this.sw = max(1, round(w / 4)); this.sh = max(1, round(h / 4))
    this.softs = [0, 1].map(() => { const t = sheet(this.sw, this.sh, g.RGBA8), f = g.createFramebuffer(); g.bindFramebuffer(g.FRAMEBUFFER, f); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, t, 0); return { t, f } }); g.bindFramebuffer(g.FRAMEBUFFER, null)
  }

  /** One picture of `s`, the state of the game (see play.js). `panes`: the pieces of the page that want glass (see visor.js). */
  draw(s, panes = []) {
    if (this.lost || !this.w) return false; for (const e of this.extras) if (!this.known.has(e)) { this.known.add(e); e.start?.(this) } if (!this.ready()) return false; const { g, world, w, h, extras } = this, { eye, turn, nod } = s
    const near = 0.06, far = 320, f = (s.zoom ?? 1) / max(tan(FIELD / 2), min(0.95, tan(0.62) * h / w)), [st, ct, sn, cn] = [sin(turn), cos(turn), sin(nod), cos(nod)]
    const right = [ct, 0, st], ahead = [st * cn, sn, -ct * cn], up = [-st * sn, cn, ct * sn], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    const view = new Float32Array([right[0], up[0], -ahead[0], 0, right[1], up[1], -ahead[1], 0, right[2], up[2], -ahead[2], 0, -dot(right, eye), -dot(up, eye), dot(ahead, eye), 1]), lens = new Float32Array([f * h / w, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, 2 * far * near / (near - far), 0]), VP = times(lens, view), ray = new Float32Array([...right.map((v) => v * w / h / f), ...up.map((v) => v / f), ...ahead])
    this.view = { right, up, ahead, VP, f, hand: null }; const screens = extras.map((e) => e.shine?.(s, this.view)).filter(Boolean).slice(0, 3), pages = new Float32Array(12), tints = new Float32Array(12); screens.forEach((v, i) => { pages.set([...v.at, v.power], i * 4); tints.set([...v.tint, v.soon ?? 0.5], i * 4) })
    const lamps = new Float32Array(20), wisps = new Float32Array(12), bows = new Float32Array(20); world.lamps.forEach((l, i) => lamps.set([...l.light, s.lamps[i]], i * 4)); s.wisps.slice(0, 3).forEach((v, i) => wisps.set([v.x, v.y, v.z, v.power], i * 4)); s.pads.forEach((v, i) => { if (v.power > 0) bows.set([v.x - sin(v.turn) * 0.76, v.y + 0.62, v.z - cos(v.turn) * 0.76, v.power], i * 4) })
    const hand = this.view.hand = [eye[0] + right[0] * 0.42 + ahead[0] * 0.7, eye[1] - 0.35, eye[2] + right[2] * 0.42 + ahead[2] * 0.7]; this.lights = { lamps, wisps, bows }
    // ---- the flames, for the soft light around them
    const flames = []; world.lamps.forEach((l, i) => { if (s.lamps[i] > 0.01) flames.push(...l.light, 1.5, 1, 0.52, 0.16, 0.62 * s.lamps[i]) }); for (const v of s.wisps) if (v.power > 0.01) flames.push(v.x, v.y, v.z, 0.95, 0.3, 0.75, 0.95, 0.55 * v.power); for (const v of s.pads) if (v.power > 0.01) flames.push(v.x - sin(v.turn) * 0.76, v.y + 0.42, v.z - cos(v.turn) * 0.76, 0.6, 1, 0.52, 0.16, 0.6 * v.power)
    for (const e of extras) e.halo?.(s, flames); if (flames.length) { g.bindBuffer(g.ARRAY_BUFFER, this.flameData); g.bufferSubData(g.ARRAY_BUFFER, 0, new Float32Array(flames.slice(0, 256))) }

    this.cast.step(this, s, this.settled); g.activeTexture(g.TEXTURE0)
    const pass = (turned) => {
      const { p, u } = this.solid; g.useProgram(p); g.uniformMatrix4fv(u.VP, false, VP); g.uniform1f(u.Level, s.water); g.uniform1f(u.Turned, turned); g.uniform1f(u.T, s.time); g.uniform3fv(u.Eye, eye); g.uniform3fv(u.Hand, hand); g.uniform1f(u.Power, s.glow); g.uniform1f(u.Mist, 0.0105); g.uniform4fv(u.Lamp, lamps); g.uniform4fv(u.Wisp, wisps); g.uniform4fv(u.Bow, bows); g.uniform4fv(u.Page, pages); g.uniform4fv(u.Tint, tints)
      g.enable(g.DEPTH_TEST); g.depthMask(true); g.disable(g.BLEND); g.enable(g.CULL_FACE); g.frontFace(turned ? g.CW : g.CCW); g.bindVertexArray(this.vao)
      const part = (name, m) => { const [from, count] = world.parts[name]; g.uniformMatrix4fv(u.M, false, m); g.drawElements(g.TRIANGLES, count, g.UNSIGNED_INT, from * 4) }; part('ground', ONE)
      for (const v of s.pads) if (v.out) part('pad-' + v.who, place([v.x, v.y, v.z], v.turn, 1, v.lean, v.roll)); this.cast.solids(this, u, part, place, turned); for (const v of s.wisps) if (v.power > 0.02) part('wisp', place([v.x, v.y, v.z], v.turn, 0.6 + 0.4 * v.power))
      for (const v of s.finds) if (!v.taken) part(v.kind, place([v.x, v.y, v.z], s.time * 0.8 + v.x, v.kind === 'net' ? 0.75 : 1)); for (const v of s.decks) part('deck', place([v.x, v.y, v.z], v.turn)); for (const e of extras) e.solids?.(part, s, turned)
      g.disable(g.CULL_FACE); for (const e of extras) e.stand?.(this, s, turned); g.useProgram(this.sky.p); g.uniformMatrix3fv(this.sky.u.Ray, false, ray); g.uniform1f(this.sky.u.Turned, turned); g.depthFunc(g.LEQUAL); g.bindVertexArray(this.none); g.drawArrays(g.TRIANGLES, 0, 3)
    }, glows = (turned) => { if (!flames.length) return; const { p, u } = this.glow; g.useProgram(p); g.uniformMatrix4fv(u.VP, false, VP); g.uniform3fv(u.Right, right); g.uniform3fv(u.Up, up); g.uniform1f(u.Turned, turned); g.uniform1f(u.Level, s.water); g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE); g.depthMask(false); g.disable(g.CULL_FACE); g.bindVertexArray(this.flames); g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, flames.length / 8); g.depthMask(true); g.disable(g.BLEND) }

    // (the mirror is not read while it is drawn: a card refuses it, even from a place that no solid uses)
    g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.blank); g.bindFramebuffer(g.FRAMEBUFFER, this.frame); g.viewport(0, 0, this.mw, this.mh); g.clearColor(0.02, 0.07, 0.09, 1); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT); pass(1); glows(1); g.bindFramebuffer(g.FRAMEBUFFER, null); g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.mirror); g.generateMipmap(g.TEXTURE_2D)
    g.viewport(0, 0, w, h); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT); pass(0)
    { const { p, u } = this.water; g.useProgram(p); g.uniformMatrix4fv(u.VP, false, VP); g.uniform1f(u.Level, s.water); g.uniform3fv(u.Eye, eye); g.uniform1f(u.T, s.time); g.uniform1f(u.Mist, 0.0105); g.uniform2f(u.Res, w, h); g.uniform2f(u.Map, world.wide, world.long); g.uniform4fv(u.Ring, s.rings); g.uniform1i(u.Mirror, 0); g.uniform1i(u.Ground, 1); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, this.ground); g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.mirror); g.enable(g.BLEND); g.blendFunc(g.SRC_ALPHA, g.ONE_MINUS_SRC_ALPHA); g.disable(g.CULL_FACE); g.bindVertexArray(this.none); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); g.disable(g.BLEND) }
    glows(0)
    // ---- what is in the hand, always in front
    if (s.held) { const { p, u } = this.solid, { kind, at: [aside, below, front], turn: a, lean = 0, size } = s.held, at = [min(aside, front * w / h / f - 0.07), below, front]; g.useProgram(p); g.uniform1f(u.Turned, 0); g.clear(g.DEPTH_BUFFER_BIT); g.enable(g.CULL_FACE); g.frontFace(g.CCW); g.bindVertexArray(this.vao); const m = place([0, 1, 2].map((i) => eye[i] + right[i] * at[0] + up[i] * at[1] + ahead[i] * at[2]), -turn + a, size, lean), [from, count] = world.parts[kind]; g.uniform3fv(u.Hand, [0, 1, 2].map((i) => eye[i] + right[i] * (at[0] - 0.5) + up[i] * 0.35 + ahead[i] * (at[2] - 0.55))); g.uniform1f(u.Power, max(1.1, s.glow * 0.6)); g.uniformMatrix4fv(u.M, false, m); g.drawElements(g.TRIANGLES, count, g.UNSIGNED_INT, from * 4); g.disable(g.CULL_FACE) }
    for (const e of extras) e.draw?.(this, s)
    if (panes.length) this.pane(s, panes, f); g.bindVertexArray(null); return true
  }

  /** The glass of the page's pieces, last of all: the picture so far is copied and softened, then each piece is cut out of it. */
  pane(s, panes, f) {
    const { g, w, h, sw, sh, softs, copy, view: { right, up, ahead }, asked } = this, k = w / asked[0]; g.disable(g.DEPTH_TEST); g.disable(g.CULL_FACE); g.bindVertexArray(this.none); g.activeTexture(g.TEXTURE0)
    g.bindTexture(g.TEXTURE_2D, copy); g.copyTexSubImage2D(g.TEXTURE_2D, 0, 0, 0, 0, 0, w, h); g.viewport(0, 0, sw, sh); const wide = panes[0].blur * k / 4
    for (const [{ p, u }, to, from, x, y] of [[this.small, softs[0], copy, 1 / w, 1 / h], [this.soft, softs[1], softs[0].t, wide / sw, 0], [this.soft, softs[0], softs[1].t, 0, wide / sh]]) { g.useProgram(p); g.bindFramebuffer(g.FRAMEBUFFER, to.f); g.bindTexture(g.TEXTURE_2D, from); g.uniform1i(u.From, 0); g.uniform2f(u.Step, x, y); g.drawArrays(g.TRIANGLES, 0, 3) }
    // ---- the flames, where they stand on the screen; one that is behind lights from its side, less and less
    const flames = [], add = ([x, y, z], power, reach, hue) => { const v = [x - s.eye[0], y - s.eye[1], z - s.eye[2]], dot = (a) => a[0] * v[0] + a[1] * v[1] + a[2] * v[2], r = dot(right), t = dot(up), a = dot(ahead), l = hypot(r, t, a), front = a / l, seen = min(1, max(0, (front + 0.3) / 0.6)); if (power * seen < 0.01 || flames.length > 15) return; const side = hypot(r, t) || 1, at = front > 0.12 ? [r / a * f, t / a * f] : [r / side * 9, t / side * 9]; flames.push({ at: [w / 2 + at[0] * h / 2, h / 2 + at[1] * h / 2, power * seen / (1 + (l / 10) ** 2), reach * h], hue }) }
    if (s.held?.kind === 'lantern') add([0, 1, 2].map((i) => s.eye[i] + right[i] * 0.6 - up[i] * 0.38 + ahead[i] * 0.96), 0.75, 0.42, [1, 0.72, 0.36]); s.lamps.forEach((v, i) => v > 0.01 && add(this.world.lamps[i].light, 2.1 * v, 0.75, [1, 0.74, 0.38])); for (const v of s.wisps) if (v.power > 0.01) add([v.x, v.y, v.z], 1.1 * v.power, 0.5, [0.5, 0.9, 1]); for (const v of s.pads) if (v.power > 0.01) add([v.x - sin(v.turn) * 0.76, v.y + 0.42, v.z - cos(v.turn) * 0.76], 1.1 * v.power, 0.4, [1, 0.74, 0.38]); add([s.eye[0] - 249, s.eye[1] + 267, s.eye[2] - 931], 1e4 * 0.45, 0.9, [0.85, 0.95, 0.9])
    const { p, u } = this.glass; g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, w, h); g.useProgram(p); g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA); g.bindTexture(g.TEXTURE_2D, copy); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, softs[0].t); g.uniform1i(u.Sharp, 0); g.uniform1i(u.Soft, 1)
    g.uniform2f(u.Res, w, h); g.uniform2f(u.Box, asked[0], asked[1]); g.uniform1i(u.Flames, flames.length); g.uniform4fv(u.Flame, new Float32Array(flames.flatMap((v) => v.at))); g.uniform3fv(u.Hue, new Float32Array(flames.flatMap((v) => v.hue)))
    for (const v of panes) { g.uniformMatrix3fv(u.At, false, v.m); g.uniform2f(u.Size, v.w, v.h); g.uniform4fv(u.Round, v.round); g.uniform1f(u.Rim, max(0.01, v.rim)); g.uniform1f(u.Bright, v.light); g.uniform1f(u.Hues, v.hues); g.uniform1f(u.Shown, v.shown); g.drawArrays(g.TRIANGLE_STRIP, 0, 4) }
    g.disable(g.BLEND); g.activeTexture(g.TEXTURE0); g.enable(g.DEPTH_TEST)
  }
}
