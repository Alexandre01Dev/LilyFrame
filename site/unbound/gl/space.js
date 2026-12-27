// A document seen in space: the matrix that leads from its device pixels, and a height over it, to a canvas; and the way back, for the
// pointer. By columns, as WebGL takes them. A scene with a camera of its own needs only `at`.

const times = (a, b) => Float32Array.from({ length: 16 }, (_, i) => [0, 1, 2, 3].reduce((sum, k) => sum + a[k * 4 + i % 4] * b[(i & ~3) + k], 0));

/** `width`, `height`: the canvas's pixels. `w`, `h`: the document's. `lean`: turned back about its middle line, `turn`: about its upright
 *  one (radians). `far`: how far the eye is, in heights of the canvas. `size`: 1 when a pixel of the document is one of the canvas. */
export function view({ width, height, w, h, x = 0, y = 0, lean = 0, turn = 0, far = 1.6, size = 1 }) {
  const eye = far * height, [c, s, C, S] = [Math.cos(lean), Math.sin(lean), Math.cos(turn), Math.sin(turn)];
  const centred = [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, -w / 2, h / 2, 0, 1].map((v, i) => i === 15 ? v : v * size);
  const turned = times([1, 0, 0, 0, 0, c, -s, 0, 0, s, c, 0, 0, 0, 0, 1], [C, 0, -S, 0, 0, 1, 0, 0, S, 0, C, 0, 0, 0, 0, 1]);
  // (What is at the eye's distance keeps its size.)
  const seen = [2 * eye / width, 0, 0, 0, 0, 2 * eye / height, 0, 0, 0, 0, -1, -1, x * 2 / width * eye, -y * 2 / height * eye, 0, eye];
  return times(seen, times(turned, centred));
}

/** Where a point of the canvas ([-1, 1] across, [-1, 1] up) falls in the document, at a height over it: [x, y]; null beside it. */
export function at(m, x, y, height = 0) {
  // Two equations in the document's x and y: what the matrix makes of (x, y, height, 1) is on the ray through the point.
  const row = (k, v) => [m[k] - v * m[3], m[4 + k] - v * m[7], v * (m[11] * height + m[15]) - m[8 + k] * height - m[12 + k]];
  const [a, b, e] = row(0, x), [c, d, f] = row(1, y), whole = a * d - b * c;
  return Math.abs(whole) < 1e-12 ? null : [(e * d - b * f) / whole, (a * f - e * c) / whole];
}
