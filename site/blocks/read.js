// Reads a page from its own HTML: its blocks, its water, its words, and where each one is. Everything else is made from this,
// so the page seen flat and the world one walks in cannot disagree. Lengths are in CSS pixels, from the page's top left corner.
// A block's depth is written in its CSS: `--high` (in squares of the grid) and `--door` (side, size, place along the side). A title may
// say where its middle is when it stands (`--middle`, in squares from the left of the grid).

const NAMES = { south: 1, west: 2, north: 3, east: 4 };
export const rgb = (text) => { const v = (text.match(/[\d.]+/g) || []).map(Number); return v.length && v[3] !== 0 ? v.slice(0, 3).map((n) => n / 255) : null; };

export function readPage(page) {
  const from = page.getBoundingClientRect(), look = getComputedStyle(page), u = parseFloat(look.gridTemplateColumns);
  const place = (r) => ({ x: r.left - from.left, y: r.top - from.top, w: r.width, h: r.height });
  const paper = rgb(look.backgroundColor) || [0, 0, 0], shapes = [], blocks = [];
  for (const e of page.querySelectorAll('.pool, .block')) {
    const style = getComputedStyle(e), box = { ...place(e.getBoundingClientRect()), e, colour: rgb(style.backgroundColor) || paper, bare: !rgb(style.backgroundColor) };
    if (!box.w) continue;
    shapes.push(box);
    if (e.matches('.pool')) { box.pool = true; continue; }
    const say = (name) => style.getPropertyValue(name).trim().split(/\s+/), [side, size = 1, at = 0.5] = say('--door');
    Object.assign(box, { high: (parseFloat(say('--high')[0]) || 0) * u, glow: parseFloat(say('--glow')[0]) || 0, href: e.getAttribute('href'), title: e.matches('.title'), middle: (parseFloat(say('--middle')[0]) || 0) * u });
    if (NAMES[side]) box.door = { side: NAMES[side], size: size * u, at: +at };
    blocks.push(box);
  }
  const columns = look.gridTemplateColumns.split(' ').length, left = (from.width - columns * u) / 2, water = rgb(look.getPropertyValue('--pool').replace(/#(..)(..)(..)/, (_, ...c) => c.slice(0, 3).map((h) => parseInt(h, 16)).join())) || paper;
  const { words, dots } = readWords(page, place, blocks);
  return { page, u, columns, left, w: from.width, h: from.height, paper, water, light: page.matches('.light'), shapes, blocks, words, dots, rules: readRules(page, place) };
}

/** Each line of text, as the browser has set it: its letters, where it starts, its baseline. */
function readWords(page, place, blocks) {
  const out = [], pen = document.createElement('canvas').getContext('2d'), range = document.createRange(), all = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
  while (all.nextNode()) {
    const node = all.currentNode, e = node.parentElement, style = getComputedStyle(e);
    if (!node.data.trim() || style.visibility === 'hidden') continue;
    const face = `${style.fontStyle} ${style.fontWeight} `, size = parseFloat(style.fontSize), word = { font: `${face}${style.fontSize} ${style.fontFamily}`, face, family: style.fontFamily, spacing: style.letterSpacing === 'normal' ? '0px' : style.letterSpacing, colour: style.color, size, block: blocks.find((b) => b.e.contains(e)) || null };
    let line = null;
    for (let i = 0; i < node.length; i++) {
      range.setStart(node, i); range.setEnd(node, i + 1);
      const r = range.getClientRects()[0];
      if (!r || !r.width) continue;
      const at = place(r);
      if (!line || Math.abs(at.y - line.y) > 2) out.push((line = { ...word, text: '', x: at.x, y: at.y, h: at.h, marks: [] }));
      line.text += node.data[i] === '\n' ? ' ' : node.data[i];
      line.marks.push(at.x);
      line.w = at.x + at.w - line.x;
    }
  }
  // A browser puts baselines and edges on whole numbers: of points, or of the screen's own dots. The heights of the lines tell which.
  const letters = (w, dots) => { pen.font = `${w.face}${w.size * dots}px ${w.family}`; const m = pen.measureText('x'), up = Math.round(m.fontBoundingBoxAscent); return [up / dots, (up + Math.round(m.fontBoundingBoxDescent)) / dots]; };
  const dots = out.every((w) => Math.abs(w.h - letters(w, 1)[1]) < 0.02) ? 1 : devicePixelRatio || 1;
  for (const w of out) w.base = Math.round(w.y * dots) / dots + letters(w, dots)[0];
  return { words: out, dots };
}
/** The thin lines under links. */
const readRules = (page, place) => [...page.querySelectorAll('.lead a')].flatMap((e) => {
  const style = getComputedStyle(e), thick = parseFloat(style.borderBottomWidth);
  return thick ? [...e.getClientRects()].map((r) => { const b = place(r); return { x: b.x, y: b.y + b.h - thick, w: b.w, h: thick, colour: style.borderBottomColor }; }) : [];
});

/** A line that is not on the page: how wide it is, and where each letter goes for a canvas that does not know letter spacing (Safari's, for long). */
export function measure(pen, word) {
  const known = 'letterSpacing' in pen, gap = known ? 0 : parseFloat(word.spacing), wide = (text) => pen.measureText(text).width; pen.font = word.font; if (known) pen.letterSpacing = word.spacing;
  word.w = wide(word.text) + word.text.length * gap; if (!known) word.marks = [...word.text].map((letter, i) => word.x + wide(word.text.slice(0, i + 1)) - wide(letter) + i * gap); // (measured with the letter: a pair keeps its kerning)
}

/** Draws one line of text at a scale; letter by letter where a canvas does not know letter spacing. */
export function write(pen, word, colour = word.colour) {
  pen.font = word.font; pen.fillStyle = colour; pen.textBaseline = 'alphabetic'; pen.fontKerning = 'normal';
  pen.textRendering = 'geometricPrecision'; // (Then a canvas sets the letters where the page does: not one pixel differs.)
  if ('letterSpacing' in pen) { pen.letterSpacing = word.spacing; pen.fillText(word.text, word.x, word.base); } else [...word.text].forEach((letter, i) => pen.fillText(letter, word.marks[i], word.base));
}

/** The page as it is seen flat, in one picture: the very pixels the browser shows. */
export function flatPicture(plan, dpr) {
  const canvas = document.createElement('canvas'), pen = canvas.getContext('2d'), css = (c) => `rgb(${c.map((v) => Math.round(v * 255))})`;
  canvas.width = Math.round(plan.w * dpr); canvas.height = Math.round(plan.h * dpr);
  const at = (v) => (Math.round(v * plan.dots) / plan.dots) * dpr, fill = ({ x, y, w, h }, colour) => { pen.fillStyle = colour; pen.fillRect(at(x), at(y), at(x + w) - at(x), at(y + h) - at(y)); };
  fill(plan.w ? { x: 0, y: 0, w: plan.w, h: plan.h } : {}, css(plan.paper));
  for (const s of plan.shapes) if (!s.bare) fill(s, css(s.colour));
  for (const r of plan.rules) fill(r, r.colour);
  pen.setTransform(dpr, 0, 0, dpr, 0, 0);
  for (const w of plan.words) write(pen, w);
  return canvas;
}
