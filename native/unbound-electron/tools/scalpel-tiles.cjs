'use strict';
// How scalpel's window is shared between its panes, as a tiling window manager (i3) shares a screen: a tree whose
// leaves are panes ({ pane: id }) and whose nodes split their space in two, side by side ({ dir: 'row' }) or one above
// the other ({ dir: 'column' }), the first child given `ratio` of it. Splitting a pane puts the new one after it, half
// each; closing one gives its space to what was beside it; dragging one onto another puts it on that side of it, or
// swaps the two. A split's path is the way down to it from the top, one
// letter a node: 'a' its first child, 'b' its second ('' the top). Nothing here draws: the page lays the tree out, the
// main process keeps it.

const MIN = 0.12;
const MAX = 1 - MIN;
const clampRatio = (r) => (Number.isFinite(r) ? Math.min(MAX, Math.max(MIN, r)) : 0.5);

const leaf = (id) => ({ pane: id });
const isLeaf = (node) => Boolean(node) && node.pane !== undefined;

/** The panes, in the order the tree has them: left to right, top to bottom. */
function ids(node) {
  if (!node) return [];
  return isLeaf(node) ? [node.pane] : [...ids(node.a), ...ids(node.b)];
}

/** `id`'s pane split in two along `dir`: it keeps the first half, `newId` the second (the first with `before`). */
function split(node, id, newId, dir, { before = false } = {}) {
  if (!node) return leaf(newId);
  if (isLeaf(node)) {
    if (node.pane !== id) return node;
    const [a, b] = before ? [leaf(newId), node] : [node, leaf(newId)];
    return { dir: dir === 'column' ? 'column' : 'row', ratio: 0.5, a, b };
  }
  const a = split(node.a, id, newId, dir, { before });
  const b = a === node.a ? split(node.b, id, newId, dir, { before }) : node.b;
  return a === node.a && b === node.b ? node : { ...node, a, b };
}

/** The tree without `id`'s pane: what was beside it takes its place. null once the last is gone. */
function remove(node, id) {
  if (!node) return null;
  if (isLeaf(node)) return node.pane === id ? null : node;
  const a = remove(node.a, id);
  const b = remove(node.b, id);
  if (!a) return b;
  if (!b) return a;
  return a === node.a && b === node.b ? node : { ...node, a, b };
}

/** The split at `path`, or null. */
function at(node, path) {
  let n = node;
  for (const step of path) {
    if (!n || isLeaf(n)) return null;
    n = step === 'a' ? n.a : n.b;
  }
  return n && !isLeaf(n) ? n : null;
}

/** The split at `path` given `ratio` to its first child (kept between MIN and MAX). */
function resize(node, path, ratio) {
  if (!node || isLeaf(node)) return node;
  if (path === '') return { ...node, ratio: clampRatio(ratio) };
  const side = path[0] === 'a' ? 'a' : 'b';
  const child = resize(node[side], path.slice(1), ratio);
  return child === node[side] ? node : { ...node, [side]: child };
}

/** Each pane's place in `box` (the whole is 0..1 both ways when not given), by id. */
function rects(node, box = { x: 0, y: 0, w: 1, h: 1 }, out = new Map()) {
  if (!node) return out;
  if (isLeaf(node)) {
    out.set(node.pane, box);
    return out;
  }
  const r = node.ratio;
  if (node.dir === 'row') {
    rects(node.a, { x: box.x, y: box.y, w: box.w * r, h: box.h }, out);
    rects(node.b, { x: box.x + box.w * r, y: box.y, w: box.w * (1 - r), h: box.h }, out);
  } else {
    rects(node.a, { x: box.x, y: box.y, w: box.w, h: box.h * r }, out);
    rects(node.b, { x: box.x, y: box.y + box.h * r, w: box.w, h: box.h * (1 - r) }, out);
  }
  return out;
}

/** The way a pane `w` by `h` (pixels) is best split: side by side when it is wider than tall, as i3's autotiling. */
const splitFor = (w, h) => (w >= h ? 'row' : 'column');

const AXIS = { left: 'row', right: 'row', up: 'column', down: 'column' };

/**
 * The pane beside `id` toward `direction` (left, right, up or down): of the ones whose edge faces it there and that
 * run along it, the nearest, then the one most along it. null at the window's edge.
 */
