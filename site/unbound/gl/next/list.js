// The engine's list, out of the module's memory into one buffer that can be sent to another thread, and read there.
// The buffer: a pair of words for each part (where it starts, in words, and how many it has), the parts, then the pixels.

const PARTS = [['items', 16], ['clips', 4], ['rounds', 8], ['matrices', 6], ['shapes', 33], ['filters', 1], ['dropped', 1], ['owners', 1], ['offsets', 1], ['uploads', 7]];
const HEAD = 2 * PARTS.length, OFFSETS = 8, UPLOADS = 9;

/** Copies what `frame` left at `table` (module/src/page.rs, `lay_table`) in `memory`. */
export function pack(memory, table) {
  const head = new Uint32Array(memory, table, HEAD - 2), places = [];
  for (let k = 0; k < OFFSETS; k++) places.push([head[2 * k], head[2 * k + 1]]);
  const filters = head[2 * OFFSETS], pictures = head[2 * OFFSETS + 1], rest = table + 4 * head.length;
  places.push([rest, filters], [rest + 4 * filters, pictures]);
  const uploads = new Uint32Array(memory, places[UPLOADS][0], 7 * pictures);
  let words = HEAD, bytes = 0;
  PARTS.forEach(([, size], k) => { words += places[k][1] * size; });
  for (let i = 6; i < uploads.length; i += 7) bytes += uploads[i] + 3 & ~3;
  const out = new Uint32Array(words + bytes / 4), pixels = new Uint8Array(out.buffer);
  let at = HEAD;
  PARTS.forEach(([, size], k) => {
    const [from, count] = places[k];
    out.set([at, count], 2 * k);
    if (count) out.set(new Uint32Array(memory, from, count * size), at);
    at += count * size;
  });
  for (let i = out[2 * UPLOADS], n = 0; n < pictures; n++, i += 7) {
    pixels.set(new Uint8Array(memory, out[i + 5], out[i + 6]), 4 * at);
    out[i + 5] = 4 * at;
    at += out[i + 6] + 3 >> 2;
  }
  return out.buffer;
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
