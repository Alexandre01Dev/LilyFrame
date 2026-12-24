// mp4.js: puts pictures already encoded in H.264 into an MP4 file. Pictures only, no sound, all of the same length.
//   mp4({ width, height, rate, setup, pictures: [{ data: Uint8Array, key: boolean }] }) → Blob      setup: the encoder's `description`
const join = parts => { const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0)); let at = 0; for (const p of parts) { out.set(p, at); at += p.length } return out }
const u8 = (...v) => new Uint8Array(v), u16 = (...v) => u8(...v.flatMap(n => [n >> 8 & 255, n & 255])), u32 = (...v) => u8(...v.flatMap(n => [n >>> 24, n >> 16 & 255, n >> 8 & 255, n & 255]))
const letters = s => new TextEncoder().encode(s), box = (name, ...parts) => { const inside = join(parts); return join([u32(inside.length + 8), letters(name), inside]) }, MATRIX = u32(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000)

export function mp4({ width, height, rate, setup, pictures }) {
  const SCALE = 15360, step = SCALE / rate, long = pictures.length * step, keys = pictures.flatMap((p, i) => p.key ? [i + 1] : []), sizes = pictures.map(p => p.data.length)
  const head = start => {
    const sample = box('avc1', u8(0, 0, 0, 0, 0, 0), u16(1), new Uint8Array(16), u16(width, height), u32(0x480000, 0x480000, 0), u16(1), new Uint8Array(32), u16(24, 0xffff), box('avcC', new Uint8Array(setup)), box('colr', letters('nclx'), u16(1, 1, 1), u8(0)))
    const table = box('stbl', box('stsd', u32(0, 1), sample), box('stts', u32(0, 1, pictures.length, step)), box('stss', u32(0, keys.length, ...keys)), box('stsc', u32(0, 1, 1, pictures.length, 1)), box('stsz', u32(0, 0, pictures.length), join(sizes.map(n => u32(n)))), box('stco', u32(0, 1, start)))
    const media = box('mdia', box('mdhd', u32(0, 0, 0, SCALE, long), u16(0x55c4, 0)), box('hdlr', u32(0, 0), letters('vide'), u32(0, 0, 0), letters('Video\0')), box('minf', box('vmhd', u32(1, 0, 0)), box('dinf', box('dref', u32(0, 1), box('url ', u32(1)))), table))
    return box('moov', box('mvhd', u32(0, 0, 0, SCALE, long, 0x10000), u16(0x100, 0), u32(0, 0), MATRIX, new Uint8Array(24), u32(2)), box('trak', box('tkhd', u32(3, 0, 0, 1, 0, long, 0, 0), u16(0, 0, 0, 0), MATRIX, u32(width * 65536, height * 65536)), media))
  }
  const type = box('ftyp', letters('isom'), u32(512), letters('isomiso2avc1mp41')), start = type.length + head(0).length + 8
  return new Blob([type, head(start), u32(sizes.reduce((a, b) => a + b, 8)), letters('mdat'), ...pictures.map(p => p.data)], { type: 'video/mp4' })
}
