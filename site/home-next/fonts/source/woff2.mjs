// WOFF2, read and written with node alone (W3C, WOFF File Format 2.0). decode(woff2) gives the TTF; encode(ttf) gives the WOFF2, each
// of the glyf and hmtx tables in the form (transformed or plain) that makes the smaller file. The glyphs come back point for point.
import { brotliCompressSync, brotliDecompressSync, constants as Z } from 'node:zlib'

const TAGS = 'cmap head hhea hmtx maxp name OS/2 post cvt  fpgm glyf loca prep CFF  VORG EBDT EBLC gasp hdmx kern LTSH PCLT VDMX vhea vmtx BASE GDEF GPOS GSUB EBSC JSTF MATH CBDT CBLC COLR CPAL SVG  sbix acnt avar bdat bloc bsln cvar fdsc feat fmtx fvar gvar hsty just lcar mort morx opbd prop trak Zapf Silf Glat Gloc Feat Sill'.match(/.{4} ?/g).map(s => s.slice(0, 4))

/** Reads a buffer from one place on. */
class Reader {
  constructor(b, at = 0) { this.b = b; this.at = at }
  u8() { return this.b[this.at++] }
  u16() { const v = this.b.readUInt16BE(this.at); this.at += 2; return v }
  i16() { const v = this.b.readInt16BE(this.at); this.at += 2; return v }
  u32() { const v = this.b.readUInt32BE(this.at); this.at += 4; return v }
  take(n) { const v = this.b.subarray(this.at, this.at + n); this.at += n; return v }
  base128() { let v = 0; for (let i = 0; i < 5; i++) { const c = this.u8(); v = v * 128 + (c & 127); if (!(c & 128)) return v } throw Error('UIntBase128') }
  short255() { const c = this.u8(); return c === 253 ? this.u16() : c === 255 ? this.u8() + 253 : c === 254 ? this.u8() + 506 : c }
}
/** Writes bytes one after the other. */
class Writer {
  constructor() { this.l = [] }
  u8(v) { this.l.push(v & 255); return this }
  u16(v) { return this.u8(v >> 8).u8(v) }
  u32(v) { return this.u16(v >>> 16).u16(v) }
  put(b) { for (const v of b) this.l.push(v); return this }
  pad(n = 4) { while (this.l.length % n) this.l.push(0); return this }
  base128(v) { const o = [v & 127]; while (v = Math.floor(v / 128)) o.unshift(v & 127 | 128); return this.put(o) }
  short255(v) { return v < 253 ? this.u8(v) : v < 506 ? this.u8(255).u8(v - 253) : v < 762 ? this.u8(254).u8(v - 506) : this.u8(253).u16(v) }
  get size() { return this.l.length }
  done() { return Buffer.from(this.l) }
}

// ---- the plain font: tables by tag
export function tables(ttf) { const r = new Reader(ttf, 4), n = r.u16(), out = new Map(); r.at = 12; for (let i = 0; i < n; i++) { const tag = r.take(4).toString('latin1'); r.u32(); const at = r.u32(), size = r.u32(); out.set(tag, ttf.subarray(at, at + size)) } return { flavor: ttf.readUInt32BE(0), tables: out } }
const sum = b => { let s = 0; for (let i = 0; i < b.length; i += 4) s = (s + ((b[i] << 24 | (b[i + 1] ?? 0) << 16 | (b[i + 2] ?? 0) << 8 | (b[i + 3] ?? 0)) >>> 0)) >>> 0; return s }
export function sfnt(flavor, map) {
  const list = [...map].sort((a, b) => a[0] < b[0] ? -1 : 1), n = list.length, k = Math.floor(Math.log2(n)), head = Buffer.from(map.get('head')); head.writeUInt32BE(0, 8)
  const w = new Writer().u32(flavor).u16(n).u16(16 << k).u16(k).u16(16 * n - (16 << k)); let at = 12 + 16 * n; const parts = []
  for (let [tag, b] of list) { if (tag === 'head') b = head; w.put(Buffer.from(tag, 'latin1')).u32(sum(b)).u32(at).u32(b.length); const p = Buffer.alloc(b.length + 3 & ~3); b.copy(p); parts.push(p); at += p.length }
  const all = Buffer.concat([w.done(), ...parts]); let o = 12 + 16 * n; for (const [i, [tag]] of list.entries()) { if (tag === 'head') all.writeUInt32BE((0xB1B0AFBA - sum(all)) >>> 0, o + 8); o += parts[i].length } return all
}

