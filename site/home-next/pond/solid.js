// Solids and the light that shows them: what the devices of the pond are made of. A solid is a list of triangles with their normals, in
// pixels: x to the right, y up, z towards us. Nothing is loaded, everything is made of numbers.
import { free } from '../gl.js'
const { PI, sin, cos, sqrt, hypot, max, min, abs } = Math

// ---- matrices, by columns
export const I = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
export const mul = (...l) => l.reduce((a, b) => { const r = new Array(16); for (let c = 0; c < 4; c++) for (let i = 0; i < 4; i++) r[c * 4 + i] = a[i] * b[c * 4] + a[4 + i] * b[c * 4 + 1] + a[8 + i] * b[c * 4 + 2] + a[12 + i] * b[c * 4 + 3]; return r })
export const move = (x, y = 0, z = 0) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1], size = (x, y = x, z = x) => [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1]
export const turnX = a => [1, 0, 0, 0, 0, cos(a), sin(a), 0, 0, -sin(a), cos(a), 0, 0, 0, 0, 1], turnY = a => [cos(a), 0, -sin(a), 0, 0, 1, 0, 0, sin(a), 0, cos(a), 0, 0, 0, 0, 1], turnZ = a => [cos(a), sin(a), 0, 0, -sin(a), cos(a), 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]

