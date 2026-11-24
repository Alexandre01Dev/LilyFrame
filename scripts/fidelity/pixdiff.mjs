// Compare two pictures (PNG or BMP) pixel by pixel: node pixdiff.mjs <a> <b> [compare.png]
// Prints JSON: size, identical %, within 8 and 32 (max channel difference), mean difference; writes a side-by-side
// picture (a | b | difference x4) when asked.
import fs from 'node:fs';
import zlib from 'node:zlib';

export function read(file) {
  const b = fs.readFileSync(file);
  if (b[0] === 0x89 && b[1] === 0x50) return png(b);
  if (b[0] === 0x42 && b[1] === 0x4d) return bmp(b);
  throw new Error('unknown picture ' + file);
}
function png(b) {
  let p = 8, w, h, depth, type, idat = [];
  while (p < b.length) {
    const len = b.readUInt32BE(p), t = b.toString('ascii', p + 4, p + 8), d = b.subarray(p + 8, p + 8 + len);
    if (t === 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); depth = d[8]; type = d[9]; }
    else if (t === 'IDAT') idat.push(d);
    else if (t === 'IEND') break;
    p += 12 + len;
  }
  if (depth !== 8 || (type !== 2 && type !== 6)) throw new Error(`png type ${type}/${depth}`);
  const bpp = type === 6 ? 4 : 3, raw = zlib.inflateSync(Buffer.concat(idat)), stride = w * bpp;
  const out = Buffer.alloc(w * h * 4), prev = Buffer.alloc(stride), cur = Buffer.alloc(stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)];
    raw.copy(cur, 0, y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? cur[x - bpp] : 0, up = prev[x], c = x >= bpp ? prev[x - bpp] : 0;
      let v = cur[x];
      if (f === 1) v += a; else if (f === 2) v += up; else if (f === 3) v += (a + up) >> 1;
      else if (f === 4) { const pp = a + up - c, pa = Math.abs(pp - a), pb = Math.abs(pp - up), pc = Math.abs(pp - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? up : c; }
      cur[x] = v & 255;
    }
    for (let x = 0; x < w; x++) { out[(y * w + x) * 4] = cur[x * bpp]; out[(y * w + x) * 4 + 1] = cur[x * bpp + 1]; out[(y * w + x) * 4 + 2] = cur[x * bpp + 2]; out[(y * w + x) * 4 + 3] = 255; }
    cur.copy(prev);
  }
  return { w, h, px: out };
}
function bmp(b) {
  const off = b.readUInt32LE(10), w = b.readInt32LE(18), hh = b.readInt32LE(22), bits = b.readUInt16LE(28);
  const h = Math.abs(hh), bpp = bits / 8, stride = Math.ceil(w * bpp / 4) * 4, out = Buffer.alloc(w * h * 4);
  for (let y = 0; y < h; y++) {
    const row = off + (hh > 0 ? h - 1 - y : y) * stride;
    for (let x = 0; x < w; x++) { const s = row + x * bpp, d = (y * w + x) * 4; out[d] = b[s + 2]; out[d + 1] = b[s + 1]; out[d + 2] = b[s]; out[d + 3] = 255; }
  }
  return { w, h, px: out };
}
export function writePng(file, w, h, px) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 4 + 1)] = 0; px.copy(raw, y * (w * 4 + 1) + 1, y * w * 4, (y + 1) * w * 4); }
  const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(zlib.crc32 ? zlib.crc32(td) : crc(td)); return Buffer.concat([l, td, c]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 6;
  fs.writeFileSync(file, Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 6 })), chunk('IEND', Buffer.alloc(0))]));
}
function crc(buf) { let c, t = []; for (let n = 0; n < 256; n++) { c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } c = 0xffffffff; for (const x of buf) c = t[(c ^ x) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; }

export function compare(A, B) {
  const w = Math.min(A.w, B.w), h = Math.min(A.h, B.h);
  let same = 0, w8 = 0, w32 = 0, sum = 0;
  const diff = Buffer.alloc(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = (y * A.w + x) * 4, j = (y * B.w + x) * 4;
    const d = Math.max(Math.abs(A.px[i] - B.px[j]), Math.abs(A.px[i + 1] - B.px[j + 1]), Math.abs(A.px[i + 2] - B.px[j + 2]));
    same += d === 0; w8 += d <= 8; w32 += d <= 32; sum += d;
    const k = (y * w + x) * 4, v = Math.min(255, d * 4);
    diff[k] = 255; diff[k + 1] = 255 - v; diff[k + 2] = 255 - v; diff[k + 3] = 255;
  }
  const n = w * h;
  return { w, h, sizeA: `${A.w}x${A.h}`, sizeB: `${B.w}x${B.h}`, identical: +(100 * same / n).toFixed(2), within8: +(100 * w8 / n).toFixed(2), within32: +(100 * w32 / n).toFixed(2), mean: +(sum / n).toFixed(2), diff };
}
if (process.argv[1] && process.argv[1].endsWith('pixdiff.mjs')) {
  const [a, b, out] = process.argv.slice(2);
  const A = read(a), B = read(b), r = compare(A, B);
  if (out) {
    const W = r.w * 3, px = Buffer.alloc(W * r.h * 4);
    for (let y = 0; y < r.h; y++) { A.px.copy(px, (y * W) * 4, y * A.w * 4, (y * A.w + r.w) * 4); B.px.copy(px, (y * W + r.w) * 4, y * B.w * 4, (y * B.w + r.w) * 4); r.diff.copy(px, (y * W + 2 * r.w) * 4, y * r.w * 4, (y + 1) * r.w * 4); }
    writePng(out, W, r.h, px);
  }
  delete r.diff;
  console.log(JSON.stringify(r));
}
