// export.js: a real video of the film, made in the visitor's browser: each picture is painted at 1920 x 1080, encoded in H.264, and put in an MP4 file.
//   (in the page, or in a worker: film/worker.js)
//   exporting(film, how, { each(n, canvas), lit(n) }) → Blob. `each`: a picture was painted; `lit`: so many are encoded. Throws when the browser cannot.
import { mp4 } from './mp4.js'
import { COUNT, RATE } from './film/score.js'
const SIZE = [1920, 1080], WAYS = ['avc1.640028', 'avc1.4d0028', 'avc1.42e028']

export async function able() {
  if (!('VideoEncoder' in globalThis)) return null
  for (const codec of WAYS) { const how = { codec, width: SIZE[0], height: SIZE[1], bitrate: 9e6, framerate: RATE, avc: { format: 'avc' } }; if ((await VideoEncoder.isConfigSupported(how).catch(() => null))?.supported) return how }
  return null
}
export async function exporting(film, how, { each = () => {}, lit = () => {}, stopped = () => false } = {}) {
  const WIDE = how.width, TALL = how.height, canvas = globalThis.document ? Object.assign(document.createElement('canvas'), { width: WIDE, height: TALL }) : new OffscreenCanvas(WIDE, TALL); const c = canvas.getContext('2d', { alpha: false }), pictures = []; let setup = null, wrong = null
  const encoder = new VideoEncoder({ error: e => { wrong = e }, output(chunk, about) { if (about?.decoderConfig?.description) { const d = about.decoderConfig.description; setup = new Uint8Array(d.buffer ? d.buffer.slice(d.byteOffset, d.byteOffset + d.byteLength) : d.slice(0)) } const data = new Uint8Array(chunk.byteLength); chunk.copyTo(data); pictures.push({ data, key: chunk.type === 'key' }); lit(pictures.length) } })
  encoder.configure(how); const breath = () => new Promise(r => !globalThis.document || document.hidden ? setTimeout(r, 0) : requestAnimationFrame(r))
  try {
    for (let n = 0; n < COUNT; n++) {
      if (wrong) throw wrong; if (stopped()) return null
      film.paint(c, n); const picture = new VideoFrame(canvas, { timestamp: Math.round(n * 1e6 / RATE), duration: Math.round(1e6 / RATE) }); encoder.encode(picture, { keyFrame: n % (how.keys ?? 30) === 0 }); picture.close(); each(n, canvas)
      if (n % 2) await breath(); while (encoder.encodeQueueSize > 6 && !wrong) await breath() // (two pictures for each one of the screen at most: one sees them light up)
    }
    await encoder.flush(); if (wrong) throw wrong; if (pictures.length !== COUNT || !setup) throw Error('the encoder gave ' + pictures.length + ' pictures')
    return mp4({ width: WIDE, height: TALL, rate: RATE, setup, pictures })
  } finally { if (encoder.state !== 'closed') encoder.close() }
}