// ---- shapes
/** The outline of a rectangle with round corners: points as [x, y, nx, ny]; `in_` draws it a little inside. */
const outline = (w, h, r, n = 10) => { const l = []; for (let c = 0; c < 4; c++) for (let j = 0; j <= n; j++) { const a = (c + j / n) * PI / 2; l.push([[1, -1, -1, 1][c] * (w / 2 - r), [1, 1, -1, -1][c] * (h / 2 - r), cos(a), sin(a)]) } return { l, at: ([x, y, nx, ny], in_ = 0) => [x + nx * (r - in_), y + ny * (r - in_)] } }
const mesh = () => ({ p: [], n: [], i: [] }), vertex = (m, p, n) => { m.p.push(...p); m.n.push(...n); return m.p.length / 3 - 1 }, band = (m, a, b, close = true) => { const k = a.length; for (let j = 0; j < (close ? k : k - 1); j++) { const u = (j + 1) % k; m.i.push(a[j], b[j], b[u], a[j], b[u], a[u]) } }
/** A slab: w by h, d thick, the corners round by r, the edges soft by b. Its middle is at the origin, its face looks at us. */
export function slab(w, h, d, r = 0, b = 0, n = 10) {
  r = max(.01, min(r, w / 2, h / 2)); b = max(0, min(b, d / 2, r)); const o = outline(w, h, r, n), m = mesh(), S = b ? 6 : 0, rows = []
  for (const side of [1, -1]) for (let s = 0; s <= S; s++) { const a = (side > 0 ? 1 - s / max(1, S) : -s / max(1, S)) * PI / 2, A = b ? a : 0; rows.push(o.l.map(q => { const [x, y] = o.at(q, b * (1 - cos(A))); return vertex(m, [x, y, side * (d / 2 - b) + b * sin(A)], [q[2] * cos(A), q[3] * cos(A), sin(A)]) })) }
  for (let i = 1; i < rows.length; i++) band(m, rows[i - 1], rows[i])
  for (const side of [1, -1]) { const c = vertex(m, [0, 0, side * d / 2], [0, 0, side]), l = o.l.map(q => vertex(m, [...o.at(q, b), side * d / 2], [0, 0, side])); l.forEach((a, j) => { const u = l[(j + 1) % l.length]; m.i.push(c, ...(side > 0 ? [a, u] : [u, a])) }) }
  return m
}
/** Pulls a section (points [x, y, nx, ny]) along a line of points; `up` is the side vector that stays level. */
export function sweep(section, path, { closed = false, side = [1, 0, 0] } = {}) {
  const m = mesh(), k = path.length, rows = path.map((p, i) => {
    const a = path[closed ? (i - 1 + k) % k : max(0, i - 1)], b = path[closed ? (i + 1) % k : min(k - 1, i + 1)], T = unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]), s = typeof side === 'function' ? side(i / k, T) : side, B = unit(cross(T, s)), X = unit(cross(B, T))
    return section.map(([x, y, nx, ny]) => vertex(m, [0, 1, 2].map(j => p[j] + X[j] * x + B[j] * y), [0, 1, 2].map(j => X[j] * nx + B[j] * ny)))
  }); for (let i = 1; i < k; i++) band(m, rows[i], rows[i - 1]); if (closed) band(m, rows[0], rows[k - 1]); else for (const [r, s] of [[rows[0], -1], [rows[k - 1], 1]]) { const c = r.reduce((a, v) => a.map((x, j) => x + m.p[v * 3 + j] / r.length), [0, 0, 0]), T = unit([0, 1, 2].map(j => (path[s > 0 ? k - 1 : 1][j] - path[s > 0 ? k - 2 : 0][j]) * s)), z = vertex(m, c, T), l = r.map(v => vertex(m, m.p.slice(v * 3, v * 3 + 3), T)); l.forEach((a, j) => m.i.push(z, a, l[(j + 1) % l.length])) } return m
}
export const round = (r, n = 14) => Array.from({ length: n }, (_, i) => { const a = i / n * 2 * PI; return [r * cos(a), r * sin(a), cos(a), sin(a)] })
export const strap = (w, t, r = t / 2) => { const o = outline(w, t, r, 5); return o.l.map(q => [...o.at(q), q[2], q[3]]) }
/** Turns a line of points [radius, z] around the z axis. */
export function lathe(line, n = 48) {
  const m = mesh(), rows = []; line.forEach(([r, z], i) => { if (!i) return; const [r0, z0] = line[i - 1], l = hypot(r - r0, z - z0) || 1, nr = (z0 - z) / l, nz = (r - r0) / l; for (const [R, Z] of [[r0, z0], [r, z]]) rows.push(Array.from({ length: n }, (_, j) => { const a = j / n * 2 * PI; return vertex(m, [R * cos(a), R * sin(a), Z], [nr * cos(a), nr * sin(a), nz]) })) })
  for (let i = 0; i < rows.length; i += 2) band(m, rows[i], rows[i + 1]); return m
}
export const join = list => { const m = mesh(); for (const [a, M = I] of list) { const b = m.p.length / 3, N = normalOf(M); for (let i = 0; i < a.p.length; i += 3) { const [x, y, z] = a.p.slice(i, i + 3), [u, v, w] = a.n.slice(i, i + 3); m.p.push(M[0] * x + M[4] * y + M[8] * z + M[12], M[1] * x + M[5] * y + M[9] * z + M[13], M[2] * x + M[6] * y + M[10] * z + M[14]); m.n.push(...unit([N[0] * u + N[3] * v + N[6] * w, N[1] * u + N[4] * v + N[7] * w, N[2] * u + N[5] * v + N[8] * w])) } for (const i of a.i) m.i.push(i + b) } return m }
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], unit = v => { const l = hypot(...v) || 1; return v.map(x => x / l) }
const normalOf = M => { const a = M.slice(0, 3), b = M.slice(4, 7), c = M.slice(8, 11), d = a[0] * (b[1] * c[2] - b[2] * c[1]) - b[0] * (a[1] * c[2] - a[2] * c[1]) + c[0] * (a[1] * b[2] - a[2] * b[1]), k = abs(d) < 1e-9 ? 1 : 1 / d; return [...cross(b, c), ...cross(c, a), ...cross(a, b)].map(v => v * k) } // the cofactors: right for any scale

