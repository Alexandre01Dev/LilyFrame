// One document on the graphics card: the list the engine made last, and its textures (glyphs, pictures, gradients).
import { ROW, SHAPE_WORDS } from './shaders.js';
import { unpack } from './list.js';

const SMOOTH = 0, PICTURE = 2, PLAIN = 3;        // kinds of textures (module/src/host.rs); 1: glyphs in colour
const FLAT = [1, 0, 0, 1, 0, 0];

export class Sheet {
  constructor(gl) {
    this.gl = gl;
    this.textures = new Map();
    this.smooth = new Set();                     // the pages of glyphs whose text is weighed (weights.js)
    this.full = new Set();                       // the pictures that reach their four sides: a photograph, not a drawing
    this.words = [];                             // a texture for each part of the list a vertex reads
    this.apart = [];                             // the same for its layers apart (relief.js)
    this.most = gl.getParameter(gl.MAX_TEXTURE_SIZE);
  }

  /** Takes the engine's last list (`pack`'s buffer), made for `width` by `height` device pixels at this scale. */
  take(buffer, { width, height, scale }) {
    const gl = this.gl, list = unpack(buffer);
    Object.assign(this, { width, height, scale, list });
    for (const id of list.dropped) {
      gl.deleteTexture(this.textures.get(id) || null);
      for (const known of [this.textures, this.smooth, this.full]) known.delete(id);
    }
    for (let i = 0; i < list.uploads.length; i += 7) {
      const [id, kind, y, w, h, at, length] = list.uploads.subarray(i, i + 7);
      this.upload(id, kind, y, w, h, list.pixels(at, length));
    }
    this.filters = Array.from(list.offsets, at => this.filterAt(list.floats.filters, at));
    this.put(0, list.items, true);
    this.put(1, list.clips, true);
    this.put(2, list.rounds, true);
    this.put(3, list.matrices, false);
    this.put(4, list.shapes, false);
  }

  /** A filter's steps: each its kind, its blur, its shift, its colour and its matrix. */
  filterAt(numbers, at) {
    return Array.from({ length: numbers[at] }, (_, k) => {
      const o = at + 1 + 20 * k, [r, g, b, a] = numbers.subarray(o + 4, o + 8);
      return { kind: numbers[o], sigma: numbers[o + 1], dx: numbers[o + 2], dy: numbers[o + 3], tint: [r * a, g * a, b * a, a], matrix: numbers.subarray(o + 8, o + 20) };
    });
  }

  /** A texture of the document, or rows of a page of glyphs. */
  upload(id, kind, y, width, height, pixels) {
    const gl = this.gl, gray = kind === SMOOTH || kind === PLAIN;
    if (width > this.most || height > this.most) return;
    if (kind === SMOOTH) this.smooth.add(id);
    gl.activeTexture(gl.TEXTURE7);
    if (this.textures.has(id)) gl.bindTexture(gl.TEXTURE_2D, this.textures.get(id));
    else {
      const texture = gl.createTexture();
      this.textures.set(id, texture);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texStorage2D(gl.TEXTURE_2D, kind === PICTURE ? 1 + Math.floor(Math.log2(Math.max(width, height))) : 1, gray ? gl.R8 : gl.RGBA8, width, height);
      for (const name of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, name, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, kind === PICTURE ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    }
    if (!pixels.length) return;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, !gray);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, y, width, height, gray ? gl.RED : gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    if (kind !== PICTURE) return;
    gl.generateMipmap(gl.TEXTURE_2D);
    const [across, down] = [width >> 1, (height >> 1) * width];
    if ([across, (height - 1) * width + across, down, down + width - 1].every(i => pixels[4 * i + 3] > 100)) this.full.add(id);
  }

