// The list's layers (what an opacity, a filter, a mask or a blend holds together): where each ends, what it covers, and
// whether it needs a picture of its own or can be drawn as it comes ("fold").
import { ITEM } from './shaders.js';

/** The layers of a sheet's list, by the item that opens them. */
export function layersOf(sheet) {
  const { items, floats: { items: numbers } } = sheet.list, layers = new Map(), open = [];
  for (let i = 0; i < items.length / 16; i++) {
    const o = i * 16, kind = items[o] & 255;
    if (kind === ITEM.Begin) {
      const filter = sheet.filters[items[o + 13] - 1];
      const layer = {
        begin: i, end: -1, mask: -1, alpha: numbers[o + 12], filter: filter?.length ? filter : null, clip: items[o + 14] | 0,
        blend: Math.min(15, Math.max(0, numbers[o + 6] | 0)), isolated: numbers[o + 10] > 0, drawn: [], mixes: false, up: open.at(-1) || null,
      };
      layer.lifted = layer.filter ? layer.clip : -1;      // a filter's own clip cuts what comes out of it, not what goes in
      layers.set(i, layer);
      open.push(layer);
    } else if (kind === ITEM.End) {
      const layer = open.pop();
      if (layer) settle(sheet, layer, i);
    } else if (kind === ITEM.Mask) {
      const layer = open.at(-1);
      if (layer && layer.mask < 0) Object.assign(layer, { mask: i, masked: layer.drawn, drawn: [] });
    } else if (open.length) {
      const layer = open.at(-1), b = sheet.bounds(i, layer.lifted);
      if (kind === ITEM.Backdrop) layer.mixes = true;
      if (b) { b.glyph = kind === ITEM.Glyph; layer.drawn.push(b); }
    }
  }
  return layers;
}

const around = list => list.reduce((a, b) => a ? [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])] : b, null);
const both = (a, b) => [Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.min(a[2], b[2]), Math.min(a[3], b[3])];

function settle(sheet, layer, end) {
  layer.end = end;
  let box = around(layer.drawn);
  if (layer.mask >= 0) {
    const mask = around(layer.masked);
    box = box && mask ? both(box, mask) : null;
  }
  if (!box || box[2] <= box[0] || box[3] <= box[1] || layer.alpha <= 1 / 510) { layer.mode = 'skip'; return; }
  let reach = 0;                                          // how far a filter spreads what it is given
  if (layer.filter) {
    const m = sheet.matrixOf(layer.begin), s = sheet.scale * Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2]));
    for (const op of layer.filter) if (op.kind > 1) reach += 3 * op.sigma * s + Math.max(Math.abs(op.dx), Math.abs(op.dy)) * s + 1;
    reach = Math.ceil(reach);
    box = [box[0] - reach, box[1] - reach, box[2] + reach, box[3] + reach];
  }
  const alone = layer.filter || layer.mask >= 0 || layer.blend || layer.isolated && layer.mixes;
  layer.mode = alone || layer.alpha < 0.999 && overlap(layer) ? 'picture' : 'fold';
  if (layer.up) {
    // What it covers counts in the layer around it.
    if (layer.mode === 'picture' || layer.alpha < 0.999) box.nested = true;
    layer.up.mixes ||= layer.blend > 0 || layer.mode === 'fold' && layer.mixes;
    const clip = layer.filter && sheet.clip(layer.clip);
    if (layer.mode === 'fold') layer.up.drawn.push(...layer.drawn);
    else layer.up.drawn.push(clip ? Object.assign(both(box, [clip.x0, clip.y0, clip.x1, clip.y1]), { nested: true }) : box);
  }
  const x = Math.max(-reach, Math.floor(box[0])), y = Math.max(-reach, Math.floor(box[1]));
  layer.box = { x, y, w: Math.min(sheet.width + reach, Math.ceil(box[2])) - x, h: Math.min(sheet.height + reach, Math.ceil(box[3])) - y };
  if (layer.box.w <= 0 || layer.box.h <= 0) layer.mode = 'skip';
}

/** Whether things a translucent layer holds lie over one another (a text's glyphs among themselves do not count). */
function overlap({ drawn }) {
  if (drawn.length > 200 || drawn.some(b => b.nested)) return true;
  return drawn.some((a, i) => drawn.slice(i + 1).some(b =>
    !(a.glyph && b.glyph) && Math.min(a[2], b[2]) - Math.max(a[0], b[0]) > 4.5 && Math.min(a[3], b[3]) - Math.max(a[1], b[1]) > 4.5));
}
