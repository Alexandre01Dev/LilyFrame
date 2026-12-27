// Draws the engine's list in WebGL 2, in any context: a canvas of its own, or a scene that was there before. A document is a
// Sheet (sheet.js). It is drawn flat, to the pixel, or through a view in space with its layers apart (relief.js), into the
// canvas, into a framebuffer, or into a texture that a scene shows as it likes.
import { ITEM, QUAD_VERTEX, QUAD_FRAGMENT, SHAPE_WORDS } from './shaders.js';
import { Passes, compiled, flat } from './passes.js';
import { Sheet } from './sheet.js';
import { layersOf } from './layers.js';
import { weights } from './weights.js';

export class Renderer extends Passes {
  constructor(gl) {
    super(gl);
    this.quads = compiled(gl, QUAD_VERTEX, QUAD_FRAGMENT);
    gl.useProgram(this.quads.program);
    ['uItems', 'uClips', 'uRounds', 'uMatrices', 'uShapes', 'uGlyphs', 'uImage', '', 'uWeights'].forEach((name, unit) => gl.uniform1i(this.quads.at[name], unit));
    this.weights = weights(gl);
    this.vertices = gl.createVertexArray();      // empty: every vertex is worked out from its number
    gl.useProgram(null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  sheet() { return new Sheet(this.gl); }

  /**
   * Draws a document into a framebuffer of `width` by `height` pixels (`frame`; null: the canvas).
   * Flat: its corner goes at `x`, `y`. In space: `view` is a matrix (16 numbers, by columns) from its device pixels and a height over
   * it to the clip space, `step` what one step of height is in device pixels, `sheet` one whose layers have a height (relief.js).
   * `paper`: the colour under it ([r, g, b, a], premultiplied), or null.
   */
  draw(sheet, { paper = [1, 1, 1, 1], ...place }) {
    const target = this.begin({ ...place, w: sheet.width, h: sheet.height });
    if (paper) this.pass({ x: 0, y: 0, w: sheet.width, h: sheet.height }, target, { kind: 6, tint: paper });
    this.paint(sheet, target);
    this.end();
  }
  /** Lays a picture down (`texture`'s, or `picture`'s) at its own size, its corners round when they have a `radius`. */
  lay(picture, { radius = 0, ...place }) {
    const { w, h } = picture, r = [radius, radius, radius, radius];
    this.pass(picture, this.begin({ ...place, w, h }), radius ? { corners: { box: [w / 2, h / 2, w / 2, h / 2], rx: r, ry: r } } : {});
    this.end();
  }
  begin({ frame = null, width, height, x = 0, y = 0, w, h, view = null, step = 0 }) {
    const { gl } = this, target = { x: -x, y: -y, w: width, h: height, frame, flat: !view, step, height: 0, window: { x0: 0, y0: 0, x1: w, y1: h } };
    target.project = view || flat(target);
    gl.bindVertexArray(this.vertices);
    for (const off of [gl.SCISSOR_TEST, gl.DEPTH_TEST, gl.CULL_FACE, gl.STENCIL_TEST]) gl.disable(off);
    return target;
  }
  end() {
    this.rest();
    this.gl.bindVertexArray(null);
  }

  /** The document's picture, for a scene to show (`.texture`), its first row at the bottom as WebGL has it. It is the sheet's own: the
   *  same is drawn again as long as the size stays. `smaller`: with its smaller versions, for one seen from afar or aslant. */
  texture(sheet, { smaller = false, ...options } = {}) {
    const { gl } = this, { width: w, height: h } = sheet;
    if (sheet.picture?.w !== w || sheet.picture.h !== h) {
      if (sheet.picture) this.forget(sheet.picture);
      sheet.picture = { x: 0, y: 0, w, h, ...this.surface(w, h, smaller) };
    }
    const { frame, texture } = sheet.picture;
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.disable(gl.SCISSOR_TEST);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    this.draw(sheet, { ...options, frame, width: w, height: h });
    if (smaller) {
      this.bind(7, texture);
      gl.generateMipmap(gl.TEXTURE_2D);
    }
    return sheet.picture;
  }

  /** The items in their order: quads by runs that share their textures, layers where they open and close. */
  paint(sheet, root) {
    const { gl } = this, { at, program } = this.quads, { items, shapes, floats: { items: numbers } } = sheet.list, count = items.length / 16;
    const layers = layersOf(sheet), stack = [];
    let start = 0, glyphs = 0, image = 0, fade = 1, lifted = -1, target = root, ready = false;
    const flush = end => {
      if (end <= start) return;
      if (!ready) {
        gl.useProgram(program);
        this.into(target);
        gl.enable(gl.BLEND);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        sheet.words.forEach(({ texture }, unit) => this.bind(unit, texture));
        this.bind(8, this.weights);
        gl.uniformMatrix4fv(at.uProject, false, target.project);
        gl.uniform1f(at.uStep, target.step);
        gl.uniform1f(at.uScale, sheet.scale);
        const w = target.window;
        gl.uniform4f(at.uWindow, w ? w.x0 : -1e9, w ? w.y0 : -1e9, w ? w.x1 : 1e9, w ? w.y1 : 1e9);
        ready = true;
      }
      gl.uniform1f(at.uFade, fade);
      gl.uniform1i(at.uLifted, lifted);
      gl.uniform1i(at.uFirst, start);
      gl.uniform1i(at.uWeighed, sheet.smooth.has(glyphs) ? 1 : 0);
      this.bind(5, sheet.textures.get(glyphs) || this.none);
      this.bind(6, sheet.textures.get(image) || this.none);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, end - start);
    };
    for (let i = 0; i < count; i++) {
      const o = i * 16, kind = items[o] & 255;
      if (kind < ITEM.Begin || kind === ITEM.Shape) {
        const wanted = kind === ITEM.Shape ? shapes[(items[o + 13] - 1) * SHAPE_WORDS + 20] : items[o + 13];
        if (!wanted) continue;
        if (kind === ITEM.Glyph) {
          if (glyphs && wanted !== glyphs) { flush(i); start = i; }
          glyphs = wanted;
        } else {
          if (image && wanted !== image) { flush(i); start = i; }
          image = wanted;
        }
        continue;
      }
      flush(i);
      start = i + 1;
      glyphs = image = 0;
      if (kind === ITEM.Begin) {
        const layer = layers.get(i);
        if (layer.end < 0) continue;                          // never closed
        if (layer.mode === 'skip') { i = layer.end; start = i + 1; continue; }
        stack.push({ layer, fade, lifted, target });
        if (layer.mode === 'fold') { fade *= layer.alpha; continue; }
        fade = 1;
        lifted = layer.lifted;
        target = this.take(layer.box.x, layer.box.y, layer.box.w, layer.box.h);
        ready = false;
      } else if (kind === ITEM.Mask) {
        const top = stack.at(-1);
        if (!top || top.layer.mask !== i) continue;
        // What follows is drawn aside, then shown through what was drawn.
        top.shape = target;
        target = this.take(target.x, target.y, target.w, target.h);
        ready = false;
      } else if (kind === ITEM.End) {
        const top = stack.pop();
        if (!top) continue;
        ({ fade, lifted } = top);
        if (top.layer.mode === 'fold') continue;
        let picture = target;
        target = top.target;
        ready = false;
        if (top.shape) {
          this.pass(picture, top.shape, { how: 'through' });
          picture.busy = false;
          picture = top.shape;
        }
        target.height = items[top.layer.begin * 16] >> 8;
        this.close(sheet, top.layer, picture, target, fade, lifted);
      } else {
        // What lies under a box, filtered: read from what is drawn into or, first in its element's own layer, from under that layer.
        const top = stack.at(-1), own = top && top.layer.mode === 'picture' && top.layer.begin === i - 1;
        this.backdrop(sheet, i, own ? top.target : target, target, numbers[o + 12] * fade, lifted);
        ready = false;
      }
    }
    flush(count);
  }

  /** A layer's picture, through its filter, laid down where it was opened. */
  close(sheet, layer, picture, target, fade, lifted) {
    const alpha = layer.alpha * fade, clip = layer.filter && layer.clip !== lifted ? sheet.clip(layer.clip) : null;
    let matrix = null;
    if (layer.filter) [picture, matrix] = this.filtered(picture, layer.filter, sheet.matrixOf(layer.begin), sheet.scale, false);
    if (layer.blend && target.flat) this.blend(picture, target, layer.blend, { alpha, matrix, clip });
    else this.pass(picture, target, { kind: matrix ? 1 : 0, matrix, alpha, clip });
    picture.busy = false;
  }

  /** `backdrop-filter`: what was drawn in `from` under a box, filtered, drawn back within the box. (Not in space: nothing lies flat under it.) */
  backdrop(sheet, i, from, target, alpha, lifted) {
    const { items, floats: { items: n } } = sheet.list, o = i * 16, s = sheet.scale, index = items[o + 14] | 0, b = sheet.bounds(i, index);
    if (!b || alpha <= 1 / 510 || !from.flat) return;
    const x = Math.max(from.x, 0, Math.floor(b[0] + 2)), y = Math.max(from.y, 0, Math.floor(b[1] + 2));
    const w = Math.min(from.x + from.w, Math.ceil(b[2] - 2)) - x, h = Math.min(from.y + from.h, Math.ceil(b[3] - 2)) - y;
    if (w <= 0 || h <= 0) return;
    const [picture, matrix] = this.filtered(this.copy(from, x, y, w, h), sheet.filters[items[o + 13] - 1] || [], sheet.matrixOf(i), s, true);
    const box = [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2, (b[2] - b[0]) / 2 - 2, (b[3] - b[1]) / 2 - 2], most = Math.min(box[2], box[3]);
    const top = Math.min(n[o + 10] * s, most), low = Math.min(n[o + 11] * s, most), round = [top, top, low, low];
    const [rx, ry] = sheet.radii(Math.round(n[o + 6]) - 1) || [round, round];
    this.pass(picture, target, { kind: matrix ? 1 : 0, matrix, alpha, clip: index === lifted ? null : sheet.clip(index), corners: { box, rx, ry } });
    picture.busy = false;
  }
}
