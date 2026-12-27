// strips.js: the 150 pictures of the film as ten strips of fifteen. First they lie on the cloth and light up one by one, as each is really encoded;
// then they leave it, one strip after the other, and go down into the cassette.
import { VIEW } from '../night/night.js'
import { axes } from '../night/sums.js'
export const ROWS = 10, COLS = 15, FLIGHT = 1.55, APART = .15 // seconds: one strip, from the cloth to the cassette; between two of them

const STRIP = `
vec3 plain(vec3 c){return mix(c/12.92,pow((c+.055)/1.055,vec3(2.4)),step(.04045,c));}
uniform sampler2D SHEET;uniform float DONE;
/** One strip: u along its fifteen pictures, v across (0 at the top). rgb: its light, a: where it is. */
vec4 strip(vec2 q,float row){float w=fwidth(q.y)+1e-5,l=fwidth(q.x*15.)+1e-5,c=floor(clamp(q.x*15.,0.,14.99)),x=clamp(q.x*15.,0.,14.999)-c;
  vec2 f=vec2((x-.5)/.94+.5,(q.y-.2)/.6);float in0=smoothstep(0.,l*1.5,f.x)*smoothstep(0.,l*1.5,1.-f.x)*smoothstep(0.,w*1.5/.6,f.y)*smoothstep(0.,w*1.5/.6,1.-f.y);
  float lit=smoothstep(0.,1.,DONE-(row*15.+c));vec3 pic=plain(texture(SHEET,(vec2(c,row)+clamp(f,.01,.99))/vec2(15.,10.)).rgb);
  float flash=lit*exp(-max(DONE-(row*15.+c)-1.,0.)*.35);vec3 col=mix(vec3(.010,.013,.016),pic*(1.+flash*.9)+flash*.10,in0*lit);col+=vec3(.010,.022,.026)*in0*(1.-lit);
  float hx=abs(fract(q.x*60.)-.5)/60.*17.8,hy=abs(abs(q.y-.5)-.40);float hole=smoothstep(w,-w,max(hx-.055,hy-.040));
  float edge=smoothstep(0.,w*1.5,q.y-.03)*smoothstep(0.,w*1.5,.97-q.y);return vec4(col,edge*(1.-hole));}
`
/** What the cloth shows: the film, or the strips that are still there. */
const CLOTH_F = STRIP + `in vec2 uv;out vec4 color;uniform sampler2D FILM;uniform float MIX,GONE[10];
void main(){vec2 u=uv;vec3 film=plain(texture(FILM,u).rgb);float r=floor(min(u.y*10.,9.999));vec4 s=strip(vec2(u.x,u.y*10.-r),r);vec3 c=mix(vec3(.004,.007,.009),s.rgb,s.a*(1.-GONE[int(r)]));color=vec4(mix(film,c,MIX),1.);}`
const FLY_V = `#version 300 es
precision highp float;
layout(location=0) in vec3 p;layout(location=1) in vec4 what;uniform vec3 FIT;uniform vec2 SIZE;uniform vec3 EYE;uniform vec4 CAM;uniform float FLIP;out vec4 W;
void main(){vec3 q=p;q.y*=FLIP;q-=EYE;float c=cos(CAM.w),s=sin(CAM.w);vec3 e=vec3(q.x,q.y*c-q.z*s,q.z*c+q.y*s);float w=-e.z;vec2 x=vec2(CAM.y,CAM.z)+vec2(e.x,-e.y)/w*CAM.x,n=(x-FIT.xy)/(SIZE*FIT.z)*2.-1.;W=what;gl_Position=vec4(n.x*w,-n.y*w,0.,w);}`
const FLY_F = STRIP + `in vec4 W;out vec4 color;uniform float FINAL,GLOW1;
void main(){vec4 s=strip(W.xy,W.z);vec3 c=s.rgb*W.w*GLOW1;color=vec4(FINAL>.5?enc(c*.97):c,s.a);}`
export const programs = { cloth: [null, CLOTH_F], fly: [FLY_V, FLY_F] }

const add = (a, b, k = 1) => a.map((v, i) => v + b[i] * k), unit = a => { const l = Math.hypot(...a) || 1; return a.map(v => v / l) }, cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], mix = (a, b, t) => a + (b - a) * t, smooth = t => { t = Math.min(1, Math.max(0, t)); return t * t * (3 - 2 * t) }

