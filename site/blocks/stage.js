// The stage: raw WebGL 2, no library. It is given a world and a camera, and draws one picture:
// first the world upside down in the water, then the world, the sky and the words. The light of the lamps is worked out once, over some pictures.
import { flatPicture } from './read.js';
import { build, letter, linear, FACE, MOST } from './solid.js';
import * as code from './shaders.js';

const unit = (v) => { const l = Math.hypot(...v); return v.map((n) => n / l); };
/** Two lights to see by: the night outside, and the inside of a room, where everything is pale. */
const HEX = (h) => linear([1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255));
const NIGHT = { moon: unit([-0.60, -0.34, 0.80]), sky: [0.11, 0.165, 0.185], low: HEX('#143C46'), high: HEX('#030D12'), glow: [1.9, 1.64, 1.2], lamp: 3.1, walk: { moon: 0.27, sky: 0.95, expo: 1.3 }, mist: 0.011 };
const DAY = { moon: unit([-0.61, 0.23, 0.76]), sky: [0.38, 0.40, 0.41], low: HEX('#EFF1EA'), high: HEX('#F6F7F2'), glow: HEX('#1B4D59'), lamp: 0, walk: { moon: 1, sky: 0.94, expo: 1 }, mist: 0.0045 };
const TURNS = 40, SHEETS = 36; // passes of the light: each asks 16 more rays; sheets in the thickness of the title

