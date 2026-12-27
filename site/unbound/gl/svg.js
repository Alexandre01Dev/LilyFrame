// Where the shapes of an <svg> are: their matrices, how long a line is, a point on it. The engine draws an <svg> as one picture and says
// nothing of what is inside, so it is worked out from the attributes. Points and matrices are the worker's own DOMPoint and DOMMatrix.
import { SVGElement } from './elements.js';
import { Rect, content } from './boxes.js';

const { PI, sin, cos, atan2, hypot, min, max } = Math, PIECES = 48;          // how many lines a curve is cut in
const NUMBER = '[+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:e[+-]?\\d+)?', numbers = text => (text?.match(new RegExp(NUMBER, 'gi')) || []).map(Number);
const pairs = all => Array.from({ length: all.length >> 1 }, (_, i) => [all[2 * i], all[2 * i + 1]]);

// ---- Matrices ----
/** `translate(2 3) rotate(45)`, as one matrix. */
function turned(text) {
  let all = new DOMMatrix();
  for (const [, name, inside] of (text || '').matchAll(/(\w+)\s*\(([^)]*)\)/g)) {
    const values = numbers(inside), [a = 0, b, c] = values;
    if (name === 'matrix') all = all.multiply(new DOMMatrix(values));
    if (name === 'translate') all = all.translate(a, b || 0);
    if (name === 'scale') all = all.scale(a, b ?? a);
    if (name === 'rotate') all = all.translate(b || 0, c || 0).rotate(a).translate(-b || 0, -c || 0);
    if (name === 'skewX' || name === 'skewY') all = all[name](a);
  }
  return all;
}
/** From the units of a `viewBox` to a box of this size, as `preserveAspectRatio` fits it. */
function fitted(svg, width, height) {
  const [x, y, w, h] = numbers(svg.getAttribute('viewBox')), how = svg.getAttribute('preserveAspectRatio') || 'xMidYMid';
  if (!w || !h) return new DOMMatrix();
  if (how === 'none') return new DOMMatrix([width / w, 0, 0, height / h, -x * width / w, -y * height / h]);
  const scale = Math[how.includes('slice') ? 'max' : 'min'](width / w, height / h);
  const place = (axis, room) => room * (how.includes(axis + 'Min') ? 0 : how.includes(axis + 'Max') ? 1 : .5);
  return new DOMMatrix([scale, 0, 0, scale, place('x', width - w * scale) - x * scale, place('Y', height - h * scale) - y * scale]);
}

