// What a script draws in a canvas: a canvas of the worker's own draws it (2D, WebGL 2), the engine shows its pixels where the element is.
import { Event } from './events.js';
import { content } from './boxes.js';

/** What puts something new in the picture. */
const DRAWS = ('fillRect strokeRect clearRect fill stroke fillText strokeText drawImage putImageData reset '
  + 'clear clearBufferfv drawArrays drawElements drawRangeElements drawArraysInstanced drawElementsInstanced blitFramebuffer').split(' ');
/** What takes a picture: one of the page's canvases is given as the worker's. */
const TAKES = 'drawImage createPattern texImage2D texSubImage2D texImage3D texSubImage3D'.split(' ');

export function contextOf(canvas, kind, how) {
  const flat = kind === '2d', made = canvas.$drawn.getContext(kind, flat ? { willReadFrequently: true, ...how } : how);
  if (!made || made.canvas === canvas) return made;
  if (flat) {
    canvas.$flat = made;
    canvas.$doc.fonts.$come();
  }
  const does = (names, before) => {
    for (const name of names) {
      const own = made[name];
      if (own) made[name] = (...given) => own.apply(made, before(given));
    }
  };
  does(TAKES, given => given.map(one => one?.$drawn || one));
  does(DRAWS, given => { waits(canvas); return given; });
  Object.defineProperty(made, 'canvas', { value: canvas });
  for (const type of ['webglcontextlost', 'webglcontextrestored']) canvas.$drawn.addEventListener(type, event => { if (!canvas.dispatchEvent(new Event(type, { cancelable: true }))) event.preventDefault(); });
  return made;
}

/** It is shown with the next picture. */
export function waits(canvas) {
  const { $canvases, $engine } = canvas.$doc;
  if ($canvases.has(canvas)) return;
  $canvases.add(canvas);
  $engine.ask?.();
}

/** Before a picture: those drawn since the last one. One that is far from what is seen waits until it is near. */
export function show(doc) {
  const { width, height } = doc.$engine;
  for (const canvas of doc.$canvases) {
    const box = canvas.isConnected && canvas.getBoundingClientRect();
    if (box && (box.bottom < -height || box.top > 2 * height || box.right < -width || box.left > 2 * width || !box.width)) continue;
    doc.$canvases.delete(canvas);
    if (box) give(doc, canvas);
  }
}

let pen;
function give({ $engine: engine, $window }, canvas) {
  const { $n, $drawn, $flat } = canvas, { width, height } = $drawn, { borderRadius } = $window.getComputedStyle(canvas), rounded = /[1-9]/.test(borderRadius);
  if (!width || !height) return forget(engine, $n);
  if (rounded || !$flat) {
    pen ||= new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
    Object.assign(pen.canvas, { width, height });              // (its size said again: it is empty)
    if (rounded) round(canvas, borderRadius);
    pen.drawImage($drawn, 0, 0);
  }
  engine.give((rounded || !$flat ? pen : $flat).getImageData(0, 0, width, height).data, at => engine.api.canvas($n, width, height, at));
}
/** The engine leaves a canvas its square corners: they are cut here. */
function round(canvas, radii) {
  const { width, height } = pen.canvas, shown = content(canvas), long = (one, side) => parseFloat(one) * (one.endsWith('%') ? pen.canvas[side] / 100 : pen.canvas[side] / shown[side]);
  pen.beginPath();
  pen.roundRect(0, 0, width, height, radii.split(' ').map(one => ({ x: long(one, 'width'), y: long(one, 'height') })));
  pen.clip();
}
export const forget = (engine, number) => engine.api.canvas(number, 0, 0, 0);