// ---- one glyph <-> its points
const MORE = 0x20, WORDS = 1, SCALE = 8, XY = 0x40, FOUR = 0x80, CODE = 0x100
/** The end of the parts of a composite glyph, and whether instructions follow. */
function parts(r) { let f, code = false; do { f = r.u16(); r.at += 2 + (f & WORDS ? 4 : 2) + (f & FOUR ? 8 : f & XY ? 4 : f & SCALE ? 2 : 0); code ||= !!(f & CODE) } while (f & MORE); return code }
export function glyph(b) {
  if (!b.length) return null; const r = new Reader(b), n = r.i16(), box = [r.i16(), r.i16(), r.i16(), r.i16()]
  if (n < 0) { const from = r.at, code = parts(r), body = b.subarray(from, r.at); return { n, box, body, code: code ? r.take(r.u16()) : null } }
  const ends = Array.from({ length: n }, () => r.u16()), code = r.take(r.u16()), count = n ? ends[n - 1] + 1 : 0, flags = []
  while (flags.length < count) { const f = r.u8(); flags.push(f); if (f & 8) for (let k = r.u8(); k--;) flags.push(f) }
  const read = (short, same) => { let v = 0; return flags.map(f => v += f & short ? (f & same ? r.u8() : -r.u8()) : f & same ? 0 : r.i16()) }, xs = read(2, 16), ys = read(4, 32)
  return { n, box, ends, code, over: !!(flags[0] & 64), on: flags.map(f => f & 1), xs, ys }
}
function pack({ n, box, ends, code, over, on, xs, ys, body }) {
  const w = new Writer().u16(n); for (const v of box) w.u16(v)
  if (n < 0) { w.put(body); if (code) w.u16(code.length).put(code); return w.pad().done() }
  for (const e of ends) w.u16(e); w.u16(code.length).put(code); const X = new Writer(), Y = new Writer(), F = []; let x = 0, y = 0
  const one = (o, d, short, same) => { if (!d) return same; const a = Math.abs(d); if (a < 256) { o.u8(a); return short | (d > 0 ? same : 0) } o.u16(d); return 0 }
  for (let i = 0; i < xs.length; i++) { F.push(on[i] | (i || !over ? 0 : 64) | one(X, xs[i] - x, 2, 16) | one(Y, ys[i] - y, 4, 32)); x = xs[i]; y = ys[i] }
  for (let i = 0; i < F.length;) { let k = 1; while (k < 256 && F[i + k] === F[i]) k++; if (k > 1) w.u8(F[i] | 8).u8(k - 1); else w.u8(F[i]); i += k } return w.put(X.l).put(Y.l).pad().done()
}
const bounds = g => g.xs.length ? [Math.min(...g.xs), Math.min(...g.ys), Math.max(...g.xs), Math.max(...g.ys)] : [0, 0, 0, 0]

