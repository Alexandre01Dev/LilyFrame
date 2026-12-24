// Whole pictures: drawn aside in targets that are kept from one frame to the next, then laid down, blurred, filtered, blended.
// A target: { x, y, w, h } its place in the document's device pixels, its framebuffer, and the matrix that leads to it.
import { PASS_VERTEX, PASS_FRAGMENT } from './shaders.js';

const NOTHING = [0, 0, 0, 0];

/** A program and where its uniforms are. */
export function compiled(gl, vertex, fragment) {
  const program = gl.createProgram();
  for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    throw Error('WebGL: ' + (gl.getAttachedShaders(program).map(s => gl.getShaderInfoLog(s)).join('') || gl.getProgramInfoLog(program)));
  }
  const at = {};
  for (let i = 0; i < gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS); i++) {
    const { name } = gl.getActiveUniform(program, i);
    at[name] = gl.getUniformLocation(program, name);
  }
  return { program, at };
}

/** The flat matrix from a target's place in the document to the whole of it. */
export const flat = ({ x, y, w, h }) => new Float32Array([2 / w, 0, 0, 0, 0, -2 / h, 0, 0, 0, 0, 0, 0, -1 - 2 * x / w, 1 + 2 * y / h, 0, 1]);

export class Passes {
  constructor(gl) {
    this.gl = gl;
    this.pass_ = compiled(gl, PASS_VERTEX, PASS_FRAGMENT);
    this.targets = [];
    this.turn = 0;
    this.most = gl.getParameter(gl.MAX_TEXTURE_SIZE);
    this.none = this.surface(1, 1).texture;
    gl.useProgram(this.pass_.program);
    gl.uniform1i(this.pass_.at.uSource, 6);
    gl.uniform1i(this.pass_.at.uUnder, 5);
  }

  bind(unit, texture) {
    this.gl.activeTexture(this.gl.TEXTURE0 + unit);
    this.gl.bindTexture(this.gl.TEXTURE_2D, texture);
  }

  // ---- Targets ----
  /** An empty one for this place. */
  take(x, y, w, h) {
    const gl = this.gl, tw = Math.min(this.most, Math.ceil(w / 64) * 64), th = Math.min(this.most, Math.ceil(h / 64) * 64);
    let best = null;
    for (const t of this.targets) {
      if (!t.busy && t.tw >= tw && t.th >= th && t.tw * t.th <= 4 * tw * th && (!best || t.tw * t.th < best.tw * best.th)) best = t;
    }
    if (!best) this.targets.push(best = { tw, th, ...this.surface(tw, th) });
    Object.assign(best, { x, y, w, h, flat: true, step: 0, height: 0, busy: true, used: this.turn });
    best.project = flat(best);
    this.into(best);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return best;
  }
  /** A texture one can draw into; `smaller`: with room for its smaller versions. */
  surface(w, h, smaller = false) {
    const gl = this.gl, texture = gl.createTexture(), frame = gl.createFramebuffer();
    this.bind(7, texture);
    gl.texStorage2D(gl.TEXTURE_2D, smaller ? 1 + Math.floor(Math.log2(Math.max(w, h))) : 1, gl.RGBA8, w, h);
    for (const name of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, name, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, smaller ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    return { texture, frame };
  }
  /** A picture made elsewhere (an ImageBitmap, bottom up and premultiplied). */
  picture(source) {
    const { gl } = this, { width: w, height: h } = source, made = { x: 0, y: 0, w, h, ...this.surface(w, h) };
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, source);
    return made;
  }
  forget({ texture, frame }) {
    this.gl.deleteTexture(texture);
    this.gl.deleteFramebuffer(frame);
    return null;
  }
  into(target) {
    this.gl.bindFramebuffer(this.gl.FRAMEBUFFER, target.frame);
    this.gl.viewport(0, 0, target.w, target.h);
  }
  /** A frame is done: what has not served for two seconds is given back. */
  rest() {
    this.turn++;
    this.targets = this.targets.filter(t => {
      t.busy = false;
      if (this.turn - t.used < 120) return true;
      this.forget(t);
      return false;
    });
  }

