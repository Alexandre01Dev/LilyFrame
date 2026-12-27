// A page opened like a model: each thing stands one step over what it is painted on, with a side and a shadow, for a view in space
// (space.js). Made from the list and from whose its items are (`open({ owners: true })`), it knows nothing of the page itself.
import { ITEM, SHAPE_WORDS } from './shaders.js';

/** A step has eight heights: the copies that make a side go between. */
export const STEP = 8;
const SIDE = 6, MOST = 10;
/** Whether an item is a thing others can stand on, with a side and a shadow of its own: not a text, a border, nor a drawing on a clear ground. */
function isPaper({ list: { items, floats }, full }, i) {
  const o = i * 16, what = kind(items, i), shape = (items[o + 13] - 1) * SHAPE_WORDS;
  if ((items[o + 1] & 255) <= 100) return false;
  if (what === ITEM.Shape) return !floats.shapes.subarray(shape + 8, shape + 21).some(Boolean);      // (a border's widths, what is cut out of it, a texture)
  return what === ITEM.Rect || what === ITEM.Image && full.has(items[o + 13]);
}

/** The same document with its layers apart, for `Renderer.draw` with a view. The sheet given is not changed. */
export function relief(sheet) {
  const pieces = piecesOf(sheet), { items } = sheet.list, copies = [];
  for (const piece of pieces) {
    if (piece.paper && piece.level) copies.push(...shadow(sheet, piece), ...sides(piece));
    copies.push({ from: piece.from, to: piece.to, height: piece.level * STEP });
  }
  copies.forEach((copy, order) => { copy.order = order; });
  copies.sort((a, b) => a.height - b.height || a.order - b.order);
  const made = new Uint32Array(copies.reduce((sum, c) => sum + c.to - c.from, 0) * 16);
  let at = 0;
  for (const { from, to, height, change } of copies) {
    made.set(items.subarray(from * 16, to * 16), at);
    for (let o = at; o < at + (to - from) * 16; o += 16) made[o] |= height << 8;
    change?.(made.subarray(at, at + 16));
    at += (to - from) * 16;
  }
  const apart = Object.create(sheet);
  apart.list = { ...sheet.list, items: made, floats: { ...sheet.list.floats, items: new Float32Array(made.buffer) } };
  apart.words = sheet.apart;
  apart.put(0, made, true);
  for (let unit = 1; unit < 5; unit++) apart.words[unit] = sheet.words[unit];
  return apart;
}

/** What moves as one: the items an element paints in a row, or all that an opacity or a filter holds together. */
function piecesOf(sheet) {
  const { items, owners } = sheet.list, count = items.length / 16, starts = new Set(), pieces = [], papers = [];
  for (let k = 0; k < owners.length; k += 2) starts.add(owners[k]);
  for (let from = 0, to; from < count; from = to) {
    to = from + 1;
    if (kind(items, from) === ITEM.Begin) for (let open = 1; open && to < count; to++) open += (kind(items, to) === ITEM.Begin) - (kind(items, to) === ITEM.End);
    else while (to < count && !starts.has(to) && kind(items, to) !== ITEM.Begin) to++;
    const piece = { from, to, box: null, paper: 0, level: 0 };
    let first = -1;
    for (let i = from; i < to; i++) {
      const box = kind(items, i) >= ITEM.Begin && kind(items, i) < ITEM.Shape ? null : sheet.bounds(i);
      if (!box) continue;
      piece.box = piece.box ? [Math.min(piece.box[0], box[0]), Math.min(piece.box[1], box[1]), Math.max(piece.box[2], box[2]), Math.max(piece.box[3], box[3])] : box;
      if (first < 0 && isPaper(sheet, i)) first = i;
    }
    if (!piece.box) { pieces.push(piece); continue; }
    if (first >= 0 && area(sheet.bounds(first)) > 0.6 * area(piece.box)) Object.assign(piece, { paper: 1, first, paperBox: sheet.bounds(first) });
    const base = papers.findLast(p => within(piece.box, p.paperBox));
    const whole = piece.paper && area(piece.paperBox) > 0.9 * sheet.width * sheet.height;
    piece.base = base || null;
    piece.level = whole && !base?.level ? 0 : Math.min(MOST, (base ? base.level : 0) + 1);
    if (piece.paper) papers.push(piece);
    pieces.push(piece);
  }
  return pieces;
}
const kind = (items, i) => items[i * 16] & 255;
const area = b => (b[2] - b[0]) * (b[3] - b[1]);
/** Whether a box lies on another, but for a little at its edge. */
const within = (a, b) => {
  const w = Math.min(a[2], b[2]) - Math.max(a[0], b[0]), h = Math.min(a[3], b[3]) - Math.max(a[1], b[1]);
  return w > 0 && h > 0 && w * h > 0.85 * area(a);
};

/** Its thickness: the same thing, darker, under it. */
const sides = ({ first, level }) => Array.from({ length: SIDE }, (_, k) => ({ from: first, to: first + 1, height: level * STEP - SIDE + k, change: words => { words[1] = darker(words[1]); } }));
const darker = rgba => [24, 16, 8].reduce((made, s) => made | Math.round((rgba >>> s & 255) * 0.72) << s, rgba & 255) >>> 0;

/** Its shadow on what it stands on: soft, so of a few, each larger and lighter. */
function shadow(sheet, { first, base, paperBox: [x0, y0, x1, y1] }) {
  const { items, floats } = sheet.list, s = sheet.scale, shape = items[first * 16 + 13] - 1;
  const radius = kind(items, first) === ITEM.Shape ? Math.max(...floats.shapes.subarray(shape * SHAPE_WORDS, shape * SHAPE_WORDS + 4)) : floats.items[first * 16 + 10];
  return [2, 6, 11].map(grow => ({
    from: first, to: first + 1, height: (base ? base.level : 0) * STEP + 1,
    change: words => {
      const numbers = new Float32Array(words.buffer, words.byteOffset, 16);
      words.set([words[0] & ~255 | ITEM.Rect, 0x0000001C]);
      numbers.set([x0 / s - grow, y0 / s - grow + 6, (x1 - x0) / s + 2 * grow, (y1 - y0) / s + 2 * grow, 0, 0, 0, 0, radius + grow, radius + grow], 2);
      words.set([0, 0, items[first * 16 + 14], 0], 12);
    },
  }));
}
