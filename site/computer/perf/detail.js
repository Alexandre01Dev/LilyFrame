// The letters in a 3D page need their own pixels, including on the very
// first frame. A slow frame elsewhere should not blur the next example.
// Bound the total independently from the effects rendered behind the text.
export function detail(width, height) {
  const ratio = Math.min(2, window.devicePixelRatio || 1)
  return Math.min(ratio, Math.sqrt(4.5e6 / Math.max(1, width * height)))
}
