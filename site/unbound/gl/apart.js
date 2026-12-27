// A canvas's documents seen in space, their layers apart, leaning with the pointer: what surface.js does flat, through a view.
import { relief, STEP } from './relief.js';
import { view, at } from './space.js';

/** How high one step is, in pixels of the page. */
const HIGH = 22;

export function apart(surface) {
  const { canvas, gl, renderer } = surface, lean = { x: 0.5, y: 0.5, now: [0.35, -0.3] };
  const seen = ({ page, x, y }) => {
    const s = page.scale, [w, h] = [page.width * s, page.height * s], { width, height } = canvas;
    return view({ width, height, w, h, x: x * s + (w - width) / 2, y: y * s + (h - height) / 2, lean: lean.now[0], turn: lean.now[1], size: 0.72 });
  };
  canvas.addEventListener('pointermove', e => { Object.assign(lean, { x: e.clientX / innerWidth, y: e.clientY / innerHeight }); surface.ask(); });
  surface.paint = () => {
    const { width, height } = canvas, wanted = [0.75 - lean.y * 0.8, lean.x * 1.2 - 0.6];
    lean.now = lean.now.map((v, i) => v + (wanted[i] - v) * 0.12);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    for (const layer of surface.layers) {
      if (!layer.lists) continue;
      if (layer.fresh) layer.apart = relief(layer.sheet);
      renderer.draw(layer.apart, { width, height, view: seen(layer), step: HIGH * layer.page.scale / STEP, paper: layer.paper });
      for (; layer.fresh; layer.fresh--) layer.page.drawn();
    }
    if (Math.hypot(wanted[0] - lean.now[0], wanted[1] - lean.now[1]) > 0.002) surface.ask();
  };
  surface.at = (clientX, clientY, held) => {
    const box = canvas.getBoundingClientRect(), x = (clientX - box.left) / box.width * 2 - 1, y = 1 - (clientY - box.top) / box.height * 2;
    for (const layer of surface.layers.toReversed()) {
      const { page, lists } = layer, place = lists && (!held || held === page) && at(seen(layer), x, y)?.map(v => v / page.scale);
      if (place && (held || place[0] >= 0 && place[1] >= 0 && place[0] < page.width && place[1] < page.height)) return { page, x: place[0], y: place[1] };
    }
    return null;
  };
}