export function strips(n, view) {
  const { g } = n, S = axes(view.lamp.turn), T = axes(view.tape.turn), [HW, HH] = view.lamp.half, C = view.lamp.at, L = 2 * HW, high = 2 * HH / ROWS, slot = add(view.tape.at, [0, 7.75, 0]), N = 64
  // the way of each strip: along its own row, out by the left, then down into the cassette
  const ways = Array.from({ length: ROWS }, (_, i) => {
    const y = HH - (i + .5) * high, from = add(add(C, S.x, -HW), [0, y, 0]), a = add(add(add(from, S.x, -7.5 - i * .15), S.z, 21 + (ROWS - i) * 1.1), [0, 1.5, 0]), b = add(slot, [i % 2 ? .3 : -.3, 23 + (ROWS - i) * .7, -1.5]), curve = t => [0, 1, 2].map(k => (1 - t) ** 3 * from[k] + 3 * (1 - t) ** 2 * t * a[k] + 3 * (1 - t) * t * t * b[k] + t ** 3 * slot[k])
    const table = [[0, from]]; let long = 0; for (let k = 1; k <= 80; k++) { const p = curve(k / 80), q = table.at(-1)[1]; long += Math.hypot(...add(p, q, -1)); table.push([long, p]) }
    return { y, table, long, at(s) { if (s <= L) return add(add(add(C, S.x, HW - s), [0, y, 0]), S.z, .1); s = Math.min(s - L, long); let k = 1; while (k < 80 && table[k][0] < s) k++; const [s0, p0] = table[k - 1], [s1, p1] = table[k], t = (s - s0) / (s1 - s0 || 1); return p0.map((v, j) => mix(v, p1[j], t)) } }
  })
  const vao = g.createVertexArray(), buffer = g.createBuffer(), data = new Float32Array(ROWS * (N + 1) * 2 * 7), index = []; g.bindVertexArray(vao); g.bindBuffer(g.ARRAY_BUFFER, buffer); g.bufferData(g.ARRAY_BUFFER, data.byteLength, g.DYNAMIC_DRAW)
  for (const [i, size, at] of [[0, 3, 0], [1, 4, 12]]) { g.enableVertexAttribArray(i); g.vertexAttribPointer(i, size, g.FLOAT, false, 28, at) }
  for (let r = 0; r < ROWS; r++) for (let k = 0; k < N; k++) { const a = (r * (N + 1) + k) * 2; index.push(a, a + 1, a + 2, a + 2, a + 1, a + 3) }
  g.bindBuffer(g.ELEMENT_ARRAY_BUFFER, g.createBuffer()); g.bufferData(g.ELEMENT_ARRAY_BUFFER, new Uint16Array(index), g.STATIC_DRAW); g.bindVertexArray(null)
  const gone = new Float32Array(ROWS); let flying = false

  /** `time`: seconds since the first strip began to move. Gives how much light enters the cassette (0 to 1), and whether all of them are in. */
  function fly(time) {
    let light = 0, last = true, o = 0; flying = false
    for (let r = 0; r < ROWS; r++) {
      const way = ways[r], t = (time - (ROWS - 1 - r) * APART) / FLIGHT, k = Math.min(1, Math.max(0, t)), run = (2 * L + way.long) - L, head = L + run * k ** 2.1 * (1.12 - .12 * k); gone[r] = t > 0 ? 1 : 0; if (t < 1) last = false; const here = t > 0 && t < 1; if (here) flying = true
      if (here && head > L + way.long * .8) light = Math.max(light, 1 - Math.max(0, k - .93) / .07)
      for (let i = 0; i <= N; i++) {
        const u = i / N, s = head - u * L, p = here ? way.at(Math.max(0, s)) : [0, -900, 0], q = here ? way.at(Math.max(0, s) + .6) : p, before = here ? way.at(Math.max(0, s) - .6) : p, air = smooth((s - L) / way.long)
        const ahead = unit(add(q, before, -1)); let across = [0, 1, 2].map(j => mix([0, 1, 0][j], -T.x[j], air)); across = add(across, ahead, -(across[0] * ahead[0] + across[1] * ahead[1] + across[2] * ahead[2])); across = unit(across)
        const face = cross(ahead, across), wave = air * (1 - air) * 4 * .5 * Math.sin(s * .16 + time * 5 + r), P = add(p, face, wave), shade = .55 + .45 * Math.abs(face[2])
        for (const v of [0, 1]) { const e = add(P, across, (v ? -.5 : .5) * high); data.set([e[0], e[1], e[2], u, v, r, mix(1, shade, air)], o); o += 7 }
      }
    }
    g.bindBuffer(g.ARRAY_BUFFER, buffer); g.bufferSubData(g.ARRAY_BUFFER, 0, data); return { light, last }
  }
  /** Between the passes of the night: in the water, in the halo, then in the picture. */
  function between(what, all, sheet, done) {
    if (!flying) return; g.enable(g.BLEND); g.blendFuncSeparate(g.SRC_ALPHA, g.ONE_MINUS_SRC_ALPHA, g.ONE, g.ONE_MINUS_SRC_ALPHA); n.use(n.P.fly, { ...all, SHEET: sheet, DONE: done, FLIP: what === 'mirror' ? -1 : 1, FINAL: what === 'main' ? 1 : 0, GLOW1: 1 }); g.bindVertexArray(vao); g.drawElements(g.TRIANGLES, index.length, g.UNSIGNED_SHORT, 0); g.bindVertexArray(null); g.disable(g.BLEND)
  }
  return { fly, between, gone, rest() { gone.fill(0); flying = false } }
}