function neighbor(node, id, direction) {
  const all = rects(node);
  const from = all.get(id);
  if (!from || !AXIS[direction]) return null;
  const E = 1e-9;
  let best = null;
  for (const [other, r] of all) {
    if (other === id) continue;
    let gap;
    let overlap;
    if (direction === 'left' || direction === 'right') {
      gap = direction === 'right' ? r.x - (from.x + from.w) : from.x - (r.x + r.w);
      overlap = Math.min(from.y + from.h, r.y + r.h) - Math.max(from.y, r.y);
    } else {
      gap = direction === 'down' ? r.y - (from.y + from.h) : from.y - (r.y + r.h);
      overlap = Math.min(from.x + from.w, r.x + r.w) - Math.max(from.x, r.x);
    }
    if (gap < -E || overlap <= E) continue;
    if (!best || gap < best.gap - E || (Math.abs(gap - best.gap) <= E && overlap > best.overlap)) best = { id: other, gap, overlap };
  }
  return best ? best.id : null;
}

/** The path to the leaf of `id`, as letters, or null. */
function pathOf(node, id, path = '') {
  if (!node) return null;
  if (isLeaf(node)) return node.pane === id ? path : null;
  return pathOf(node.a, id, `${path}a`) ?? pathOf(node.b, id, `${path}b`);
}

/**
 * The divider beside `id`'s pane moved toward `direction` by `step` (of its split's space): the one on that side of
 * the pane, else the one on the other side (the pane then shrinks). The tree as it was when there is none that way.
 */
function nudge(node, id, direction, step = 0.05) {
  const path = pathOf(node, id);
  const axis = AXIS[direction];
  if (path === null || !axis) return node;
  const forward = direction === 'right' || direction === 'down';
  // (From the nearest split up: the pane in the first child of a split along the axis has the divider on its far side.)
  const candidates = [];
  for (let i = path.length - 1; i >= 0; i--) {
    const splitPath = path.slice(0, i);
    const s = at(node, splitPath);
    if (s && s.dir === axis) candidates.push({ splitPath, inFirst: path[i] === 'a', ratio: s.ratio });
  }
  const own = candidates.find((c) => c.inFirst === forward) || candidates[0];
  if (!own) return node;
  return resize(node, own.splitPath, own.ratio + (forward ? step : -step));
}

/** The tree with panes `a` and `b` in each other's place, the splits as they were. */
function swap(node, a, b) {
  if (!node) return node;
  if (isLeaf(node)) return node.pane === a ? leaf(b) : node.pane === b ? leaf(a) : node;
  const x = swap(node.a, a, b);
  const y = swap(node.b, a, b);
  return x === node.a && y === node.b ? node : { ...node, a: x, b: y };
}

const SIDES = { left: ['row', true], right: ['row', false], top: ['column', true], bottom: ['column', false] };

/**
 * `id`'s pane taken to `target`'s (a pane dragged onto another): on `side` of it (left, right, top or bottom), the
 * target split in two there, half each, what was beside `id` taking its old place; 'center', the two swapped. The tree
 * as it was for a pane onto itself, an unknown one, or an unknown side.
 */
function move(node, id, target, side) {
  const known = new Set(ids(node));
  if (id === target || !known.has(id) || !known.has(target)) return node;
  if (side === 'center') return swap(node, id, target);
  const way = SIDES[side];
  if (!way) return node;
  return split(remove(node, id), target, id, way[0], { before: way[1] });
}

/** A tree read from anywhere made sound: known panes once each, splits with both children, ratios in range. */
function normalize(node, known = null, seen = new Set()) {
  if (!node || typeof node !== 'object') return null;
  if (node.pane !== undefined) {
    if ((known && !known.has(node.pane)) || seen.has(node.pane)) return null;
    seen.add(node.pane);
    return leaf(node.pane);
  }
  const a = normalize(node.a, known, seen);
  const b = normalize(node.b, known, seen);
  if (!a || !b) return a || b;
  return { dir: node.dir === 'column' ? 'column' : 'row', ratio: clampRatio(node.ratio), a, b };
}

/** The tree's shape, its ratios left out: the page builds the panes' boxes again only when this changes. */
function shape(node) {
  if (!node) return '';
  return isLeaf(node) ? String(node.pane) : `${node.dir}(${shape(node.a)},${shape(node.b)})`;
}

module.exports = { MIN, MAX, leaf, isLeaf, ids, split, remove, at, resize, rects, splitFor, neighbor, pathOf, nudge, swap, move, normalize, shape };