// ---- the picture
const VERT = `#version 300 es
in vec3 p, n; uniform mat4 A, M, V; uniform mat3 N; out vec3 at, nor, own; out float high;
void main() { vec4 g = A * vec4(p, 1.), w = M * g; high = g.y; at = w.xyz; nor = N * n; own = p; gl_Position = V * w; }`
const FRAG = `#version 300 es
precision highp float; in vec3 at, nor, own; in float high; out vec4 o;
uniform vec3 base; uniform vec4 skin;   // how rough, how much metal, lacquer, light of its own
uniform vec4 glass;                     // the screen: half width, half height, radius, 1 for the glass and 2 for the picture itself
uniform vec2 part;                      // how much of the picture is seen
uniform vec4 disc;                      // the only part of the screen that is under glass, if it is not the whole of it: middle, radius
uniform sampler2D page; uniform vec3 glow; uniform vec3 lamp; uniform vec2 lampSize; uniform mat3 lampTurn; uniform float cut, lens, dim, eye, shine;
float soft(vec3 r, vec3 d, float a, float b, float k) { return smoothstep(a - k, b + k, dot(r, normalize(d))); }
vec3 room(vec3 r, float k) { // what the night reflects: a large pale cloth up on the left, a cold strip on the right, a little water below
  float up = r.y * .5 + .5; vec3 c = mix(vec3(.010, .030, .036), vec3(.030, .075, .090), smoothstep(.15, .95, up));
  c += vec3(1., .95, .88) * 1.75 * soft(r, vec3(-.62, .72, .52), .80, .93, k * .42) + vec3(.55, .82, .92) * .85 * soft(r, vec3(.95, .22, .16), .84, .95, k * .4) + vec3(.9, .96, 1.) * .22 * soft(r, vec3(.15, .35, 1.), .72, .99, k * .4);
  return c;
}
void main() {
  if (high < cut) discard; vec3 N = normalize(nor), V = normalize(vec3(-at.x, eye - at.y, lens - at.z)); if (dot(N, V) < 0. && glass.w < .5) N = -N;
  if (glass.w > .5) { vec2 g = own.xy * glass.xy, q = abs(g) - glass.xy + glass.z; if (length(max(q, 0.)) + min(max(q.x, q.y), 0.) > glass.z) discard;
    if (glass.w > 1.5) { o = vec4(texture(page, vec2(own.x * .5 + .5, .5 - own.y * .5) * part).rgb * dim, 1.); return; }
    vec3 R = reflect(-V, N), c = room(R, .03); float f = (.035 + .6 * pow(1. - max(dot(N, V), 0.), 5.)) * shine; if (disc.z > 0. && length(g - disc.xy) > disc.z) f = 0.; o = vec4(c * f, f * .4); return; }
  float rough = skin.x, metal = skin.y; vec3 R = reflect(-V, N), F0 = mix(vec3(.04), base, metal), L = normalize(vec3(-.52, .68, .60));
  float key = max(0., (dot(N, L) + .22) / 1.22), rim = pow(max(0., dot(N, normalize(vec3(.9, .15, -.12)))), 1.6), sky = N.y * .5 + .5, fr = pow(1. - max(dot(N, V), 0.), 5.);
  vec3 to = lamp - at; float far = length(to); vec3 dir = to / far, face = lampTurn[2]; float spread = lampSize.x * lampSize.y / (lampSize.x * lampSize.y + 3.2 * far * far), lit = max(dot(N, dir), 0.) * max(dot(-dir, face), 0.) * spread; // the light of the screen on what lies before it
  vec3 d = base * (1. - metal) * (vec3(1., .96, .90) * key * .80 + mix(vec3(.030, .055, .062), vec3(.14, .20, .22), sky) + vec3(.35, .60, .68) * rim * .30 + glow * lit * 9.);
  vec3 F = F0 + (max(vec3(1. - rough), F0) - F0) * fr, s = room(normalize(mix(R, N, rough * .55)), rough) * F * mix(1., .55, rough) + room(R, .05) * (.04 + .7 * fr) * skin.z + glow * lit * F * 2.4;
  vec3 c = (d + s) * (1. - .34 * exp(-max(high, 0.) / 34.)) + base * skin.w; c = c * (1. + c * .18) / (1. + c * .62); o = vec4(pow(c * dim, vec3(1. / 2.2)), 1.);
}`
const linear = c => [1, 3, 5].map(i => (parseInt(c.slice(i, i + 2), 16) / 255) ** 2.2)

