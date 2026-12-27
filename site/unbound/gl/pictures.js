// What the engine leaves to the browser: a picture's pixels, and the characters no font here has outlines for (emoji).

export const SYSTEM = 'system-ui, sans-serif', EMOJI = '"Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", ' + SYSTEM;
/** The colour of a letter that is no emoji and came too late for borrowed.js: it reads on a light ground as on a dark one. */
const LATE = '#767676';
let pen;

/** A text drawn at `size` pixels: its pixels, then its width, height, left, top (from the baseline, up) and advance. */
export function glyph(text, size, family = EMOJI, weight = 400) {
  pen ||= new OffscreenCanvas(8, 8).getContext('2d', { willReadFrequently: true });
  const font = `${weight} ${size}px ${family}`;
  pen.font = font;
  const m = pen.measureText(text), left = Math.floor(-m.actualBoundingBoxLeft) - 1, top = Math.ceil(m.actualBoundingBoxAscent) + 1;
  const width = Math.min(1022, Math.ceil(m.actualBoundingBoxRight) + 1 - left), height = Math.min(1022, Math.ceil(m.actualBoundingBoxDescent) + 1 + top);
  if (!(width > 0 && height > 0)) return { pixels: new Uint8Array(0), measures: [0, 0, 0, 0, m.width] };
  if (pen.canvas.width < width) pen.canvas.width = width;
  if (pen.canvas.height < height) pen.canvas.height = height;
  pen.clearRect(0, 0, width, height);
  Object.assign(pen, { font, fillStyle: LATE });            // (a canvas made larger forgets them)
  pen.fillText(text, -left, top);
  return { pixels: pen.getImageData(0, 0, width, height).data, measures: [width, height, left, top, m.width] };
}

/** A picture file's pixels, made no larger than they are shown. */
export async function decode(bytes, width, height) {
  const size = width && height ? { resizeWidth: width, resizeHeight: height, resizeQuality: 'high' } : {};
  const bitmap = await createImageBitmap(new Blob([bytes]), size);
  const context = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d', { willReadFrequently: true });
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  return context.getImageData(0, 0, context.canvas.width, context.canvas.height);
}
