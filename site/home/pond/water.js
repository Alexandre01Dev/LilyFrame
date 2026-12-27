// The pond at night, one WebGL picture: the sky, the far shore and its lamps, the still water. The water gives back the light of
// the windows (a map of their reflections, drawn by print.js), and makes rings when it is touched.
import { program, free } from '../gl.js'
const VERT = `#version 300 es
in vec2 p; void main() { gl_Position = vec4(p, 0., 1.); }`
const FRAG = `#version 300 es
precision highp float; out vec4 o;
uniform sampler2D R;            // the reflections, seen as on a perfect mirror
uniform vec2 D;                 // the size of the picture, in CSS pixels
uniform float T, K, Y, S, F, M, N; // time, dots per pixel, the horizon, the scale of the scene, where the picture ends in the night, where the words begin, how far under the horizon the nearest row stands
uniform vec4 U;                 // the open window: its left and right edges, how far its foot is under the horizon, how open
uniform vec4 O[12];             // rings: place, birth, strength
uniform vec4 win[6]; uniform vec4 glow[6];       // the windows: middle and half size; their light and how much they are lit
uniform vec4 lamp[7];                            // the lamps of the far shore: x, height, warmth, strength

float h(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float b(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.); return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); }
float swell(vec2 p) { return b(p * vec2(1., 1.7) + vec2(T * .07, T * .19)) + .55 * b(p * vec2(2.3, 4.3) + vec2(-T * .15, T * .27) + 7.) + .28 * b(p * vec2(4.9, 9.7) + vec2(T * .21, -T * .38) + 19.); }
vec3 warm(float k) { return mix(vec3(.74, .90, 1.), vec3(1., .66, .30), k); }
float shore(float x) { x /= S; return S * (7. + 13. * b(vec2(x / 310., 3.)) + 9. * b(vec2(x / 74., 8.)) * b(vec2(x / 420., 1.)) + 3.5 * b(vec2(x / 13., 5.))); }

vec3 sky(vec2 p) {
  float u = Y - p.y, t = u / Y; vec3 c = mix(mix(vec3(.071, .212, .247), vec3(.039, .137, .169), clamp(t / .38, 0., 1.)), vec3(.027, .090, .114), clamp((t - .38) / .62, 0., 1.));
  float mist = b(vec2(p.x / 300. + T * .016, u / 80.)); c += vec3(.012, .026, .028) * exp(-u / 46.) * mist;
  for (int i = 0; i < 6; i++) { if (glow[i].a < .01) continue; vec2 d = max(abs(p - win[i].xy) - win[i].zw, 0.); float l = length(d); c += glow[i].rgb * glow[i].a * .085 * exp(-l * l / 3400.); }
  float top = shore(p.x), wood = smoothstep(top + 1.2, top - 1.2, u); c = mix(c, vec3(.020, .066, .078) + vec3(.022, .050, .056) * exp(-u / 9.) * (.4 + mist), wood * .8);
  for (int i = 0; i < 7; i++) { float l = length(p - vec2(lamp[i].x, Y - lamp[i].y)) / S; c += warm(lamp[i].z) * lamp[i].w * (1.1 * exp(-l * l * .9) + .06 * exp(-l / 9.)); }
  return c;
}
// The water of the first page, formula for formula: long still waves far away, larger near us, twelve looks along the wave for each point.
// d: how far under the edge of the water; n: how far under the foot of the nearest window (the same, but for two rows or an open window).
vec3 water(vec2 q) {
  vec2 px = vec2(q.x, q.y - Y); float own = U.w * smoothstep(U.x - 14., U.x + 10., q.x) * (1. - smoothstep(U.y - 10., U.y + 14., q.x)) * step(N, U.z), low = mix(N, U.z, own), M_ = max(.2, M - (low - N) / 430.); float d = max(px.y, 0.) / 430., n = max(0., (px.y - low) / 430.), z = 1. / (d * .92 + .085); vec2 w = vec2((px.x - D.x * .5) * z / 390., z * 2.9);
  float e = .07, s = swell(w); vec2 g = vec2(swell(w + vec2(e, 0.)) - s, swell(w + vec2(0., e)) - s) / e; g /= 1. + z * .16;
  float cr = 0.; for (int i = 0; i < 12; i++) { float a = T - O[i].z; if (O[i].w <= 0. || a < 0. || a > 5.) continue; vec2 v = (q - O[i].xy) * z / 390.; v.y *= 2.6; float r = length(v) + 1e-4, l = r - a * .34, A = O[i].w * exp(-l * l * 190.) * exp(-a * .95) * smoothstep(0., .05, r); g += v / r * A * sin(l * 62.) * 5.2; cr += A; }
  vec2 o = vec2(g.x * (4. + 38. * n), g.y * (3. + 58. * n)); float st = 2. + 64. * n, j = h(px + fract(T)) - .5; vec4 c = vec4(0.);
  for (int i = 0; i < 12; i++) { float t = (float(i) + .5 + j) / 12. - .5; c += textureLod(R, (q + o * (1. + t * .9) + vec2(0., t * st)) / D, clamp(n * 1.6 - .2, 0., 2.)); } c /= 12.;
  vec3 hal = textureLod(R, (q + o * 1.5) / D, 5.2).rgb; float f = .74 * (1. - smoothstep(.04, 1., n / M_));
  vec3 eau = mix(vec3(.050, .158, .190), vec3(.027, .086, .106), smoothstep(0., 1., d)), k = eau * (1. - c.a * f * .72) + c.rgb * f + hal * (.24 * (1. - smoothstep(.1, 1.2, n / M_)));
  k += (hal * 1.6 + vec3(.02, .05, .06)) * pow(max(g.y, 0.), 2.) * .05 * (1. - smoothstep(.4, 1.1, n / M_)) + vec3(.30, .50, .54) * cr * .30;
  for (int i = 0; i < 7; i++) { float x = q.x - lamp[i].x + g.x * (6. + 26. * d) + (b(vec2(px.y / 2.6 + T * .9, lamp[i].x)) - .5) * (1.5 + px.y * .10), wide = 1.1 + px.y * .055; k += warm(lamp[i].z) * lamp[i].w * .34 * (1. - c.a) * exp(-x * x / (wide * wide)) * exp(-px.y / 74.) * (.35 + .9 * b(vec2(px.y / 1.7 - T * 1.3, lamp[i].x + 3.))); }
  return mix(k, vec3(.027, .086, .106), smoothstep(F - .22 * D.y, F, q.y));
}
void main() { vec2 p = vec2(gl_FragCoord.x / K, D.y - gl_FragCoord.y / K); o = vec4((p.y < Y ? sky(p) : water(p)) + (h(p * 1.7 + fract(T)) - .5) / 170., 1.); }`

