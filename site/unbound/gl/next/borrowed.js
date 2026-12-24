// The letters no font here has (an arrow, a key's sign, Japanese): traced from what the visitor's own browser draws, in a small font made
// when a page opens. They have their own room and the text's colour then. Emoji are given their room only: pictures.js draws them.
import { glyph, SYSTEM, EMOJI } from './pictures.js';

/** The font's units in an em, a system font's ascent and descent in them, and the pixels an em is drawn in to be traced. */
const EM = 2048, ASCENT = 1980, DESCENT = 432, DRAWN = 128;
/** What the three given fonts have, what is never drawn, and what means something in a font of the page's own alone. */
const KNOWN = /[\0-ÿıŒœʼˆ˚˜\u0300-\u036f\u2000-\u200f–—‘-„•…\u2028-\u202f′″‹›⁄\u2060-\u206f€™↑↓−\ud800-\uf8ff\ufe00-\ufe0f\ufeff]/u;
/** What a page's program may add without its being written in the page. */
export const SIGNS = '←→↔⌘⌥⇧⌃⌫⏎⎋✓✕';

/** The files of fonts to give the engine for these texts (markup, sheets, scripts), for so many letters at most. */
export function borrowed(text, most = 1500) {
  const escaped = [...text.matchAll(/(?:\\u\{?|&#x|\\)([\da-f]{4,6})|&#(\d{3,7});/gi)].map(([, hex, number]) => hex ? parseInt(hex, 16) : +number);
  const written = new Set([...text.match(/[^\0-ÿ]/gu) || [], ...escaped.filter(code => code < 0x110000).map(code => String.fromCodePoint(code))]);
  const letters = [...written].filter(letter => !KNOWN.test(letter)).slice(0, most);
  const coloured = new Set([...text.matchAll(/(.)\ufe0f/gu)].map(([, letter]) => letter)), picture = letter => coloured.has(letter) || /\p{Emoji_Presentation}/u.test(letter);
  const plain = letters.filter(letter => !picture(letter)), bold = plain.length < 200 ? plain : [];
  return [
    ['/Library/Fonts/Borrowed.ttf', 'Arial Unicode MS', plain.map(letter => traced(letter, 400))],
    ['/Library/Fonts/Borrowed Bold.ttf', 'Arial Unicode MS Bold', bold.map(letter => traced(letter, 700))],
    ['/System/Library/Fonts/Apple Color Emoji.ttc', 'Apple Color Emoji', letters.filter(picture).map(letter => ({ code: letter.codePointAt(0), room: room(letter, EMOJI), lines: [] }))],
  ].filter(([, , glyphs]) => glyphs.length).map(([path, name, glyphs]) => [path, font(name, glyphs)]);
}

/** A letter's advance as it is at a text's size: a system's font has others when it is large. */
const room = (letter, family, weight) => Math.round(glyph(letter, 16, family, weight).measures[4] / 16 * EM);

function traced(letter, weight) {
  const { pixels, measures: [width, height, left, top] } = glyph(letter, DRAWN, SYSTEM, weight), ink = new Uint8Array(width * height), units = EM / DRAWN;
  for (let i = 0; i < ink.length; i++) ink[i] = pixels[4 * i + 3];
  const lines = outlines(ink, width).map(thinned).filter(line => line.length > 2);
  return { code: letter.codePointAt(0), room: room(letter, SYSTEM, weight), lines: lines.map(line => line.map(([x, y]) => [Math.round((left + x) * units), Math.round((top - y) * units)])) };
}

// ---- Its outline ----
/** Between four pixels, which of the sides (left 0, top 1, right 2, bottom 3) the outline comes in by and goes out by, ink on its left; by
 *  which of the four have ink: 1 the top left, 2 the top right, 4 the bottom right, 8 the bottom left. */
const WAYS = [[], [0, 1], [1, 2], [0, 2], [2, 3], [0, 1, 2, 3], [1, 3], [0, 3], [3, 0], [3, 1], [1, 2, 3, 0], [3, 2], [2, 0], [2, 1], [1, 0], []];

/** The closed lines at half ink, as points in pixels. */
function outlines(ink, width) {
  const next = new Map(), side = [1, 0, 3, 2 * width];        // (a side's number: twice its first pixel's, and 1 when it goes down)
  for (let at = 0; at < ink.length - width; at++) {
    const ways = WAYS[(ink[at] > 127) | (ink[at + 1] > 127) << 1 | (ink[at + width + 1] > 127) << 2 | (ink[at + width] > 127) << 3];
    for (let i = 0; i < ways.length; i += 2) next.set(2 * at + side[ways[i]], 2 * at + side[ways[i + 1]]);
  }
  const point = number => {
    const at = number >> 1, down = number & 1, part = (127.5 - ink[at]) / (ink[at + (down ? width : 1)] - ink[at]);
    return [at % width + .5 + (down ? 0 : part), (at / width | 0) + .5 + (down ? part : 0)];
  };
  const lines = [];
  while (next.size) {
    const line = [];
    for (let at = next.keys().next().value, to; (to = next.get(at)) !== undefined; at = to) { next.delete(at); line.push(point(at)); }
    lines.push(line);
  }
  return lines;
}
/** Without the points that are on the way between the one kept before and the next, to a twentieth of a pixel. */
function thinned(line) {
  const kept = [line[0]];
  for (let i = 1; i < line.length; i++) {
    const [ax, ay] = kept.at(-1), [x, y] = line[i], [bx, by] = line[(i + 1) % line.length], long = Math.hypot(bx - ax, by - ay);
    if (long > 8 || Math.abs((bx - ax) * (y - ay) - (by - ay) * (x - ax)) > long / 20) kept.push(line[i]);
  }
  return kept;
}

// ---- A TrueType file ----
const words = numbers => numbers.flatMap(n => [n >> 8 & 255, n & 255]), longs = numbers => numbers.flatMap(n => [n >>> 24, n >> 16 & 255, n >> 8 & 255, n & 255]);

/** A glyph of straight lines. */
function shape({ lines }) {
  if (!lines.length) return [];
  const points = lines.flat(), [xs, ys] = [0, 1].map(axis => points.map(p => p[axis])), steps = all => words(all.map((n, i) => n - (i ? all[i - 1] : 0)));
  let last = -1;
  const ends = lines.map(line => last += line.length);
  return [...words([lines.length, Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys), ...ends, 0]), ...points.map(() => 1), ...steps(xs), ...steps(ys)];
}

function font(name, glyphs) {
  glyphs.sort((a, b) => a.code - b.code);
  const shapes = [[], ...glyphs.map(shape)], starts = [0], letters = [...name].map(c => c.charCodeAt(0));
  for (const shape of shapes) starts.push(starts.at(-1) + shape.length);
  const tables = Object.entries({
    cmap: [...words([0, 1, 3, 10]), ...longs([12]), ...words([12, 0]), ...longs([16 + 12 * glyphs.length, 0, glyphs.length, ...glyphs.flatMap(({ code }, i) => [code, code, i + 1])])],
    glyf: shapes.flat(),
    head: words([1, 0, 1, 0, 0, 0, 0x5f0f, 0x3cf5, 0, EM, 0, 0, 0, 0, 0, 0, 0, 0, 0, -DESCENT, EM, ASCENT, 0, 8, 2, 1, 0]),
    hhea: words([1, 0, ASCENT, -DESCENT, 0, EM, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, shapes.length]),
    hmtx: words([EM / 2, 0, ...glyphs.flatMap(({ room }) => [room, 0])]),
    loca: longs(starts),
    name: words([0, 1, 18, 3, 1, 0x409, 4, 2 * letters.length, 0, ...letters]),
  });
  let at = 12 + 16 * tables.length;
  const list = tables.flatMap(([tag, bytes]) => { const entry = [...[...tag].map(c => c.charCodeAt(0)), ...longs([0, at, bytes.length])]; at += bytes.length; return entry; });
  return Uint8Array.from([...longs([0x10000]), ...words([tables.length, 0, 0, 0]), ...list, ...tables.flatMap(([, bytes]) => bytes)]);
}