// ---- glyf and loca, as WOFF2 writes them: seven streams, one for each kind of number
const sign = (f, v) => f & 1 ? v : -v
function unglyf(b) {
  const r = new Reader(b, 2), option = r.u16(), count = r.u16(), long = r.u16(), size = Array.from({ length: 7 }, () => r.u32()); let at = r.at
  const [C, P, F, G, K, B, I] = size.map(s => { const o = new Reader(b, at); at += s; return o }), overs = option & 1 ? b.subarray(at) : null, map = B.take(4 * (count + 31 >> 5)), out = [], lefts = []
  for (let i = 0; i < count; i++) {
    const n = C.i16(), boxed = map[i >> 3] & 128 >> (i & 7), box = () => [B.i16(), B.i16(), B.i16(), B.i16()]; if (!n) { out.push(Buffer.alloc(0)); lefts.push(0); continue }
    if (n < 0) { const from = K.at, code = parts(K), body = K.b.subarray(from, K.at), g = { n, box: box(), body, code: code ? I.take(G.short255()) : null }; out.push(pack(g)); lefts.push(g.box[0]); continue }
    const g = { n, ends: [], on: [], xs: [], ys: [], over: !!(overs && overs[i >> 3] & 128 >> (i & 7)) }; let points = 0, x = 0, y = 0; for (let k = 0; k < n; k++) g.ends.push((points += P.short255()) - 1)
    for (let k = 0; k < points; k++) {
      const c = F.u8(), f = c & 127; let dx = 0, dy = 0; g.on.push(c >> 7 ? 0 : 1)
      if (f < 10) dy = sign(f, ((f & 14) << 7) + G.u8())
      else if (f < 20) dx = sign(f, ((f - 10 & 14) << 7) + G.u8())
      else if (f < 84) { const a = f - 20, v = G.u8(); dx = sign(f, 1 + (a & 48) + (v >> 4)); dy = sign(f >> 1, 1 + ((a & 12) << 2) + (v & 15)) }
      else if (f < 120) { const a = f - 84; dx = sign(f, 1 + (Math.floor(a / 12) << 8) + G.u8()); dy = sign(f >> 1, 1 + (a % 12 >> 2 << 8) + G.u8()) }
      else if (f < 124) { const a = G.u8(), v = G.u8(); dx = sign(f, (a << 4) + (v >> 4)); dy = sign(f >> 1, ((v & 15) << 8) + G.u8()) }
      else { dx = sign(f, G.u16()); dy = sign(f >> 1, G.u16()) }
      g.xs.push(x += dx); g.ys.push(y += dy)
    }
    g.code = I.take(G.short255()); g.box = boxed ? box() : bounds(g); out.push(pack(g)); lefts.push(g.box[0])
  }
  return { glyf: Buffer.concat(out), loca: loca(out, long), lefts }
}
function loca(list, long) { const w = new Writer(); let at = 0; for (const g of [...list, []]) { long ? w.u32(at) : w.u16(at / 2); at += g.length } return w.done() }
export function glyphs(map) { const g = map.get('glyf'), l = map.get('loca'), long = map.get('head').readInt16BE(50), n = map.get('maxp').readUInt16BE(4), at = i => long ? l.readUInt32BE(4 * i) : 2 * l.readUInt16BE(2 * i); return Array.from({ length: n }, (_, i) => glyph(g.subarray(at(i), at(i + 1)))) }
function toglyf(map) {
  const list = glyphs(map), n = list.length, [C, P, F, G, K, B, I] = Array.from({ length: 7 }, () => new Writer()), bits = Buffer.alloc(4 * (n + 31 >> 5)), overs = Buffer.alloc(n + 7 >> 3); let over = false
  for (const [i, g] of list.entries()) {
    if (!g || !g.n) { C.u16(0); continue } C.u16(g.n); const box = () => { bits[i >> 3] |= 128 >> (i & 7); for (const v of g.box) B.u16(v) }
    if (g.n < 0) { K.put(g.body); if (g.code) { G.short255(g.code.length); I.put(g.code) } box(); continue }
    let from = -1; for (const e of g.ends) { P.short255(e - from); from = e } if (g.over) { over = true; overs[i >> 3] |= 128 >> (i & 7) }
    let x = 0, y = 0; for (let k = 0; k < g.xs.length; k++) {
      const dx = g.xs[k] - x, dy = g.ys[k] - y, a = Math.abs(dx), b = Math.abs(dy), off = g.on[k] ? 0 : 128, sx = dx < 0 ? 0 : 1, sy = dy < 0 ? 0 : 1, s = sx + 2 * sy; x = g.xs[k]; y = g.ys[k]
      if (!dx && b < 1280) { F.u8(off + ((b & 0xf00) >> 7) + sy); G.u8(b) }
      else if (!dy && a < 1280) { F.u8(off + 10 + ((a & 0xf00) >> 7) + sx); G.u8(a) }
      else if (a < 65 && b < 65) { F.u8(off + 20 + (a - 1 & 48) + ((b - 1 & 48) >> 2) + s); G.u8((a - 1 & 15) << 4 | b - 1 & 15) }
      else if (a < 769 && b < 769) { F.u8(off + 84 + 12 * ((a - 1 & 0x300) >> 8) + ((b - 1 & 0x300) >> 6) + s); G.u8(a - 1).u8(b - 1) }
      else if (a < 4096 && b < 4096) { F.u8(off + 120 + s); G.u8(a >> 4).u8((a & 15) << 4 | b >> 8).u8(b) }
      else { F.u8(off + 124 + s); G.u16(a).u16(b) }
    }
    G.short255(g.code.length); I.put(g.code); if (String(g.box) !== String(bounds(g))) box()
  }
  const w = new Writer().u16(0).u16(over ? 1 : 0).u16(n).u16(map.get('head').readInt16BE(50)), box = Buffer.concat([bits, B.done()]), all = [C, P, F, G, K].map(o => o.done()).concat([box, I.done()]); for (const b of all) w.u32(b.length)
  return Buffer.concat([w.done(), ...all, over ? overs : Buffer.alloc(0)])
}

// ---- hmtx: the left bearings that equal the left edge of the glyph need not be written
function unhmtx(b, wides, count, lefts) { const r = new Reader(b), f = r.u8(), W = Array.from({ length: wides }, () => r.u16()), A = W.map((_, i) => f & 1 ? lefts[i] : r.i16()), w = new Writer(); W.forEach((v, i) => w.u16(v).u16(A[i])); for (let i = wides; i < count; i++) w.u16(f & 2 ? lefts[i] : r.i16()); return w.done() }
function tohmtx(map) {
  const n = map.get('hhea').readUInt16BE(34), b = map.get('hmtx'), lefts = glyphs(map).map(g => g?.n ? g.box[0] : 0), one = lefts.slice(0, n).every((v, i) => b.readInt16BE(4 * i + 2) === v), two = lefts.slice(n).every((v, i) => b.readInt16BE(4 * n + 2 * i) === v); if (!one && !two) return null
  const w = new Writer().u8((one ? 1 : 0) | (two ? 2 : 0)); for (let i = 0; i < n; i++) w.put(b.subarray(4 * i, 4 * i + 2)); if (!one) for (let i = 0; i < n; i++) w.put(b.subarray(4 * i + 2, 4 * i + 4)); if (!two) w.put(b.subarray(4 * n)); return w.done()
}

