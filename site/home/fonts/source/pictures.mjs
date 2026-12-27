// Pictures compared by numbers: PPM and PNG read, resized (Lanczos), PSNR and SSIM. Nothing but node.
import { readFileSync, writeFileSync } from 'node:fs'
import { inflateSync, deflateSync, crc32 } from 'node:zlib'
/** { w, h, d }: d holds red, green, blue, one byte each. */
export function read(path) {
  const b = readFileSync(path); if (b[0] === 80) { const m = /^P6\s+(\d+)\s+(\d+)\s+255\s/.exec(b.subarray(0, 40).toString('latin1')); return { w: +m[1], h: +m[2], d: new Uint8Array(b.subarray(m[0].length)) } }
  let at = 8, w, h, n, deep; const parts = []; while (at < b.length) { const size = b.readUInt32BE(at), tag = b.toString('latin1', at + 4, at + 8), v = b.subarray(at + 8, at + 8 + size); if (tag === 'IHDR') { w = v.readUInt32BE(0); h = v.readUInt32BE(4); deep = v[8] / 8; n = { 0: 1, 2: 3, 6: 4 }[v[9]] * deep; if (v[12] || !n) throw Error('PNG kind') } if (tag === 'IDAT') parts.push(v); at += 12 + size }
  const raw = inflateSync(Buffer.concat(parts)), line = w * n, o = new Uint8Array(line * h), d = new Uint8Array(w * h * 3)
  for (let y = 0; y < h; y++) { const f = raw[y * (line + 1)]; for (let i = 0; i < line; i++) { const v = raw[y * (line + 1) + 1 + i], a = i >= n ? o[y * line + i - n] : 0, u = y ? o[(y - 1) * line + i] : 0, c = y && i >= n ? o[(y - 1) * line + i - n] : 0; let p = 0; if (f === 1) p = a; else if (f === 2) p = u; else if (f === 3) p = a + u >> 1; else if (f === 4) { const q = a + u - c, x = Math.abs(q - a), k = Math.abs(q - u), z = Math.abs(q - c); p = x <= k && x <= z ? a : k <= z ? u : c } o[y * line + i] = v + p } }
  for (let i = 0, one = n === deep; i < w * h; i++) for (let k = 0; k < 3; k++) d[3 * i + k] = o[i * n + (one ? 0 : k * deep)]; return { w, h, d }
}
export function write(path, { w, h, d }) {
  if (path.endsWith('.ppm')) return writeFileSync(path, Buffer.concat([Buffer.from(`P6\n${w} ${h}\n255\n`), d])); const raw = Buffer.alloc((w * 3 + 1) * h); for (let y = 0; y < h; y++) Buffer.from(d.buffer, d.byteOffset + y * w * 3, w * 3).copy(raw, y * (w * 3 + 1) + 1)
  const part = (tag, v) => { const b = Buffer.alloc(12 + v.length); b.writeUInt32BE(v.length); b.write(tag, 4, 'latin1'); v.copy(b, 8); b.writeUInt32BE(crc32(b.subarray(4, 8 + v.length)), 8 + v.length); return b }, head = Buffer.alloc(13); head.writeUInt32BE(w); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2
  writeFileSync(path, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', deflateSync(raw)), part('IEND', Buffer.alloc(0))]))
}
export function resize({ w, h, d }, W, H) {
  if (w === W && h === H) return { w, h, d }; const sinc = x => x ? Math.sin(Math.PI * x) / (Math.PI * x) : 1
  const kernel = (n, N) => Array.from({ length: N }, (_, i) => { const k = Math.max(1, n / N), c = (i + .5) * n / N - .5, l = []; let s = 0; for (let j = Math.ceil(c - 3 * k); j <= c + 3 * k; j++) { const x = (j - c) / k, v = sinc(x) * sinc(x / 3); l.push([Math.min(n - 1, Math.max(0, j)), v]); s += v } return l.map(([j, v]) => [j, v / s]) })
  const mid = new Float32Array(W * h * 3), out = new Uint8Array(W * H * 3); kernel(w, W).forEach((l, x) => { for (let y = 0; y < h; y++) for (let k = 0; k < 3; k++) { let v = 0; for (const [j, f] of l) v += d[(y * w + j) * 3 + k] * f; mid[(y * W + x) * 3 + k] = v } })
  kernel(h, H).forEach((l, y) => { for (let i = 0; i < W * 3; i++) { let v = 0; for (const [j, f] of l) v += mid[j * W * 3 + i] * f; out[y * W * 3 + i] = Math.min(255, Math.max(0, Math.round(v))) } }); return { w: W, h: H, d: out }
}
export const crop = ({ w, d }, x, y, W, H) => { const o = new Uint8Array(W * H * 3); for (let j = 0; j < H; j++) o.set(d.subarray(((y + j) * w + x) * 3, ((y + j) * w + x + W) * 3), j * W * 3); return { w: W, h: H, d: o } }
const luma = ({ d }) => { const o = new Float64Array(d.length / 3); for (let i = 0; i < o.length; i++) o[i] = .299 * d[3 * i] + .587 * d[3 * i + 1] + .114 * d[3 * i + 2]; return o }
/** psnr on the three colours; ssim on the lightness, window of 11 dots; `most`: the largest difference; `low`: the worst 1 % of the windows. */
export function compare(a, b) {
  if (a.w !== b.w || a.h !== b.h) throw Error(`sizes: ${a.w}x${a.h}, ${b.w}x${b.h}`); let e = 0, most = 0, dots = 0; for (let i = 0; i < a.d.length; i += 3) { let m = 0; for (let k = 0; k < 3; k++) { const v = Math.abs(a.d[i + k] - b.d[i + k]); e += v * v; m = Math.max(m, v) } if (m) dots++; most = Math.max(most, m) }
  const psnr = e ? 10 * Math.log10(65025 / (e / a.d.length)) : Infinity; if (!e) return { psnr, ssim: 1, low: 1, most, dots }; const { w, h } = a, G = Array.from({ length: 11 }, (_, i) => Math.exp(-((i - 5) ** 2) / 4.5)), s = G.reduce((x, y) => x + y)
  const blur = f => { const t = new Float64Array(w * h), o = new Float64Array(w * h); for (let y = 0; y < h; y++) for (let x = 5; x < w - 5; x++) { let v = 0; for (let i = 0; i < 11; i++) v += G[i] * f(y * w + x + i - 5); t[y * w + x] = v / s } for (let y = 5; y < h - 5; y++) for (let x = 5; x < w - 5; x++) { let v = 0; for (let i = 0; i < 11; i++) v += G[i] * t[(y + i - 5) * w + x]; o[y * w + x] = v / s } return o }
  const A = luma(a), B = luma(b), ma = blur(i => A[i]), mb = blur(i => B[i]), aa = blur(i => A[i] * A[i]), bb = blur(i => B[i] * B[i]), ab = blur(i => A[i] * B[i]), all = []
  for (let y = 5; y < h - 5; y++) for (let x = 5; x < w - 5; x++) { const i = y * w + x, p = ma[i], q = mb[i]; all.push((2 * p * q + 6.5025) * (2 * (ab[i] - p * q) + 58.5225) / ((p * p + q * q + 6.5025) * (aa[i] - p * p + bb[i] - q * q + 58.5225))) }
  const mean = all.reduce((x, y) => x + y, 0) / all.length; all.sort((x, y) => x - y); return { psnr, ssim: mean, low: all[Math.floor(all.length / 100)], most, dots }
}