// ---- Lines ----
/** A point of a Bézier curve of any degree. */
const along = (points, t) => (points.length === 1 ? points[0] : along(points.slice(1).map(([x, y], i) => [points[i][0] + (x - points[i][0]) * t, points[i][1] + (y - points[i][1]) * t]), t));
/** The points of an elliptical arc from one end to the other (SVG 2, "Conversion from endpoint to center parameterization"). */
function arc([x0, y0], [a, b, turn, large, sweep], [x1, y1]) {
  if (!a || !b || (x0 === x1 && y0 === y1)) return [[x1, y1]];
  const c = cos(turn * PI / 180), s = sin(turn * PI / 180), dx = (x0 - x1) / 2, dy = (y0 - y1) / 2, px = c * dx + s * dy, py = c * dy - s * dx;
  const grow = max(1, hypot(px / a, py / b)), rx = Math.abs(a) * grow, ry = Math.abs(b) * grow;
  const k = (large === sweep ? -1 : 1) * Math.sqrt(max(0, 1 / hypot(px / rx, py / ry) ** 2 - 1)), qx = k * rx * py / ry, qy = -k * ry * px / rx;
  const from = atan2((py - qy) / ry, (px - qx) / rx), by = atan2((-py - qy) / ry, (-px - qx) / rx) - from, all = by + (sweep && by < 0 ? 2 * PI : !sweep && by > 0 ? -2 * PI : 0);
  return Array.from({ length: PIECES }, (_, i) => {
    const at = from + all * (i + 1) / PIECES, x = rx * cos(at) + qx, y = ry * sin(at) + qy;
    return [c * x - s * y + (x0 + x1) / 2, s * x + c * y + (y0 + y1) / 2];
  });
}
/** Path data as lines, each a list of points. */
function path(data) {
  const SIZE = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7 }, gap = '[\\s,]*', ARC = new RegExp(`(${NUMBER})${gap}(${NUMBER})${gap}(${NUMBER})${gap}([01])${gap}([01])${gap}(${NUMBER})${gap}(${NUMBER})`, 'gi');
  const all = [];
  let line = null, x = 0, y = 0, handle = null, before = '';
  const to = point => { line ||= all[all.push([[x, y]]) - 1]; line.push(point); [x, y] = point; };
  const curve = points => { handle = points.at(-2); Array.from({ length: PIECES }, (_, i) => along([[x, y], ...points], (i + 1) / PIECES)).forEach(to); };
  /** The last curve's handle seen from the other side, when it was a curve of the same kind. */
  const mirrored = kinds => (kinds.includes(before) ? [2 * x - handle[0], 2 * y - handle[1]] : [x, y]);
  for (const [, letter, inside] of (data || '').matchAll(/([mlhvcsqtaz])([^mlhvcsqtaz]*)/gi)) {
    const kind = letter.toUpperCase(), values = kind === 'A' ? [...inside.matchAll(ARC)].flatMap(one => one.slice(1).map(Number)) : numbers(inside);
    if (kind === 'Z') { if (line) to(line[0]); line = null; before = kind; }
    for (let at = 0; at + SIZE[kind] <= values.length; at += SIZE[kind]) {
      const v = values.slice(at, at + SIZE[kind]), [ox, oy] = letter === kind ? [0, 0] : [x, y], points = pairs(v).map(([a, b]) => [a + ox, b + oy]);
      if (kind === 'M' && !at) { line = null; [x, y] = points[0]; }
      else if (kind === 'M' || kind === 'L') to(points[0]);
      else if (kind === 'H') to([v[0] + ox, y]);
      else if (kind === 'V') to([x, v[0] + oy]);
      else if (kind === 'A') arc([x, y], v, [v[5] + ox, v[6] + oy]).forEach(to);
      else curve(kind === 'S' ? [mirrored('CS'), ...points] : kind === 'T' ? [mirrored('QT'), ...points] : points);
      before = kind;
    }
  }
  return all;
}
/** A shape as such lines: worked out again when one of its attributes changed. */
const known = new WeakMap();
function lines(shape) {
  const said = [...shape.$attributes.values()].join(), last = known.get(shape);
  if (last?.said === said) return last.all;
  const all = drawn(shape);
  known.set(shape, { said, all });
  return all;
}
function drawn(shape) {
  const said = name => numbers(shape.getAttribute(name))[0] || 0, corners = () => pairs(numbers(shape.getAttribute('points')));
  switch (shape.localName) {
    case 'path': return path(shape.getAttribute('d'));
    case 'line': return [[[said('x1'), said('y1')], [said('x2'), said('y2')]]];
    case 'polyline': return [corners()];
    case 'polygon': { const all = corners(); return [[...all, ...all.slice(0, 1)]]; }
    case 'circle': case 'ellipse': {
      const cx = said('cx'), cy = said('cy'), rx = said('r') || said('rx'), ry = said('r') || said('ry');
      return path(`M${cx + rx} ${cy}A${rx} ${ry} 0 0 1 ${cx - rx} ${cy}A${rx} ${ry} 0 0 1 ${cx + rx} ${cy}Z`);
    }
    case 'rect': case 'image': {
      const w = said('width'), h = said('height'), rx = min(w / 2, said('rx') || said('ry')), ry = min(h / 2, said('ry') || said('rx')), corner = (x, y) => `a${rx} ${ry} 0 0 1 ${x} ${y}`;
      return path(`M${said('x') + rx} ${said('y')}h${w - 2 * rx}${corner(rx, ry)}v${h - 2 * ry}${corner(-rx, ry)}h${2 * rx - w}${corner(-rx, -ry)}v${2 * ry - h}${corner(rx, -ry)}Z`);
    }
  }
  return [];
}
/** Each line of a shape from one point to the next, and its length. */
const steps = shape => lines(shape).flatMap(line => line.slice(1).map((to, i) => [line[i], to, hypot(to[0] - line[i][0], to[1] - line[i][1])]));
/** The points of what is inside an element, in its units. */
const points = (element, matrix) => [...lines(element).flat().map(([x, y]) => new DOMPoint(x, y).matrixTransform(matrix)), ...element.children.flatMap(one => points(one, matrix.multiply(turned(one.getAttribute('transform')))))];