// ---- the file
export function decode(file) {
  const r = new Reader(file); if (r.take(4).toString('latin1') !== 'wOF2') throw Error('not a WOFF2'); const flavor = r.u32(); r.u32(); const n = r.u16(); r.at = 20; const packed = r.u32(); r.at = 48; const list = []
  for (let i = 0; i < n; i++) { const f = r.u8(), tag = (f & 63) === 63 ? r.take(4).toString('latin1') : TAGS[f & 63], v = f >> 6, size = r.base128(), changed = /glyf|loca/.test(tag) ? v === 0 : v !== 0; list.push({ tag, changed, size, stored: changed ? r.base128() : size }) }
  const all = brotliDecompressSync(r.take(packed)), map = new Map(), raw = new Map(); let at = 0; for (const t of list) { raw.set(t.tag, all.subarray(at, at += t.stored)) } if (at !== all.length) throw Error('tables and data do not agree')
  let lefts = null; for (const t of list) if (!t.changed) map.set(t.tag, raw.get(t.tag)); else if (t.tag === 'glyf') { const g = unglyf(raw.get('glyf')); lefts = g.lefts; map.set('glyf', g.glyf); map.set('loca', g.loca) }
  for (const t of list) if (t.tag === 'hmtx' && t.changed) map.set('hmtx', unhmtx(raw.get('hmtx'), map.get('hhea').readUInt16BE(34), map.get('maxp').readUInt16BE(4), lefts ?? glyphs(map).map(g => g?.box[0] ?? 0)))
  return { ttf: sfnt(flavor, map), list: list.map(t => ({ ...t })) }
}
const press = b => [Z.BROTLI_MODE_FONT, Z.BROTLI_MODE_GENERIC].flatMap(mode => [18, 20, 22, 24].map(win => brotliCompressSync(b, { params: { [Z.BROTLI_PARAM_MODE]: mode, [Z.BROTLI_PARAM_QUALITY]: 11, [Z.BROTLI_PARAM_LGWIN]: win, [Z.BROTLI_PARAM_SIZE_HINT]: b.length } }))).reduce((a, c) => c.length < a.length ? c : a)
/** form: 'best' tries the four forms; 'plain' and 'changed' force one, to compare. Returns { file, form }. */
export function encode(ttf, form = 'best') {
  const { flavor, tables: map } = tables(ttf); map.set('head', Buffer.from(map.get('head'))); map.get('head').writeUInt16BE(map.get('head').readUInt16BE(16) | 1 << 11, 16) // bit 11: went through a transform without loss
  const G = map.has('glyf') ? toglyf(map) : null, H = map.has('glyf') ? tohmtx(map) : null, tries = []
  for (const g of form === 'plain' || !G ? [0] : form === 'changed' ? [1] : [1, 0]) for (const h of form === 'plain' || !H ? [0] : form === 'changed' ? [1] : [1, 0]) {
    const tags = [...map.keys()].filter(t => t !== 'loca').sort((a, b) => TAGS.indexOf(a) - TAGS.indexOf(b)).flatMap(t => t === 'glyf' ? ['glyf', 'loca'] : [t]), dir = new Writer(), body = []
    for (const t of tags) { const k = TAGS.indexOf(t), size = map.get(t).length, two = t === 'glyf' || t === 'loca', data = two && g ? (t === 'glyf' ? G : Buffer.alloc(0)) : t === 'hmtx' && h ? H : map.get(t), v = two ? (g ? 0 : 3) : t === 'hmtx' && h ? 1 : 0
      dir.u8((k < 0 ? 63 : k) | v << 6); if (k < 0) dir.put(Buffer.from(t, 'latin1')); dir.base128(size); if (two ? g : v) dir.base128(data.length); body.push(data) }
    const data = press(Buffer.concat(body)), size = 48 + dir.size + data.length, whole = 12 + 16 * tags.length + tags.reduce((a, t) => a + (map.get(t).length + 3 & ~3), 0)
    const head = new Writer().put(Buffer.from('wOF2')).u32(flavor).u32(size + 3 & ~3).u16(tags.length).u16(0).u32(whole).u32(data.length).u16(1).u16(0); for (let i = 0; i < 5; i++) head.u32(0)
    tries.push({ file: Buffer.concat([head.done(), dir.done(), data, Buffer.alloc(-size & 3)]), form: `${g ? 'changed' : 'plain'} glyf, ${h ? 'changed' : 'plain'} hmtx` })
  }
  return tries.reduce((a, b) => b.file.length < a.file.length ? b : a)
}
