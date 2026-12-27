// The other way (measure.html): lists drawn here, in a canvas of the worker's own, and given as pictures.
import { Renderer } from '../renderer.js';

let canvas, renderer, sheet, size;
self.onmessage = ({ data }) => {
  if (data.size) {
    ({ size } = data);
    canvas = new OffscreenCanvas(size.width, size.height);
    renderer = new Renderer(canvas.getContext('webgl2', { antialias: false }));
    sheet = renderer.sheet();
    return self.postMessage(true);
  }
  sheet.take(data.buffer, size);
  renderer.draw(sheet, size);
  const bitmap = canvas.transferToImageBitmap();
  self.postMessage(bitmap, [bitmap]);
};