export class Stage {
  constructor(canvas) {
    const g = (this.g = canvas.getContext('webgl2', { alpha: false, antialias: true, powerPreference: 'high-performance' }));
    if (!g) throw Error('no WebGL 2');
    Object.assign(this, { canvas, scale: 1, pass: 0, rings: new Float32Array(48), next: 0, stirred: -99 });
    this.deep = !!g.getExtension('EXT_color_buffer_float') || !!g.getExtension('EXT_color_buffer_half_float');
    this.sharp = g.getExtension('EXT_texture_filter_anisotropic'); this.clock = g.getExtension('EXT_disjoint_timer_query_webgl2'); this.cost = 0; // (the time of the graphics card for one picture, in ms, where it can be known)
    this.faces = this.program(code.FACES_V, code.FACES_F); this.sky = this.program(code.SKY_V, code.SKY_F);
    this.words = this.program(code.WORDS_V, code.WORDS_F); this.bake = this.program(code.BAKE_V, code.BAKE_F);
    this.shape = this.array(FACE, [[0, 4], [1, 4], [2, 4], [3, 4], [4, 4], [5, 4], [6, 2, true]]); this.type = this.array(20, [[0, 4], [1, 4], [2, 4], [3, 4], [4, 4]]);
    this.none = g.createVertexArray();
    this.block = g.createBuffer(); g.bindBuffer(g.UNIFORM_BUFFER, this.block); g.bufferData(g.UNIFORM_BUFFER, (3 * MOST + 5 * MOST) * 16, g.DYNAMIC_DRAW); g.bindBufferBase(g.UNIFORM_BUFFER, 0, this.block);
    this.flat = this.texture(); this.ink = this.texture(); this.light = [this.texture(), this.texture()]; this.mirror = this.texture(); this.frames = this.light.map(() => g.createFramebuffer()); this.water = { many: g.createFramebuffer(), one: g.createFramebuffer(), colour: g.createRenderbuffer(), depth: g.createRenderbuffer(), w: 0, h: 0 };
  }
  program(v, f) {
    const { g } = this, p = g.createProgram(), u = {};
    for (const [type, text] of [[g.VERTEX_SHADER, v], [g.FRAGMENT_SHADER, f]]) { const s = g.createShader(type); g.shaderSource(s, text); g.compileShader(s); g.attachShader(p, s); }
    g.linkProgram(p);
    if (!g.getProgramParameter(p, g.LINK_STATUS)) throw Error(g.getAttachedShaders(p).map((s) => g.getShaderInfoLog(s)).join('\n') + g.getProgramInfoLog(p));
    for (let i = 0; i < g.getProgramParameter(p, g.ACTIVE_UNIFORMS); i++) { const { name } = g.getActiveUniform(p, i), at = g.getUniformLocation(p, name); if (at) u[name.replace('[0]', '')] = at; }
    const world = g.getUniformBlockIndex(p, 'World'); if (world !== g.INVALID_INDEX) g.uniformBlockBinding(p, world, 0);
    return { p, u };
  }
  array(size, parts) {
    const { g } = this, vao = g.createVertexArray(), buffer = g.createBuffer(); let at = 0; g.bindVertexArray(vao); g.bindBuffer(g.ARRAY_BUFFER, buffer);
    for (const [n, count, whole] of parts) { g.enableVertexAttribArray(n); if (whole) g.vertexAttribIPointer(n, count, g.UNSIGNED_INT, size * 4, at * 4); else g.vertexAttribPointer(n, count, g.FLOAT, false, size * 4, at * 4); g.vertexAttribDivisor(n, 1); at += count; }
    g.bindVertexArray(null); return { vao, buffer, count: 0 };
  }
  fill(array, data, count) { const { g } = this; g.bindBuffer(g.ARRAY_BUFFER, array.buffer); g.bufferData(g.ARRAY_BUFFER, data, g.DYNAMIC_DRAW); array.count = count; }
  texture() { const { g } = this, t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); for (const [k, v] of [[g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE], [g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR]]) g.texParameteri(g.TEXTURE_2D, k, v); return t; }
  /** A picture made by a 2D canvas: whole, and smaller and smaller for what is seen from far. */
  picture(t, canvas, one) {
    const { g } = this; g.bindTexture(g.TEXTURE_2D, t); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    if (one) g.texImage2D(g.TEXTURE_2D, 0, g.R8, g.RED, g.UNSIGNED_BYTE, canvas); else g.texImage2D(g.TEXTURE_2D, 0, g.RGBA8, g.RGBA, g.UNSIGNED_BYTE, canvas);
    g.generateMipmap(g.TEXTURE_2D); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    if (this.sharp) g.texParameterf(g.TEXTURE_2D, this.sharp.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(12, g.getParameter(this.sharp.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
  }

  /** Another page, or the same one at another size. */
  set(plan, dpr) {
    const { g } = this, look = (this.look = plan.light ? DAY : NIGHT), world = (this.world = build(plan, look.moon)), { blocks, charts, lamps } = world, big = g.getParameter(g.MAX_TEXTURE_SIZE);
    this.picture(this.flat, flatPicture(plan, Math.min(dpr, big / plan.w, big / plan.h)));
    const said = letter(world, Math.min(4096, big), plan.light ? null : look.glow.map((v) => v * 0.86)); this.picture(this.ink, said.canvas, true); this.said = said.all; this.inkSize = [said.canvas.width, said.canvas.height];
    this.fill(this.shape, world.data, world.count);
    const all = new Float32Array(8 * MOST * 4); blocks.forEach((b, i) => { all.set(b.lo, i * 4); all.set(b.hi, (MOST + i) * 4); all.set(b.tint, (2 * MOST + i) * 4); }); all.set(charts, 3 * MOST * 4);
    g.bindBuffer(g.UNIFORM_BUFFER, this.block); g.bufferSubData(g.UNIFORM_BUFFER, 0, all);
    this.lamps = { lo: new Float32Array(48), hi: new Float32Array(48), glow: new Float32Array(48), count: Math.min(12, lamps.length) };
    lamps.slice(0, 12).forEach((l, i) => { this.lamps.lo.set([...l.lo, l.own], i * 4); this.lamps.hi.set([...l.hi, l.side], i * 4); this.lamps.glow.set(l.door ? look.glow : l.tint.map((v) => 0.35 + v * 0.75), i * 4); });
    const [w, h] = world.size, kind = this.deep ? [g.RGBA16F, g.RGBA, g.HALF_FLOAT] : [g.RGBA8, g.RGBA, g.UNSIGNED_BYTE];
    this.light.forEach((t, i) => { g.bindTexture(g.TEXTURE_2D, t); g.texImage2D(g.TEXTURE_2D, 0, kind[0], w, h, 0, kind[1], kind[2], null); g.bindFramebuffer(g.FRAMEBUFFER, this.frames[i]); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, t, 0); g.clearColor(0, 0, 0, 0); g.clear(g.COLOR_BUFFER_BIT); });
    g.bindFramebuffer(g.FRAMEBUFFER, null); this.pass = 0; this.stood = -1; this.rings.fill(0); this.stirred = -99;
  }
  get lit() { return this.pass >= TURNS; }

  /** One more pass of the light: what the lamps and the sky send to each spot, and what the walls send on. */
  brighten() {
    if (this.lit) return false;
    const { g, bake: { p, u }, world, look } = this, to = this.pass % 2, [w, h] = world.size;
    g.useProgram(p); g.bindFramebuffer(g.FRAMEBUFFER, this.frames[to]); g.viewport(0, 0, w, h); g.disable(g.DEPTH_TEST); g.disable(g.BLEND); g.disable(g.CULL_FACE);
    g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.light[1 - to]); g.uniform1i(u.Before, 0);
    g.uniform1i(u.Count, world.blocks.length); g.uniform1i(u.Lamps, this.lamps.count); g.uniform1i(u.Pass, this.pass);
    g.uniform4fv(u.lampLo, this.lamps.lo); g.uniform4fv(u.lampHi, this.lamps.hi); g.uniform4fv(u.lampGlow, this.lamps.glow); g.uniform4fv(u.Ground, world.ground);
    g.uniform3fv(u.Moon, look.moon); g.uniform3fv(u.Land, linear(world.plan.paper).map((v) => (world.plan.light ? v : v + 0.05))); g.uniform2f(u.Size, w, h); g.uniform2f(u.Page, world.plan.w, world.plan.h); g.uniform1f(u.U, world.u); g.uniform1f(u.MoonK, (1 - look.sky[1]) / look.moon[2] / look.sky[1] * 0.5); g.uniform1f(u.Foot, 2 * world.level);
    g.bindVertexArray(this.shape.vao); g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, world.count); g.bindVertexArray(null); g.bindFramebuffer(g.FRAMEBUFFER, null); this.pass++; return true;
  }

  /**
   * The words in space. The title lies on its block, or stands at its edge: then it is a little smaller, to be seen whole between the
   * blocks, and has a thickness: many sheets, one behind the other, the farthest from the eye (`y`) drawn first.
   */
  place(stand, y) {
    const { u, blocks, plan } = this.world, sign = this.said.filter((t) => t.sign), block = blocks.find((b) => b.title), behind = stand > 0.02 && !!block && y < block.hi[1]; if (stand === this.stood && behind === this.behind) return;
    Object.assign(this, { stood: stand, behind }); const rows = this.said.filter((t) => !t.sign).flatMap((t) => [...t.corner, 0, ...t.along, 0, ...t.down, 0, ...t.uv, ...t.colour, t.late ? stand : 1]); // (the name on the side of a lamp is the one on its top: it comes when that one is no longer seen)
    const [s, c] = [Math.sin((stand * Math.PI) / 2), Math.cos((stand * Math.PI) / 2)], small = 1 - 0.115 * stand, foot = Math.max(0, ...sign.map((t) => t.corner[1] + t.down[1])), edge = foot + ((block ? block.hi[1] + 0.06 * u : foot) - foot) * stand;
    const middle = (Math.min(...sign.map((t) => t.corner[0])) + Math.max(...sign.map((t) => t.corner[0] + t.along[0]))) / 2, sheets = stand > 0.02 ? SHEETS : 0;
    for (const t of sign) {
      const at = (y, back) => { const r = (foot - y) * small; return [edge - r * c - back * s, t.corner[2] - 0.3 * u * stand + r * s - back * c]; }, x = middle + (t.corner[0] - middle) * small;
      for (let i = sheets; i >= 0; i--) {
        const n = behind ? sheets - i : i, back = (n / SHEETS) * 0.27 * u * stand, [y0, z0] = at(t.corner[1], back), [y1, z1] = at(t.corner[1] + t.down[1], back), k = 0.1 + 0.24 * (1 - n / SHEETS), front = n === 0 ? 1 - (plan.light ? 0 : 0.26 * stand) : n === SHEETS ? 0.42 : 0;
        rows.push(x, y0, z0, 0, t.along[0] * small, 0, 0, 0, 0, y1 - y0, z1 - z0, 0, ...t.uv, ...(front ? t.colour.map((v) => v * front) : plan.light ? [0.10, 0.135, 0.14].map((v) => v * (0.7 + k))
 : t.colour.map((v) => v * k)), front ? 1 : 2); // (2: a sheet inside the thickness, drawn in a simpler way)
      }
    }
    this.fill(this.type, new Float32Array(rows), rows.length / 20);
  }
  ring(x, y, time, strength) { this.stirred = time; this.rings.set([x, y, time, strength], this.next * 4); this.next = (this.next + 1) % 12; }

  /** The size of the picture, in the screen's own dots. */
  size(width, height, dpr) {
    const [w, h] = [Math.max(1, Math.round(width * dpr * this.scale)), Math.max(1, Math.round(height * dpr * this.scale))]; if (this.canvas.width === w && this.canvas.height === h) return;
    this.canvas.width = w; this.canvas.height = h;
  }
  /** Where the world is drawn upside down: half as fine as the picture, with smooth edges, and blurred copies for the polished ground. */
  pond() {
    const { g, water } = this, w = Math.max(2, Math.round(this.canvas.width * 0.6)), h = Math.max(2, Math.round(this.canvas.height * 0.6)); if (water.w === w && water.h === h) return;
    const kind = this.deep ? g.RGBA16F : g.RGBA8; Object.assign(water, { w, h, levels: Math.floor(Math.log2(Math.max(w, h))) + 1 });
    g.deleteTexture(this.mirror); this.mirror = this.texture(); g.bindTexture(g.TEXTURE_2D, this.mirror); g.texStorage2D(g.TEXTURE_2D, water.levels, kind, w, h); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR);
    const many = Math.min(4, g.getInternalformatParameter(g.RENDERBUFFER, kind, g.SAMPLES)?.[0] || 0);
    g.bindRenderbuffer(g.RENDERBUFFER, water.colour); g.renderbufferStorageMultisample(g.RENDERBUFFER, many, kind, w, h); g.bindRenderbuffer(g.RENDERBUFFER, water.depth); g.renderbufferStorageMultisample(g.RENDERBUFFER, many, g.DEPTH_COMPONENT24, w, h);
    g.bindFramebuffer(g.FRAMEBUFFER, water.many); g.framebufferRenderbuffer(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.RENDERBUFFER, water.colour); g.framebufferRenderbuffer(g.FRAMEBUFFER, g.DEPTH_ATTACHMENT, g.RENDERBUFFER, water.depth);
    g.bindFramebuffer(g.FRAMEBUFFER, water.one); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, this.mirror, 0); g.bindFramebuffer(g.FRAMEBUFFER, null);
  }

  draw(view, pose, time) {
    const { g, world, look, water } = this, mix = (a, b) => a + (b - a) * pose.stand; this.pond(); this.place(pose.stand, view.eye[3] > 0 ? view.eye[1] / view.eye[3] : 1e9);
    const top = look.sky.map((v) => 1 - v), k = 1 / look.moon[2], light = { moon: top.map((v) => v * k * mix(1, look.walk.moon)), sky: look.sky.map((v) => v * mix(1, look.walk.sky)), expo: mix(1, look.walk.expo) };
    const ask = this.clock && !this.asked; if (ask) g.beginQuery(this.clock.TIME_ELAPSED_EXT, (this.asked = g.createQuery()));
    g.enable(g.DEPTH_TEST); g.depthFunc(g.LEQUAL); g.enable(g.CULL_FACE); g.cullFace(g.BACK);
    const pass = (turned) => {
      const common = ({ p, u }) => {
        g.useProgram(p); g.uniform1f(u.Turned, turned); g.uniform1f(u.Raw, turned); g.uniform1f(u.Expo, light.expo); g.uniform3fv(u.Low, look.low); g.uniform3fv(u.High, look.high);
        if (u.View) g.uniformMatrix4fv(u.View, false, view.m); if (u.Level) g.uniform1f(u.Level, world.level); if (u.Eye) { const [x, y, z, w] = view.eye; g.uniform4f(u.Eye, x, y, turned ? 2 * world.level * w - z : z, w); g.uniform1f(u.U, world.u); g.uniform1f(u.Stand, pose.stand); g.uniform1f(u.Mist, view.plane ? 0 : look.mist); }
      };
      const { u } = this.faces; common(this.faces); [this.flat, this.light[(this.pass + 1) % 2], turned ? null : this.mirror].forEach((t, i) => { g.activeTexture(g.TEXTURE0 + i); g.bindTexture(g.TEXTURE_2D, t); });
      g.uniform1i(u.Flat, 0); g.uniform1i(u.Light, 1); g.uniform1i(u.Mirror, 2); g.uniform2fv(u.LightSize, world.size); g.uniform2f(u.Page, world.plan.w, world.plan.h); g.uniform2f(u.Res, this.canvas.width, this.canvas.height);
      g.uniform1f(u.Near, pose.near); g.uniform1f(u.Left, world.plan.left); g.uniform1f(u.Lamp, look.lamp * pose.near); g.uniform1f(u.T, time); g.uniform1f(u.Pale, world.plan.light ? 1 : 0);
      g.uniform3fv(u.Moon, look.moon); g.uniform3fv(u.MoonC, light.moon); g.uniform3fv(u.SkyC, light.sky); g.uniform3fv(u.Glow, look.glow); g.uniform4fv(u.Ring, this.rings); g.uniform3fv(u.Right, view.right); g.uniform3fv(u.Down, view.down);
      // (Upside down, a face turns the other way round.)
      g.frontFace(turned ? g.CCW : g.CW); g.bindVertexArray(this.shape.vao); g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, turned ? world.solids : world.count);
      if (view.eye[3] > 1e-5) { common(this.sky); g.uniformMatrix3fv(this.sky.u.Ray, false, view.ray); g.disable(g.CULL_FACE); g.bindVertexArray(this.none); g.drawArrays(g.TRIANGLES, 0, 3); }
      if (pose.near > 0.004) {
        common(this.words); const w = this.words.u; g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.ink); g.uniform1i(w.Ink, 0); g.uniform2fv(w.InkSize, this.inkSize); g.uniform1f(w.Seen, Math.min(1, pose.near / 0.04));
        g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA); g.depthMask(false); g.disable(g.CULL_FACE); g.bindVertexArray(this.type.vao); g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, this.type.count); g.depthMask(true); g.disable(g.BLEND);
      }
      g.enable(g.CULL_FACE); g.bindVertexArray(null);
    };
    if (pose.near > 0.004) {
      g.bindFramebuffer(g.FRAMEBUFFER, water.many); g.viewport(0, 0, water.w, water.h); g.clearColor(...look.low, 1); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT); pass(1);
      g.bindFramebuffer(g.READ_FRAMEBUFFER, water.many); g.bindFramebuffer(g.DRAW_FRAMEBUFFER, water.one); g.blitFramebuffer(0, 0, water.w, water.h, 0, 0, water.w, water.h, g.COLOR_BUFFER_BIT, g.NEAREST); g.bindFramebuffer(g.FRAMEBUFFER, null);
      g.activeTexture(g.TEXTURE2); g.bindTexture(g.TEXTURE_2D, this.mirror); g.generateMipmap(g.TEXTURE_2D);
    }
    g.viewport(0, 0, this.canvas.width, this.canvas.height); g.clearColor(0, 0, 0, 1); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT); pass(0);
    if (ask) g.endQuery(this.clock.TIME_ELAPSED_EXT); else if (this.asked && g.getQueryParameter(this.asked, g.QUERY_RESULT_AVAILABLE)) { const ms = g.getQueryParameter(this.asked, g.QUERY_RESULT) / 1e6; this.cost = Math.min(ms, (this.cost || ms) * 1.1); g.deleteQuery(this.asked); this.asked = null; }
  }

}