/** Draws solids on `canvas`, over the page: transparent where there is nothing, and where a screen is, so that the page behind shows through its glass. */
export function bench(canvas) {
  const gl = canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: true }); if (!gl) return null
  let at = {}, lost = false, meshes = new WeakMap(), pages = new Map(); const start = () => {
    const P = gl.createProgram(); for (const [t, s] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) { const h = gl.createShader(t); gl.shaderSource(h, s); gl.compileShader(h); if (!gl.getShaderParameter(h, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(h)); gl.attachShader(P, h) } gl.bindAttribLocation(P, 0, 'p'); gl.bindAttribLocation(P, 1, 'n'); gl.linkProgram(P); gl.useProgram(P)
    const known = {}; at = new Proxy(known, { get: (o, k) => o[k] ??= gl.getUniformLocation(P, k) }); meshes = new WeakMap(); pages = new Map(); gl.enable(gl.DEPTH_TEST)
  }
  try { start() } catch (e) { console.warn('devices: drawn without their bodies,', e.message); return null }
  canvas.addEventListener('webglcontextlost', e => { if (!lost) e.preventDefault(); lost = true }); canvas.addEventListener('webglcontextrestored', () => { lost = false; start() })
  const load = m => { let k = meshes.get(m); if (k) return k; const a = gl.createVertexArray(); gl.bindVertexArray(a); for (const [i, l] of [[0, m.p], [1, m.n]]) { gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(l), gl.STATIC_DRAW); gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 0, 0) } gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(m.i), gl.STATIC_DRAW); k = { a, n: m.i.length }; meshes.set(m, k); return k }
  return {
    gl, size(w, h) { if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h } },
    /** Takes the picture of a page, `when` it was painted; the same one is not sent twice. */
    page(key, picture, when) { let k = pages.get(key); if (!k) { k = { tex: gl.createTexture(), when: -1 }; pages.set(key, k); gl.bindTexture(gl.TEXTURE_2D, k.tex); for (const [a, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, a, v) } gl.bindTexture(gl.TEXTURE_2D, k.tex); if (k.when !== when) { k.when = when; gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture) } },
    /** Is there something solid at this dot of the canvas? Right after a drawing only. */
    solid(x, y) { const d = new Uint8Array(4); gl.readPixels(x, canvas.height - y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, d); return d[3] > 90 },
    free() { lost = true; free(gl, canvas) },
    warm(parts) { for (const q of parts) load(q.mesh) },
    /** parts: { mesh, at (its matrix), colour, skin, glass }. view: { M (the whole device), V (to the picture), box, glow, lamp… } */
    draw(parts, view, [x, y, w, h], wipe = true) {
      if (lost) return; gl.viewport(x, y, w, h); gl.clearColor(0, 0, 0, 0); gl.clear(gl.DEPTH_BUFFER_BIT | (wipe ? gl.COLOR_BUFFER_BIT : 0)); gl.uniformMatrix4fv(at.M, false, view.M); gl.uniformMatrix4fv(at.V, false, view.V); gl.uniform3fv(at.glow, view.glow); gl.uniform3fv(at.lamp, view.lamp); gl.uniform2fv(at.lampSize, view.lampSize); gl.uniformMatrix3fv(at.lampTurn, false, view.lampTurn); gl.uniform1f(at.cut, view.cut); gl.uniform4fv(at.disc, view.disc ?? [0, 0, 0, 0]); gl.uniform1f(at.lens, view.lens); gl.uniform1f(at.eye, view.eye); gl.uniform1f(at.dim, view.dim ?? 1); gl.uniform1f(at.shine, view.shine ?? 1); gl.uniform2fv(at.part, view.part ?? [1, 1])
      for (const q of parts) { const k = load(q.mesh), A = q.at ?? I; gl.bindVertexArray(k.a); gl.uniformMatrix4fv(at.A, false, A); gl.uniformMatrix3fv(at.N, false, normalOf(mul(view.M, A))); gl.uniform3fv(at.base, q.base ??= linear(q.colour ?? '#808080')); gl.uniform4fv(at.skin, q.skin ?? [.5, 0, 0, 0]); gl.uniform4fv(at.glass, q.glass ? [...q.glass, view.picture ? 2 : 1] : [0, 0, 0, 0]); gl.drawElements(gl.TRIANGLES, k.n, gl.UNSIGNED_INT, 0) }
    },
  }
}