  // ---- One pass ----
  /** From `source`'s picture into `target`, over `box` (its own by default) and within `clip`. */
  pass(source, target, { kind = 0, box = source, clip, alpha = 1, tint, matrix, dx = 0, dy = 0, sigma = 0, along = [0, 0], mirror = false,
                         factor = 1, blend = 0, under, corners, how = 'over' } = {}) {
    const gl = this.gl, { program, at } = this.pass_, edge = target.window || { x0: target.x, y0: target.y, x1: target.x + target.w, y1: target.y + target.h };
    const x0 = Math.max(box.x + dx, edge.x0, clip ? clip.x0 : -1e9), y0 = Math.max(box.y + dy, edge.y0, clip ? clip.y0 : -1e9);
    const x1 = Math.min(box.x + dx + box.w, edge.x1, clip ? clip.x1 : 1e9), y1 = Math.min(box.y + dy + box.h, edge.y1, clip ? clip.y1 : 1e9);
    if (x1 <= x0 || y1 <= y0) return;
    gl.useProgram(program);
    this.into(target);
    if (how === 'instead') gl.disable(gl.BLEND);
    else {
      gl.enable(gl.BLEND);
      if (how === 'through') gl.blendFunc(gl.DST_ALPHA, gl.ZERO); else gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    }
    // (Never what an earlier pass read: it may be what is drawn into now.)
    this.bind(5, under ? under.texture : this.none);
    this.bind(6, source.texture || this.none);
    gl.uniformMatrix4fv(at.uProject, false, target.project);
    gl.uniform1f(at.uStep, target.step);
    gl.uniform1f(at.uHeight, target.height);
    gl.uniform1i(at.uFlat, target.flat ? 1 : 0);
    gl.uniform4f(at.uQuad, x0, y0, x1, y1);
    gl.uniform1i(at.uKind, kind);
    gl.uniform2f(at.uPlace, source.x + dx, source.y + dy + source.h);
    gl.uniform2f(at.uSize, source.w, source.h);
    gl.uniform1f(at.uAlpha, alpha);
    gl.uniform4fv(at.uTint, tint || [0, 0, 0, -1]);
    if (matrix) [at.uRow0, at.uRow1, at.uRow2].forEach((row, k) => gl.uniform4fv(row, matrix.subarray(4 * k, 4 * k + 4)));
    gl.uniform1f(at.uSigma, sigma);
    gl.uniform2iv(at.uAlong, kind === 4 ? [under.x - target.x, target.y + target.h - under.y - under.h] : along);
    gl.uniform1i(at.uMirror, mirror ? 1 : 0);
    gl.uniform1f(at.uFactor, factor);
    gl.uniform1i(at.uBlend, blend);
    gl.uniform4fv(at.uBox, corners ? corners.box : NOTHING);
    gl.uniform4fv(at.uRx, corners ? corners.rx : NOTHING);
    gl.uniform4fv(at.uRy, corners ? corners.ry : NOTHING);
    gl.uniform4fv(at.uRound, clip?.round || NOTHING);
    gl.uniform4fv(at.uCorners, clip?.corners || NOTHING);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  // ---- Filters ----
  /** A picture blurred, a wide blur on a picture made smaller first; the picture given is kept. */
  blurred(source, sigma, mirror) {
    let factor = 1, small = source;
    const free = t => { if (t !== source) t.busy = false; };
    while (sigma / factor > 8 && factor < 64 && Math.min(small.w, small.h) > 2) {
      const half = this.take(source.x, source.y, Math.ceil(small.w / 2), Math.ceil(small.h / 2));
      // (Rows are counted from the last: an odd picture is made smaller from there, the same way it is enlarged.)
      this.pass(small, half, { kind: 5, factor: 2, mirror, box: half, how: 'instead' });
      free(small);
      small = half;
      factor *= 2;
    }
    let from = small;
    for (const along of [[1, 0], [0, 1]]) {
      const next = this.take(source.x, source.y, small.w, small.h);
      this.pass(from, next, { kind: 2, sigma: sigma / factor, along, mirror, how: 'instead' });
      free(from);
      from = next;
    }
    if (factor === 1) return from;
    const full = this.take(source.x, source.y, source.w, source.h);
    this.pass(from, full, { kind: 5, factor: 1 / factor, mirror, box: full, how: 'instead' });
    free(from);
    return full;
  }

  /** A picture through a filter's steps, `m` the matrix its element is drawn through: what it became, and the colour matrix left
   *  for it to be laid down through. */
  filtered(source, filter, m, scale, mirror) {
    const stretch = scale * Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2]));
    let picture = source;
    const become = next => { picture.busy = false; picture = next; };
    const aside = () => this.take(picture.x, picture.y, picture.w, picture.h);
    const shadow = (op, into) => {
      const soft = op.sigma > 0 ? this.blurred(picture, op.sigma * stretch, false) : picture;
      const dx = Math.round((op.dx * m[0] + op.dy * m[2]) * scale), dy = Math.round((op.dx * m[1] + op.dy * m[3]) * scale);
      this.pass(soft, into, { kind: 3, dx, dy, tint: op.tint });
      if (soft !== picture) soft.busy = false;
    };
    for (let k = 0; k < filter.length; k++) {
      const op = filter[k];
      if (op.kind === 1) {                                      // colours
        if (k === filter.length - 1) return [picture, op.matrix];
        const next = aside();
        this.pass(picture, next, { kind: 1, matrix: op.matrix, how: 'instead' });
        become(next);
      } else if (op.kind === 2) {                               // blur
        if (op.sigma > 0) become(this.blurred(picture, op.sigma * stretch, mirror));
      } else if (op.kind === 3) {                               // a shadow under the picture
        const next = aside();
        shadow(op, next);
        this.pass(picture, next);
        become(next);
      } else {                                                  // a text's shadows, the first on top; the text is drawn on its own
        const first = k, next = aside();
        while (filter[k + 1]?.kind === 4) k++;
        for (let j = k; j >= first; j--) shadow(filter[j], next);
        become(next);
      }
    }
    return [picture, null];
  }

  // ---- What lies under ----
  /** A part of what was drawn, copied. */
  copy(from, x, y, w, h) {
    const gl = this.gl, held = this.take(x, y, w, h);
    gl.bindFramebuffer(gl.FRAMEBUFFER, from.frame);
    this.bind(7, held.texture);
    gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, x - from.x, from.y + from.h - y - h, w, h);
    return held;
  }

  /** A picture laid down with a blend mode. */
  blend(picture, target, mode, { alpha, matrix, clip }) {
    const x = Math.max(picture.x, target.x, 0), y = Math.max(picture.y, target.y, 0);
    const w = Math.min(picture.x + picture.w, target.x + target.w) - x, h = Math.min(picture.y + picture.h, target.y + target.h) - y;
    if (w <= 0 || h <= 0) return;
    let source = picture;
    if (matrix) {
      source = this.take(picture.x, picture.y, picture.w, picture.h);
      this.pass(picture, source, { kind: 1, matrix, how: 'instead' });
    }
    const under = this.copy(target, x, y, w, h);
    this.pass(source, target, { kind: 4, blend: mode, alpha, under, clip, box: { x, y, w, h }, how: 'instead' });
    under.busy = false;
    if (source !== picture) source.busy = false;
  }
}