/** The picture of the pond on `canvas`, or null without WebGL 2. `map` is the 2D context where the reflections are drawn. */
export async function pond(canvas) {
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, powerPreference: 'low-power' }); if (!gl) return null
  const sheet = document.createElement('canvas'), map = sheet.getContext('2d'), rings = new Float32Array(48); let at = {}, n = 0, W = 1, H = 1, q = .5, k = 1, lost = false
  let allocated = false
  const start = async () => {
    allocated = false
    const P = await program(gl, VERT, FRAG); gl.useProgram(P); const known = {}; at = new Proxy(known, { get: (o, name) => o[name] ??= gl.getUniformLocation(P, name) })
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW); const p = gl.getAttribLocation(P, 'p'); gl.enableVertexAttribArray(p); gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture()); for (const [a, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, a, v); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true)
  }
  await start()
  canvas.addEventListener('webglcontextlost', e => { if (!lost) e.preventDefault(); lost = true }); canvas.addEventListener('webglcontextrestored', () => start().then(() => { lost = false }))
  return {
    map, get q() { return q }, get scale() { return k },
    size(w, h, scale) { W = w; H = h; k = scale; canvas.width = Math.round(w * k); canvas.height = Math.round(h * k); q = Math.max(.4, Math.min(1, 720 / w)); allocated = false; sheet.width = Math.ceil(w * q); sheet.height = Math.ceil(h * q) },
    free() { lost = true; free(gl, canvas); sheet.width = sheet.height = 0 },
    ring(x, y, t, strength) { rings.set([x, y, t, strength], n * 4); n = (n + 1) % 12 },
    draw(v) {
      if (lost) return; gl.viewport(0, 0, canvas.width, canvas.height)
      if (!allocated) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, sheet.width, sheet.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
        allocated = true
      }
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, sheet)
      gl.generateMipmap(gl.TEXTURE_2D)
      gl.uniform2f(at.D, W, H); for (const [name, x] of [['T', v.time], ['K', k], ['Y', v.horizon], ['S', v.scale], ['F', v.end], ['M', v.words], ['N', v.near]]) gl.uniform1f(at[name], x); gl.uniform4fv(at.O, rings); gl.uniform4fv(at.U, v.front); for (const name of ['win', 'glow', 'lamp']) gl.uniform4fv(at[name], v[name]); gl.drawArrays(gl.TRIANGLES, 0, 3)
    },
  }
}
