// The pond with its light: the net that a moving surface throws, shafts, the stems of the leaves, the lamps of the windows, the
// silt of the bottom. One WebGL picture, drawn from the surface (water.js) at each frame.
import { STEP } from './water.js'

const VERT = `#version 300 es
in vec2 p; void main(){ gl_Position = vec4(p, 0., 1.); }`
const FRAG = `#version 300 es
precision highp float; out vec4 o; uniform vec2 size; uniform float t, y0, n, dx, soil, k; uniform sampler2D H; uniform vec4 lamp[2]; uniform vec3 stem[9];
float h1(float x){ return fract(sin(x * 127.1) * 43758.5453); } float h2(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float n1(float x){ float i = floor(x), f = x - i; f = f * f * (3. - 2. * f); return mix(h1(i), h1(i + 1.), f); }
float n2(vec2 p){ vec2 i = floor(p), f = p - i; f = f * f * (3. - 2. * f); return mix(mix(h2(i), h2(i + vec2(1, 0)), f.x), mix(h2(i + vec2(0, 1)), h2(i + vec2(1, 1)), f.x), f.y); }
float top(float x){ float i = clamp(x / dx, 0., n - 1.001), a = floor(i); return mix(texelFetch(H, ivec2(int(a), 0), 0).r, texelFetch(H, ivec2(int(a) + 1, 0), 0).r, i - a); }
// the net of light that a moving surface throws: where two drifting fields are equal
float net(vec2 p){ vec2 q = p + vec2(n2(p * .7 + t * .13), n2(p * .7 - t * .11 + 9.)) * 1.7; float a = n2(q + vec2(t * .16, -t * .07)), b = n2(q * 1.13 + vec2(-t * .12, t * .1) + 31.); return pow(1. - min(1., abs(a - b) * 2.6), 7.); }
void main(){
  vec2 p = vec2(gl_FragCoord.x, 0.) / k; p.y = size.y - gl_FragCoord.y / k; float s = top(p.x), d = p.y - s, slope = (top(p.x + 5.) - top(p.x - 5.)) / 10.; vec3 c;
  if (d < 0.) { // the night above, and the mist that lies on the water
    c = mix(vec3(.027, .086, .106), vec3(.040, .140, .165), smoothstep(-300., 0., d)); float mist = exp(d / 46.) * (.55 + .45 * n2(vec2(p.x / 170. - t * .03, p.y / 60.))); c += vec3(.030, .085, .095) * mist;
    for (int i = 0; i < 2; i++) { vec2 q = (p - lamp[i].xy) / vec2(1.25, 1.); c += vec3(.95, .60, .28) * lamp[i].z * .10 * exp(-dot(q, q) / 26000.); }
  } else {
    float deep = d / (size.y - y0); c = mix(vec3(.085, .335, .385), vec3(.045, .185, .220), smoothstep(0., .32, deep)); c = mix(c, vec3(.018, .068, .086), smoothstep(.22, .95, deep));
    // plants far behind: stems that lean with the water, each one ends under a leaf
    float veil = 0.; for (int i = 0; i < 9; i++) { float f = float(i), x0 = stem[i].x, x = x0 + (34. * (sin(p.y * .0042 + f * 2.1) - sin(y0 * .0042 + f * 2.1)) + 9. * sin(p.y * .011 + t * .35 + f)) * min(1., d / 160.), w = stem[i].z; veil = max(veil, (1. - smoothstep(w, w + 2.2, abs(p.x - x))) * (.45 + .1 * w)); } c = mix(c, c * vec3(.34, .55, .47) + vec3(.004, .020, .012), veil * exp(-deep * 1.1));
    // light that comes down in shafts, and light the windows give
    float lean = p.x + d * .44, ray = n1(lean / 74. + t * .06) * n1(lean / 31. - t * .09 + 40.) + .35 * n1(lean / 160. - t * .03); c += vec3(.16, .40, .40) * pow(ray, 2.2) * exp(-d / 250.) * .75;
    for (int i = 0; i < 2; i++) { vec2 q = (p - vec2(lamp[i].x, s)) / vec2(1.15, 1.); c += vec3(1., .58, .25) * lamp[i].z * exp(-length(q) / 92.) * (.30 + .16 * n2(p / 46. + vec2(t * .25, -t * .4))); }
    c += vec3(.35, .75, .74) * net(vec2(p.x / 66., d / 38.)) * exp(-d / 58.) * .16; c += vec3(.10, .24, .24) * clamp(-slope, -.5, .8) * exp(-d / 30.);
    // the bottom: silt, with the net of light on it
    float g = soil - 26. * n1(p.x / 190.) - 7. * n1(p.x / 43. + 5.), b = p.y - g; float far = smoothstep(-26., 60., b); c = mix(c, vec3(.022, .080, .092), far * .75); if (b > 0.) { float grain = n2(p / 3.) * .5 + n2(p / 11.) * .5; c = vec3(.030, .098, .104) * (.72 + .5 * grain) * (1. - .55 * smoothstep(0., 90., b)); c += vec3(.10, .26, .25) * net(vec2(p.x / 46., b / 9. + 3.)) * .30 * (1. - smoothstep(6., 70., b)); c += vec3(.05, .13, .13) * exp(-b / 3.) * .5; }
    c += vec3(.50, .85, .83) * exp(-d / 5.) * .20; c += vec3(.62, .95, .92) * (1. - smoothstep(.7, 2.1, d)) * .55;
  }
  c += (h2(gl_FragCoord.xy + fract(t)) - .5) / 255. * 1.6; o = vec4(c, 1.);
}`

/** The light in the water. Returns null when there is no WebGL 2. */
export function light(canvas) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, powerPreference: 'low-power' }); if (!gl) return null
  const make = (type, text) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s)); return s }
  let at = {}, k = 1, W = 1, H = 1; const start = () => { const P = gl.createProgram(); gl.attachShader(P, make(gl.VERTEX_SHADER, VERT)); gl.attachShader(P, make(gl.FRAGMENT_SHADER, FRAG)); gl.linkProgram(P); gl.useProgram(P); at = new Proxy({}, { get: (o, name) => o[name] ??= gl.getUniformLocation(P, name) })
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW); const p = gl.getAttribLocation(P, 'p'); gl.enableVertexAttribArray(p); gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0); gl.bindTexture(gl.TEXTURE_2D, gl.createTexture()); for (const [a, b] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, a, b) }
  try { start() } catch (e) { console.warn('weights: the water keeps its plain colours,', e.message); return null }
  let lost = false, row = new Float32Array(0); canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); lost = true }); canvas.addEventListener('webglcontextrestored', () => { lost = false; start() })
  return {
    size(w, h, scale) { W = w; H = h; k = scale; canvas.width = Math.round(w * k); canvas.height = Math.round(h * k) },
    draw(water, lamps, soil, stems) {
      if (lost) return; const n = water.u.length; if (row.length !== n) row = new Float32Array(n); for (let i = 0; i < n; i++) row[i] = water.at(i * STEP); gl.viewport(0, 0, canvas.width, canvas.height); gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, n, 1, 0, gl.RED, gl.FLOAT, row)
      gl.uniform2f(at.size, W, H); gl.uniform1f(at.t, water.t); gl.uniform1f(at.y0, water.y0); gl.uniform1f(at.n, n); gl.uniform1f(at.dx, STEP); gl.uniform1f(at.soil, soil); gl.uniform1f(at.k, k); gl.uniform4fv(at.lamp, new Float32Array(lamps.flat())); gl.uniform3fv(at.stem, new Float32Array(stems.flat())); gl.drawArrays(gl.TRIANGLES, 0, 3)
    },
  }
}
