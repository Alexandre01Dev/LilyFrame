// Paints the map of a run in the app's canvas. The same shader is in relief.dew, in Froglet's own language, which the page shows; here it is written in GLSL,
// because the frog installed on this machine has no std.webgl yet (see design/GAPS.md).
const V = `#version 300 es
out vec2 uv; void main() { vec2 p = vec2(gl_VertexID % 2, gl_VertexID / 2); uv = vec2(p.x, 1. - p.y); gl_Position = vec4(p * 2. - 1., 0., 1.); }`
const F = `#version 300 es
precision highp float; in vec2 uv; out vec4 color; uniform float time, far; uniform vec3 Low, High, Line;
void main() {
  float top = length(uv - vec2(.58, .8)) * 22. / far, ridge = length(uv - vec2(.02, .98)) * 3.4, wind = sin(uv.x * 9. + uv.y * 5. + time) * .03;
  float high = exp(-top * top) + .6 * exp(-ridge * ridge), steps = (high + wind) * 11., line = abs(fract(steps) - .5), soft = fwidth(steps), drawn = smoothstep(.02, .02 + soft * 1.6, line);
  color = vec4(mix(Line, mix(Low, High, smoothstep(.08, .4, high)), max(drawn, clamp(1. - high * 9., 0., 1.))), 1.);
}`
const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255), DAY = ['#FF8D6B', '#1F4FD6', '#FFEDB9'].map(rgb), NIGHT = ['#171A4A', '#14A59C', '#E9ECFF'].map(rgb)

export function relief(canvas, calm) {
  const win = canvas.ownerDocument.defaultView, g = canvas.getContext('webgl2', { alpha: false, antialias: false }); if (!g) return
  const p = g.createProgram(); for (const [type, text] of [[g.VERTEX_SHADER, V], [g.FRAGMENT_SHADER, F]]) { const s = g.createShader(type); g.shaderSource(s, text); g.compileShader(s); g.attachShader(p, s) } g.linkProgram(p); g.useProgram(p)
  const at = Object.fromEntries(['time', 'far', 'Low', 'High', 'Line'].map(n => [n, g.getUniformLocation(p, n)])), far = +canvas.dataset.far; let k = null, seen = true
  new win.IntersectionObserver(l => { seen = l.at(-1).isIntersecting }).observe(canvas)
  const draw = now => {
    if (!canvas.isConnected) return g.getExtension('WEBGL_lose_context')?.loseContext(); win.requestAnimationFrame(draw); if (!seen) return
    const to = +(canvas.ownerDocument.documentElement.dataset.theme === 'dark'); k = k === null || calm ? to : k + (to - k) * .07
    const d = win.devicePixelRatio, w = Math.round(canvas.clientWidth * d), h = Math.round(canvas.clientHeight * d); if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; g.viewport(0, 0, w, h) }
    g.uniform1f(at.time, calm ? 1 : now / 1400); g.uniform1f(at.far, far); ['Low', 'High', 'Line'].forEach((n, i) => g.uniform3fv(at[n], DAY[i].map((v, j) => v + (NIGHT[i][j] - v) * k))); g.drawArrays(g.TRIANGLE_STRIP, 0, 4)
  }; draw(0)
}
