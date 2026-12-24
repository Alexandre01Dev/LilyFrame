// A canvas that shows documents, one over another, each at its place, to the pixel, and gives them what the visitor does.
import { Renderer } from './renderer.js';
import { Input } from './input.js';

export class Surface {
  constructor(canvas) {
    const gl = canvas.getContext('webgl2', { alpha: true, antialias: false, depth: false, stencil: false, premultipliedAlpha: true, powerPreference: 'high-performance' });
    if (!gl) throw Error('This browser has no WebGL 2.');
    Object.assign(this, { canvas, gl, renderer: new Renderer(gl), layers: [], due: 0 });
    this.input = new Input(canvas, (x, y, held) => this.at(x, y, held));
    this.seen = new IntersectionObserver(([{ isIntersecting }]) => this.layers.forEach(({ page }) => isIntersecting ? page.resume() : page.pause()));
    this.seen.observe(canvas);
    this.sized = new ResizeObserver(([entry]) => this.fit(entry));
    try { this.sized.observe(canvas, { box: 'device-pixel-content-box' }); } catch { this.sized.observe(canvas); }
  }

  /** The canvas has the pixels of the screen, one for one. */
  fit(entry) {
    const box = entry.devicePixelContentBoxSize?.[0], { width, height } = entry.contentRect;
    this.canvas.width = Math.max(1, box ? box.inlineSize : Math.round(width * devicePixelRatio));
    this.canvas.height = Math.max(1, box ? box.blockSize : Math.round(height * devicePixelRatio));
    this.onsize?.(width, height, this.canvas.width / width);
    this.paint();
  }

  /** Shows a document at a place (CSS pixels), over those already there; `paper`: the colour under it, or null for one that is clear. */
  add(page, { x = 0, y = 0, paper = [1, 1, 1, 1] } = {}) {
    const layer = { page, x, y, paper, shown: true, sheet: this.renderer.sheet(), lists: 0 };
    layer.stops = [
      page.on('frame', frame => {
        layer.sheet.take(frame.list, { width: Math.round(frame.width * frame.scale), height: Math.round(frame.height * frame.scale), scale: frame.scale });
        layer.lists++;
        this.ask();
      }),
      page.on('closed', () => this.remove(page)),
    ];
    this.layers.push(layer);
    return layer;
  }
  remove(page) {
    const layer = this.layers.find(l => l.page === page);
    if (!layer) return;
    layer.stops.forEach(stop => stop());
    layer.sheet.drop();
    this.layers.splice(this.layers.indexOf(layer), 1);
    if (this.input.keys === page) this.input.give(null);
    if (this.input.over === page) this.input.look(null);
    this.ask();
  }

  /** The document at a point of the window, or the one that `held` the pointer from its press. */
  at(clientX, clientY, held) {
    const box = this.canvas.getBoundingClientRect(), x = clientX - box.left, y = clientY - box.top;
    const layer = this.layers.findLast(l => l.shown && (held ? l.page === held : l.lists && x >= l.x && y >= l.y && x < l.x + l.page.width && y < l.y + l.page.height));
    return layer ? { page: layer.page, x: x - layer.x, y: y - layer.y } : null;
  }

  ask() { this.due ||= requestAnimationFrame(() => { this.due = 0; this.paint(); }); }
  paint() {
    const { gl, canvas: { width, height } } = this, scale = width / (this.canvas.clientWidth || width);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const { sheet, x, y, paper, shown, lists, page } of this.layers) {
      if (!lists) continue;
      if (shown) this.renderer.draw(sheet, { width, height, x: Math.round(x * scale), y: Math.round(y * scale), paper });
      page.drawn();
    }
  }
  end() {
    this.input.end();
    this.seen.disconnect();
    this.sized.disconnect();
    [...this.layers].forEach(({ page }) => this.remove(page));
  }
}
