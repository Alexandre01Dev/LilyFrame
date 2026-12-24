// A canvas that shows documents, one over another, each at its place, to the pixel, and gives them what the visitor does.
import { Renderer } from './renderer.js';
import { Input } from './input.js';

export class Surface {
  /** `scale`: device pixels drawn in a CSS pixel; without it, the screen's own, one for one. */
  constructor(canvas, { scale = 0 } = {}) {
    const gl = canvas.getContext('webgl2', { alpha: true, antialias: false, depth: false, stencil: false, premultipliedAlpha: true, powerPreference: 'high-performance' });
    if (!gl) throw Error('This browser has no WebGL 2.');
    Object.assign(this, { canvas, gl, scale, renderer: new Renderer(gl), layers: [], due: 0, inSight: true });
    this.input = new Input(canvas, (x, y, held) => this.at(x, y, held), (page, x, y) => this.place(page, x, y));
    this.seen = new IntersectionObserver(entries => {
      this.inSight = entries.at(-1).isIntersecting;
      for (const { page, shown } of this.layers) this.inSight && shown ? page.resume() : page.pause();
    });
    this.seen.observe(canvas);
    this.sized = new ResizeObserver(([entry]) => this.fit(entry));
    try { this.sized.observe(canvas, { box: 'device-pixel-content-box' }); } catch { this.sized.observe(canvas); }
  }

  fit(entry) {
    const box = !this.scale && entry.devicePixelContentBoxSize?.[0], { width, height } = entry.contentRect, scale = this.scale || devicePixelRatio;
    this.canvas.width = Math.max(1, box ? box.inlineSize : Math.round(width * scale));
    this.canvas.height = Math.max(1, box ? box.blockSize : Math.round(height * scale));
    this.onsize?.(width, height, this.canvas.width / width);
    this.paint();
  }

  /** Shows a document at a place (CSS pixels), over those already there. `paper`: the colour under it, or null for one that is clear;
   *  `radius`: its round corners; `still`: a picture of it (its address), shown until its first list. */
  add(page, { x = 0, y = 0, paper = [1, 1, 1, 1], radius = 0, still = null } = {}) {
    const layer = { page, x, y, paper, radius, shown: true, sheet: this.renderer.sheet(), still: null, lists: 0, fresh: 0 };
    layer.stops = [page.on('frame', frame => this.take(layer, frame)), page.on('closed', () => this.remove(page))];
    this.layers.push(layer);
    if (!this.inSight) page.pause();
    if (still) this.stand(layer, still).catch(() => {});
    return layer;
  }
  take(layer, { list, width, height, scale }) {
    layer.sheet.take(list, { width: Math.round(width * scale), height: Math.round(height * scale), scale });
    layer.lists++;
    layer.fresh++;
    if (layer.still) layer.still = this.renderer.forget(layer.still);
    this.ask();
  }
  async stand(layer, address) {
    const { width, height, scale } = layer.page, [w, h] = [Math.round(width * scale), Math.round(height * scale)];
    const picture = await createImageBitmap(await (await fetch(address)).blob(), { resizeWidth: w, resizeHeight: h, resizeQuality: 'high', imageOrientation: 'flipY', premultiplyAlpha: 'premultiply' });
    if (!layer.lists && this.layers.includes(layer)) layer.still = this.renderer.picture(picture);
    picture.close();
    this.ask();
  }
  remove(page) {
    const layer = this.layers.find(l => l.page === page);
    if (!layer) return;
    layer.stops.forEach(stop => stop());
    layer.sheet.drop();
    if (layer.still) this.renderer.forget(layer.still);
    this.layers.splice(this.layers.indexOf(layer), 1);
    if (this.input.keys === page) this.input.give(null);
    if (this.input.over === page) this.input.look(null);
    this.ask();
  }

  /** The document at a point of the window, or the one that `held` the pointer from its press; and the way back. */
  at(clientX, clientY, held) {
    const box = this.canvas.getBoundingClientRect(), x = clientX - box.left, y = clientY - box.top;
    const layer = this.layers.findLast(l => l.shown && (held ? l.page === held : l.lists && x >= l.x && y >= l.y && x < l.x + l.page.width && y < l.y + l.page.height));
    return layer ? { page: layer.page, x: x - layer.x, y: y - layer.y } : null;
  }
  place(page, x, y) {
    const box = this.canvas.getBoundingClientRect(), layer = this.layers.find(l => l.page === page);
    return [box.left + layer.x + x, box.top + layer.y + y];
  }

  ask() { this.due ||= requestAnimationFrame(() => { this.due = 0; this.paint(); }); }
  paint() {
    const { gl, renderer, canvas: { width, height } } = this, scale = width / (this.canvas.clientWidth || width);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const layer of this.layers) {
      const { page, sheet, paper, lists } = layer, place = { width, height, x: Math.round(layer.x * scale), y: Math.round(layer.y * scale), radius: layer.radius * scale };
      if (layer.shown && lists && !layer.radius) renderer.draw(sheet, { ...place, paper });
      else if (layer.shown && (lists || layer.still)) renderer.lay(lists ? renderer.texture(sheet, { paper }) : layer.still, place);
      for (; layer.fresh; layer.fresh--) page.drawn();
    }
  }
  end() {
    this.input.end();
    this.seen.disconnect();
    this.sized.disconnect();
    [...this.layers].forEach(({ page }) => this.remove(page));
  }
}