  /** A part of the list, whole numbers of 32 bits, in the texture a vertex reads it from: four a texel, or one. */
  put(unit, words, four) {
    const gl = this.gl, size = four ? 4 : 1, texels = words.length / size, rows = Math.ceil(texels / ROW) || 1;
    let held = this.words[unit];
    gl.activeTexture(gl.TEXTURE7);
    if (!held || held.rows < rows) {
      if (rows > this.most) throw Error('This page is too complex to be drawn.');
      if (held) gl.deleteTexture(held.texture);
      held = this.words[unit] = { texture: gl.createTexture(), rows: Math.min(this.most, held ? Math.max(rows, 2 * held.rows) : rows) };
      gl.bindTexture(gl.TEXTURE_2D, held.texture);
      gl.texStorage2D(gl.TEXTURE_2D, 1, four ? gl.RGBA32UI : gl.R32UI, ROW, held.rows);
      for (const name of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, name, gl.NEAREST);
    } else gl.bindTexture(gl.TEXTURE_2D, held.texture);
    const format = four ? gl.RGBA_INTEGER : gl.RED_INTEGER, full = Math.floor(texels / ROW), rest = texels - full * ROW;
    if (full) gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, ROW, full, format, gl.UNSIGNED_INT, words, 0);
    if (rest) gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, full, rest, 1, format, gl.UNSIGNED_INT, words, full * ROW * size);
  }

  // ---- What an item says ----
  /** The matrix it is drawn through. */
  matrixOf(i) {
    const m = this.list.items[i * 16 + 15];
    return m ? this.list.floats.matrices.subarray((m - 1) * 6, m * 6) : FLAT;
  }

  /** A clip in device pixels, and its round corners; null when there is none. */
  clip(index) {
    const { clips, rounds } = this.list.floats, s = this.scale;
    if (index < 0 || index * 4 >= clips.length) return null;
    const [x, y, w, h] = clips.subarray(index * 4, index * 4 + 4), [rx, ry, rw, rh, ...radii] = rounds.subarray(index * 8, index * 8 + 8);
    const x0 = Math.floor(x * s), y0 = Math.floor(y * s), clip = { x0, y0, x1: x0 + Math.ceil(w * s), y1: y0 + Math.ceil(h * s) };
    if (radii.some(r => r > 0)) {
      clip.round = [(rx + rw / 2) * s, (ry + rh / 2) * s, rw * s / 2, rh * s / 2];
      clip.corners = radii.map(r => r * s);
    }
    return clip;
  }

  /** The radii of a shape's corners, across and along, in device pixels; null when there is no such shape. */
  radii(shape) {
    const at = shape * SHAPE_WORDS, numbers = this.list.floats.shapes, s = this.scale;
    if (shape < 0 || at + SHAPE_WORDS > numbers.length) return null;
    return [Array.from(numbers.subarray(at, at + 4), r => r * s), Array.from(numbers.subarray(at + 4, at + 8), r => r * s)];
  }

  /** Where an item is, in device pixels, with a margin for its soft edges ([x0, y0, x1, y1]); null when nowhere. */
  bounds(i, lifted) {
    const { items, floats } = this.list, n = floats.items, o = i * 16, s = this.scale, m = this.matrixOf(i);
    const x = n[o + 2], y = n[o + 3], w = n[o + 4], h = n[o + 5];
    if (!(w > 0 && h > 0)) return null;
    const cx = m[0] * (x + w / 2) + m[2] * (y + h / 2) + m[4], cy = m[1] * (x + w / 2) + m[3] * (y + h / 2) + m[5];
    const hw = (Math.abs(m[0]) * w + Math.abs(m[2]) * h) / 2, hh = (Math.abs(m[1]) * w + Math.abs(m[3]) * h) / 2;
    let b = [(cx - hw) * s - 2, (cy - hh) * s - 2, (cx + hw) * s + 2, (cy + hh) * s + 2];
    const index = items[o + 14] | 0, clip = index === lifted ? null : this.clip(index);
    if (clip) b = [Math.max(b[0], clip.x0 - 1), Math.max(b[1], clip.y0 - 1), Math.min(b[2], clip.x1 + 1), Math.min(b[3], clip.y1 + 1)];
    return b[2] > b[0] && b[3] > b[1] ? b : null;
  }

  /** The document is closed. */
  drop() {
    for (const texture of [...this.textures.values(), ...this.words.map(w => w.texture), this.apart?.[0]?.texture, this.picture?.texture]) this.gl.deleteTexture(texture || null);
    this.gl.deleteFramebuffer(this.picture?.frame || null);
    this.textures.clear();
    Object.assign(this, { words: [], apart: [], picture: null });
  }
}
