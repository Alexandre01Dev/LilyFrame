// Keep building the keyboard and case off the scrolling thread. Pack the
// vertices exactly as WebGL consumes them, then transfer ownership once.
import { model } from './model.js'

self.onmessage = ({ data: { lang, upright } }) => {
  const mesh = model(lang, upright), buffers = []
  for (const part of [mesh.solid, mesh.glass]) {
    for (const key of ['where', 'way', 'own', 'what', 'faces']) {
      if (!part[key]) continue
      part[key] = key === 'faces' ? new Uint32Array(part[key]) : new Float32Array(part[key])
      buffers.push(part[key].buffer)
    }
  }
  self.postMessage(mesh, buffers)
}
