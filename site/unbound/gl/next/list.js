// The engine's list, out of the module's memory into one buffer that can be sent to another thread, and read there.
// The buffer: a pair of words for each part (where it starts, in words, and how many it has), the parts, then the pixels.

const PARTS = [['items', 16], ['clips', 4], ['rounds', 8], ['matrices', 6], ['shapes', 33], ['filters', 1], ['dropped', 1], ['owners', 1], ['offsets', 1], ['uploads', 7]];
const HEAD = 2 * PARTS.length, OFFSETS = 8, UPLOADS = 9, PICTURE = 2;

/** A buffer of the parts but the last, and of the textures: each its five numbers (its own, its kind, its first row, its size) and its pixels. */
function lay(parts, textures) {
  const uploads = new Uint32Array(7 * textures.length), all = [...parts, uploads], start = 4 * all.reduce((n, part) => n + part.length, HEAD);
  let at = start;
  textures.forEach(([five, pixels], i) => { uploads.set([...five, at, pixels.length], 7 * i); at += pixels.length + 3 & ~3; });
  const out = new Uint32Array(at / 4), bytes = new Uint8Array(out.buffer);
  at = HEAD;
  all.forEach((part, k) => {
    out.set([at, part.length / PARTS[k][1]], 2 * k);
    out.set(part, at);
    at += part.length;
  });
  textures.forEach(([, pixels], i) => bytes.set(pixels, uploads[7 * i + 5]));
  return out.buffer;
}
const textures = (uploads, pixels) => Array.from({ length: uploads.length / 7 }, (_, i) => [uploads.slice(7 * i, 7 * i + 5), pixels(uploads[7 * i + 5], uploads[7 * i + 6])]);

/** Copies what `frame` left at `table` (module/src/page.rs, `lay_table`) in `memory`. */
export function pack(memory, table) {
  const head = new Uint32Array(memory, table, HEAD - 2), part = (from, length) => length ? new Uint32Array(memory, from, length) : [];
  const parts = PARTS.slice(0, OFFSETS).map(([, size], k) => part(head[2 * k], head[2 * k + 1] * size)), [filters, pictures] = head.subarray(2 * OFFSETS), rest = table + 4 * head.length;
  return lay([...parts, part(rest, filters)], textures(part(rest + 4 * filters, 7 * pictures), (at, length) => new Uint8Array(memory, length && at, length)));
}

/** A list, with the textures of the one before it that was not sent: what it dropped, and what it drew that is neither dropped nor drawn again. */
export function join(before, list) {
  const a = unpack(before), b = unpack(list), fresh = textures(b.uploads, b.pixels), gone = new Set([...b.dropped, ...fresh.filter(([[, kind]]) => kind === PICTURE).map(([[id]]) => id)]);
  const parts = PARTS.slice(0, UPLOADS).map(([name]) => name === 'dropped' ? [...a.dropped, ...b.dropped] : b[name]);
  return lay(parts, [...textures(a.uploads, a.pixels).filter(([[id]]) => !gone.has(id)), ...fresh]);
}

/** The parts of a buffer of `pack`, each as whole numbers, and as decimal ones under `.floats`. */
export function unpack(buffer) {
  const head = new Uint32Array(buffer, 0, HEAD), list = { floats: {}, pixels: (at, length) => new Uint8Array(buffer, at, length) };
  PARTS.forEach(([name, size], k) => {
    list[name] = new Uint32Array(buffer, 4 * head[2 * k], head[2 * k + 1] * size);
    list.floats[name] = new Float32Array(buffer, 4 * head[2 * k], head[2 * k + 1] * size);
  });
  return list;
}

/** Whether two buffers of `pack` say the same thing: nothing has to be drawn again. */
export function same(a, b) {
  if (!a || a.byteLength !== b.byteLength) return false;
  const x = new Uint32Array(a), y = new Uint32Array(b);
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return false;
  return true;
}