// ---- What is at a point ----
const UNSEEN = /^(defs|symbol|clippath|mask|marker|pattern|filter|\w+gradient|title|desc|metadata|style|script)$/, FAR = 40;
/** Whether a point is inside lines, each taken as closed. */
function inside(all, x, y, rule) {
  let turns = 0;
  for (const line of all) line.forEach(([x1, y1], i) => {
    const [x2, y2] = line[(i + 1) % line.length];
    if (y1 <= y !== y2 <= y && x < x1 + (y - y1) / (y2 - y1) * (x2 - x1)) turns += y2 > y1 ? 1 : -1;
  });
  return rule === 'evenodd' ? turns % 2 !== 0 : turns !== 0;
}
/** How far a point is from a line. */
function away([[x1, y1], [x2, y2], length], x, y) {
  const at = length && min(1, max(0, ((x - x1) * (x2 - x1) + (y - y1) * (y2 - y1)) / length ** 2));
  return hypot(x - x1 - at * (x2 - x1), y - y1 - at * (y2 - y1));
}
/** The last drawn of an element and of those in it that shows at a point of the window. */
function shown(element, x, y) {
  const style = name => element.$doc.$ask(`style ${element.$n} ${name}`) || '';
  if (UNSEEN.test(element.localName) || style('display') === 'none') return null;
  for (const one of element.children.toReversed()) {
    const found = shown(one, x, y);
    if (found) return found;
  }
  const all = lines(element);
  if (!all.length) return null;
  const at = new DOMPoint(x, y).matrixTransform(element.getScreenCTM().inverse()), near = min(...steps(element).map(one => away(one, at.x, at.y)));
  if (!inside(all, at.x, at.y) && !(near < FAR)) return null;                // (nothing is asked of the engine for what is far)
  const filled = inside(all, at.x, at.y, style('fill-rule')) && (element.localName === 'image' || style('fill') !== 'none'), lined = style('stroke') !== 'none' && near <= parseFloat(style('stroke-width')) / 2;
  return (filled || lined) && style('pointer-events') !== 'none' && style('visibility') === 'visible' ? element : null;
}

// ---- What a script asks ----
let pen;
Object.defineProperties(SVGElement.prototype, Object.getOwnPropertyDescriptors({
  getTotalLength() { return steps(this).reduce((sum, [, , length]) => sum + length, 0); },
  getPointAtLength(at) {
    let left = max(0, at), end = [0, 0];
    for (const [from, to, length] of steps(this)) {
      if (left <= length) return new DOMPoint(...along([from, to], length && left / length));
      left -= length;
      end = to;
    }
    return new DOMPoint(...end);
  },
  getBBox() {
    const all = points(this, new DOMMatrix());
    if (!all.length) return new Rect();
    const [x, y] = ['x', 'y'].map(axis => min(...all.map(one => one[axis])));
    return new Rect(x, y, ...['x', 'y'].map((axis, i) => max(...all.map(one => one[axis])) - [x, y][i]));
  },
  /** The width of its text, by a canvas of the same font: the engine draws an <svg> as one picture and says nothing of a text in it. */
  getComputedTextLength() {
    pen ||= new OffscreenCanvas(1, 1).getContext('2d');
    this.$doc.fonts.$come();
    pen.font = ['font-style', 'font-weight', 'font-size', 'font-family'].map(name => this.$doc.$ask(`style ${this.$n} ${name}`)).join(' ');
    return pen.measureText(this.textContent).width;
  },
  /** From its units to the window's pixels. */
  getScreenCTM() {
    const inner = this.localName === 'svg', { x, y, width, height } = !inner ? {} : this.ownerSVGElement ? Object.fromEntries(['x', 'y', 'width', 'height'].map(name => [name, numbers(this.getAttribute(name))[0] || 0])) : content(this);
    const above = this.ownerSVGElement ? this.parentElement.getScreenCTM() : new DOMMatrix();
    return inner ? above.translate(x, y).multiply(fitted(this, width, height)) : above.multiply(turned(this.getAttribute('transform')));
  },
  /** From its units to the pixels of the <svg> around everything. */
  getCTM() {
    let root = this;
    while (root.ownerSVGElement) root = root.ownerSVGElement;
    const { x, y } = content(root);
    return new DOMMatrix().translate(-x, -y).multiply(this.getScreenCTM());
  },
  createSVGPoint() { return new DOMPoint(); },
  createSVGMatrix() { return new DOMMatrix(); },
  get points() { return /^poly/.test(this.localName) ? pairs(numbers(this.getAttribute('points'))).map(([x, y]) => new DOMPoint(x, y)) : undefined; },
  get viewBox() { const [x = 0, y = 0, width = 0, height = 0] = numbers(this.getAttribute('viewBox')); return { baseVal: new Rect(x, y, width, height) }; },
  /** The shape at a point of the window, in the whole <svg>; itself where there is none. */
  $shape(x, y) { return shown(this, x, y) || this; },
  // (The engine plays by itself what an <svg> animates: a script cannot hold it.)
  pauseAnimations() {},
  unpauseAnimations() {},
}));
