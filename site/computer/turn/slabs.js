// slabs.js: flat things with a thickness, in WebGL 2. A sheet, discs, leaves, letters, all parallel, each lit from one side and casting a soft shadow on what
// lies under it; still water below gives them back.
//   const scene = slabs(canvas, { things, art })            null without WebGL 2
//   scene.size(width, height, dots); scene.draw(pose); scene.spot(thing, [x, y]) → where that point is, in pixels of the canvas
// A thing: { outline, hole, letters, behind, own, t, round, colour, side, art, back, rear, gloss, cast }; letters `behind` lie under its foot and are read from the other side, `own`: with the colours of their drawing. Lengths are those of the page (1 = one pixel of it), y goes up, z towards the reader.

const { PI, sin, cos, tan, min, max, hypot, round } = Math, MOST = 64, CELLS = 24
const line = c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4
export const rgb = hex => [1, 3, 5].map(i => line(parseInt(hex.slice(i, i + 2), 16) / 255))

// ---- the solids: rings of points along the outline, from the foot to the top, the edges rounded
function solid(thing, id, out) {
  const { outline, hole, t, round: r = 1, colour, side, art, back, rear } = thing, front = rgb(colour), edge = rgb(side ?? colour), under = rear ? rgb(rear) : edge, top = min(r, t * .92), foot = min(r, t * .3), steps = r > 4 ? 5 : 3
  const rings = []
  for (let k = 0; k <= 2; k++) { const a = -PI / 2 + PI / 2 * k / 2; rings.push([foot * (1 - cos(a)), foot * (1 + sin(a)), cos(a), sin(a), edge]) }
  for (let k = 0; k <= steps; k++) { const a = PI / 2 * k / steps; rings.push([top * (1 - cos(a)), t - top * (1 - sin(a)), cos(a), sin(a), a > .5 ? front : edge]) }
  const start = out.count, uv = (x, y, place) => place ? [place[0] + (x / place[4] + .5) * (place[2] - place[0]), place[1] + (.5 - y / place[5]) * (place[3] - place[1])] : [-1, -1]
  const add = (x, y, z, nx, ny, nz, c, place) => { out.v.push(x, y, z, nx, ny, nz, ...uv(x, y, place), id, ...c); return out.count++ }
  const wall = (points, turned) => {
    const n = points.length, first = out.count
    const normals = points.map((_, i) => { const [ax, ay] = points[(i + n - 1) % n], [bx, by] = points[(i + 1) % n], l = hypot(bx - ax, by - ay) || 1; return [(by - ay) / l * turned, (ax - bx) / l * turned] })
    for (const [inset, z, flat, up, c] of rings) points.forEach(([x, y], i) => add(x - normals[i][0] * inset, y - normals[i][1] * inset, z, normals[i][0] * flat, normals[i][1] * flat, up, c, null))
    for (let k = 0; k + 1 < rings.length; k++) for (let i = 0; i < n; i++) {
      const a = first + k * n + i, b = first + k * n + (i + 1) % n, c = a + n, d = b + n
      turned > 0 ? out.i.push(a, b, d, a, d, c) : out.i.push(a, d, b, a, c, d)
    }
    return [first, first + (rings.length - 1) * n, n]
  }
  const [low, high, n] = wall(outline, 1)
  if (hole) {
    const [low2, high2] = wall(hole, -1)
    for (let i = 0; i < n; i++) { const j = (i + 1) % n; out.i.push(high + i, high + j, high2 + j, high + i, high2 + j, high2 + i, low + i, low2 + j, low + j, low + i, low2 + i, low2 + j) }
    return
  }
  const middle = outline.reduce(([a, b], [x, y]) => [a + x / n, b + y / n], [0, 0]), at = [...middle]
  const cap = (z, up, c, place, ring) => { // a fan from the middle, with points of its own: the face is flat to the edge of its rounding
    const base = out.count; add(at[0], at[1], z, 0, 0, up, c, place)
    for (let i = 0; i < n; i++) { const o = (ring + i) * 12; add(out.v[o], out.v[o + 1], z, 0, 0, up, c, place) }
    for (let i = 0; i < n; i++) { const a = base + 1 + i, b = base + 1 + (i + 1) % n; up > 0 ? out.i.push(base, a, b) : out.i.push(base, b, a) }
  }
  cap(t, 1, front, art, high); cap(0, -1, under, Array.isArray(back) ? back : null, low)
}
// Letters: the same drawing, laid as many times as it takes to be thick.
function letters(thing, id, out) {
  const { letters: [u0, v0, u1, v1, w, h], t, colour, side, behind } = thing, many = t ? max(2, round(t * 1.5)) : 1, front = rgb(colour), edge = rgb(side ?? colour)
  if (behind) {
    const base = out.count; for (const [x, y, u, v] of [[-w / 2, -h / 2, u1, v1], [w / 2, -h / 2, u0, v1], [w / 2, h / 2, u0, v0], [-w / 2, h / 2, u1, v0]]) { out.v.push(x, y, -.6, 0, 0, -1, u, v, id, ...front); out.count++ }
    out.i.push(base, base + 2, base + 1, base, base + 3, base + 2); return
  }
  for (let k = 0; k < many; k++) {
    const z = many > 1 ? t * k / (many - 1) : 0, c = k === many - 1 ? front : edge, base = out.count
    for (const [x, y, u, v] of [[-w / 2, -h / 2, u0, v1], [w / 2, -h / 2, u1, v1], [w / 2, h / 2, u1, v0], [-w / 2, h / 2, u0, v0]]) { out.v.push(x, y, z, 0, 0, 1, u, v, id, ...c); out.count++ }
    out.i.push(base, base + 1, base + 2, base, base + 2, base + 3)
  }
}

// ---- the shaders
const HEAD = `#version 300 es
precision highp float;precision highp int;`
const POINTS = `${HEAD}
layout(location=0) in vec3 p;layout(location=1) in vec3 n;layout(location=2) in vec2 uv;layout(location=3) in float id;layout(location=4) in vec3 tint;
uniform vec4 place[${MOST}];uniform vec4 grow[${MOST}];uniform mat4 model,view;
out vec3 P,W,N,C;out vec2 T;flat out int me;
void main(){me=int(id+.5);vec4 a=place[me];float s=grow[me].x,c=cos(a.w),d=sin(a.w);mat2 r=mat2(c,d,-d,c);
  P=vec3(r*(p.xy*s)+a.xy,a.z+p.z*s);N=mat3(model)*vec3(r*n.xy,n.z);vec4 w=model*vec4(P,1.);W=w.xyz;C=tint;T=uv;gl_Position=view*w;if(s<.01)gl_Position=vec4(2.,2.,2.,1.);}`
// (what is over a point: the shape of each thing above it, brought down along the light, blurred by how far it stands)
const LIT = `
uniform vec4 place[${MOST}];uniform vec4 grow[${MOST}];uniform vec4 veil[${MOST}];uniform int who[32];uniform vec3 key,lamp,eye,back;uniform vec2 sheet;uniform highp usampler2D grid;uniform sampler2D art;uniform float level;
in vec3 P,W,N,C;in vec2 T;flat in int me;out vec4 o;
float box(vec2 q,vec2 h,float r){q=abs(q)-h+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
vec2 over(){float k=1.,s=1.;vec2 slant=lamp.xy/max(lamp.z,.16);uint near=texelFetch(grid,ivec2(clamp((P.xy/sheet+.5)*${CELLS}.,0.,${CELLS - 1}.)),0).r;
  for(int turns=0;turns<32&&near!=0u;turns++){int i=who[int(floatBitsToUint(float(near&(~near+1u)))>>23u)-127];near&=near-1u;
    float g=grow[i].x;if(i==me||g<.02)continue;vec4 a=place[i];float tall=grow[i].y;if(a.z+tall<=P.z+.6)continue;
    float gap=max(a.z-P.z,0.)+tall*.5,c=cos(a.w),d=sin(a.w);mat2 r=mat2(c,-d,d,c);vec2 q=P.xy-a.xy,h=veil[i].xy*g;float e=veil[i].z*g,w=1.6+gap*.24,v=5.+gap*.75;
    if(lamp.z>0.)k*=1.-veil[i].w*(1.-smoothstep(-w,w,box(r*(q+slant*gap),h,e)));
    s*=1.-veil[i].w*.6*exp(-gap*.018)*(1.-smoothstep(-v*.7,v,box(r*q,h,e)));}
  return vec2(k,s);}
vec3 shine(vec3 base,vec3 n,float gloss,vec2 s){vec3 v=normalize(eye-W),h=normalize(key+v);float d=max(dot(n,key),0.)*s.x,f=pow(1.-max(dot(n,v),0.),4.);
  vec3 sky=mix(vec3(.16,.19,.20),vec3(.47,.48,.47),n.y*.5+.5)+vec3(.10,.085,.07)*max(n.z,0.);
  vec3 side=vec3(.13,.17,.18)*max(dot(n,normalize(vec3(-.9,.2,.3))),0.)+vec3(.20,.16,.11)*max(dot(n,normalize(vec3(.95,.1,.2))),0.);
  vec3 c=base*(sky*s.y*.86+side*s.y+vec3(1.06,1.01,.94)*d*.86);
  c+=(vec3(1.,.96,.9)*pow(max(dot(n,h),0.),70.)*s.x*(gloss*.9)+vec3(.30,.55,.62)*f*(.10+.30*gloss)*s.y);
  return c;}
vec3 tone(vec3 c){c=mix(c,1.-exp((.8-c)/.2)*.2,step(.8,c));return mix(c*12.92,1.055*pow(max(c,1e-5),vec3(1./2.4))-.055,step(.0031308,c));}`
const SOLID = `${HEAD}${LIT}
void main(){if(W.y<level)discard;vec3 base=T.x>=0.?texture(art,T).rgb:C;vec3 n=normalize(N);o=vec4(tone(shine(base,n,grow[me].z,dot(n,back)>.5?vec2(1.):over())),1.);}`
const INK = `${HEAD}${LIT}
void main(){vec4 m=texture(art,T);float a=m.a,own=grow[me].z;a=own>.5?a:clamp((a-.5)/max(fwidth(a),.001)+.5,0.,1.);a*=1.-grow[me].w;if(a<.02||W.y<level)discard;o=vec4(tone(shine(own>.5?m.rgb:C,normalize(N),0.,vec2(1.))),a);}`
const WHOLE = `${HEAD}
out vec2 S;void main(){S=vec2(gl_VertexID&1,gl_VertexID>>1)*2.;gl_Position=vec4(S*2.-1.,0.,1.);S*=1.;}`
const NIGHT = `${HEAD}
uniform sampler2D mirror;uniform vec3 eye,heart;uniform vec4 lens;uniform vec2 dots;uniform float level,time,lean,glow;uniform vec3 ring;uniform vec4 room;in vec2 S;out vec4 o;
float grain(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}
vec2 slope(vec2 p,float t){vec2 g=vec2(0.);float a=1.,f=1.;vec2 d=vec2(.8,.6);
  for(int i=0;i<6;i++){float w=dot(p*f+g*.35,d)+t*(.55+.22*float(i));g+=d*cos(w)*a;f*=1.72;a*=.62;d=mat2(.36,.93,-.93,.36)*d;}return g;}
void main(){vec2 q=(S*2.-1.-lens.zw)*lens.xy;float c=cos(lean),d=sin(lean);vec3 ray=normalize(vec3(q.x,q.y*c-d,-q.y*d-c));
  vec3 far=vec3(.0166,.0560,.0690),deep=vec3(.0021,.0080,.0110);
  vec2 z=(S-heart.xy)*vec2(dots.x/dots.y,1.);float halo=exp(-dot(z,z)*heart.z);
  float up=clamp(ray.y*3.4,0.,1.);vec3 sky=mix(far,deep,pow(up,.62))+vec3(.012,.036,.043)*halo*glow;vec3 col=sky;
  if(ray.y<-.0005){float t=(level-eye.y)/ray.y;vec3 hit=eye+ray*t;float near=clamp(2600./t,0.,1.6);
    vec2 g=slope(hit.xz*vec2(.0125,.021),time*.9)*near;if(ring.z>0.){vec2 q=hit.xz-ring.xy;float r=length(q)+1.,l=r-ring.z*300.;g+=q/r*sin(l*.055)*exp(-l*l*.00016)*exp(-ring.z*1.5)*6.*near;}vec2 at=S+vec2(g.x*.0062,g.y*.0105)/room.xy;
    vec4 m=texture(mirror,at);float face=.34+.60*pow(1.-clamp(-ray.y*1.9,0.,1.),2.2);
    vec3 above=mix(far,deep,clamp((-ray.y+g.y*.02)*3.4,0.,1.));vec3 image=mix(above,m.rgb/max(m.a,.001),m.a);
    col=mix(deep*1.4,image,face*mix(1.,.86,clamp(g.y*.5+.5,0.,1.)));
    col=mix(col,sky,smoothstep(9000.,26000.,t));
    vec3 n=normalize(vec3(-g.x*.05,1.,-g.y*.05)),h=normalize(normalize(vec3(.5,.42,-.75))-ray);col+=vec3(.25,.42,.46)*pow(max(dot(n,h),0.),340.)*.5*near;}
  vec3 ground=vec3(.00212,.00802,.01096);float edge=smoothstep(0.,.16,S.y+room.z)*(1.-smoothstep(.80,1.,S.y-room.w));col=mix(ground,col,edge);
  col=mix(col*12.92,1.055*pow(max(col,1e-5),vec3(1./2.4))-.055,step(.0031308,col));o=vec4(col+(grain(gl_FragCoord.xy)-.5)/255.,1.);}`

// ---- matrices, column after column
const times = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[r + 4] * b[c * 4 + 1] + a[r + 8] * b[c * 4 + 2] + a[r + 12] * b[c * 4 + 3]; return o }
const point = (m, [x, y, z]) => [0, 1, 2, 3].map(r => m[r] * x + m[r + 4] * y + m[r + 8] * z + m[r + 12])

export function slabs(canvas, { things, art }) {
  const gl = canvas.getContext('webgl2', { antialias: true, alpha: false, powerPreference: 'high-performance', preserveDrawingBuffer: false }); if (!gl) return null
  const program = (vertex, fragment) => {
    const p = gl.createProgram()
    for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) { const s = gl.createShader(kind); gl.shaderSource(s, text); gl.compileShader(s); gl.attachShader(p, s); p['log' + kind] = s }
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error([gl.getProgramInfoLog(p), gl.getShaderInfoLog(p['log' + gl.VERTEX_SHADER]), gl.getShaderInfoLog(p['log' + gl.FRAGMENT_SHADER])].join('\n'))
    const at = {}; return { p, at: name => at[name] ??= gl.getUniformLocation(p, name) }
  }
  const solids = program(POINTS, SOLID), inks = program(POINTS, INK), night = program(WHOLE, NIGHT)
  const mesh = build => {
    const out = { v: [], i: [], count: 0 }; things.forEach((thing, id) => { if (build === solid ? !thing.letters : thing.letters && !!thing.behind === (build !== letters)) (build === solid ? solid : letters)(thing, id, out) })
    const vao = gl.createVertexArray(); gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(out.v), gl.STATIC_DRAW)
    let at = 0; [3, 3, 2, 1, 3].forEach((size, i) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, size, gl.FLOAT, false, 48, at * 4); at += size })
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(out.i), gl.STATIC_DRAW); return { vao, many: out.i.length }
  }
  const body = mesh(solid), ink = mesh(letters), rear = mesh(null), none = gl.createVertexArray()
  const texture = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, texture); gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, art); gl.generateMipmap(gl.TEXTURE_2D)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); const sharp = gl.getExtension('EXT_texture_filter_anisotropic'); if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, min(8, gl.getParameter(sharp.MAX_TEXTURE_MAX_ANISOTROPY_EXT)))
  for (const wrap of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, wrap, gl.CLAMP_TO_EDGE)
  // the picture the water gives back: half as fine, the ripples blur it
  const mirror = gl.createTexture(), depth = gl.createRenderbuffer(), pool = gl.createFramebuffer(); let low = [1, 1]
  const cast = new Float32Array(MOST * 4), place = new Float32Array(MOST * 4), grow = new Float32Array(MOST * 4); things.forEach((thing, i) => cast.set(thing.cast ?? [0, 0, 0, 0], i * 4))
  const casters = things.flatMap((thing, i) => thing.cast?.[3] ? [i] : []).slice(0, 32), who = new Int32Array(32), cells = new Uint32Array(CELLS * CELLS), sheet = things[0].outline.reduce(([w, h], [x, y]) => [max(w, x * 2), max(h, y * 2)], [1, 1]); who.set(casters)
  const grid = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, grid); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R32UI, CELLS, CELLS); for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, gl.NEAREST)
  /** Which things can darken which cells: their shape and its blur, from the thing itself to the farthest place where its shadow falls. */
  const sort = lamp => {
    cells.fill(0); const sx = lamp[0] / max(lamp[2], .16), sy = lamp[1] / max(lamp[2], .16)
    casters.forEach((i, bit) => {
      const x = place[i * 4], y = place[i * 4 + 1], z = place[i * 4 + 2], s = grow[i * 4], tall = grow[i * 4 + 1], far = z + tall / 2, r = max(cast[i * 4], cast[i * 4 + 1], cast[i * 4 + 2]) * s * 1.2, w = r + 1.6 + far * .24, v = r + 5 + min(far, 200) * .75; if (s < .02) return
      const from = (p, slope) => min(p - v, p - w, p - slope * far - w), to = (p, slope) => max(p + v, p + w, p - slope * far + w), cell = (p, whole) => min(CELLS - 1, max(0, Math.floor((p / whole + .5) * CELLS)))
      for (let cy = cell(from(y, sy), sheet[1]), y1 = cell(to(y, sy), sheet[1]); cy <= y1; cy++) for (let cx = cell(from(x, sx), sheet[0]), x1 = cell(to(x, sx), sheet[0]); cx <= x1; cx++) cells[cy * CELLS + cx] |= 1 << bit
    })
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, grid); gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, CELLS, CELLS, gl.RED_INTEGER, gl.UNSIGNED_INT, cells); gl.activeTexture(gl.TEXTURE0)
  }
  const KEY = (([x, y, z]) => { const l = hypot(x, y, z); return [x / l, y / l, z / l] })([.16, .56, .81])
  let wide = 1, high = 1, model = null, view = null, pages = null

  function size(w, h, dots) {
    wide = max(1, round(w * dots)); high = max(1, round(h * dots)); if (canvas.width !== wide || canvas.height !== high) { canvas.width = wide; canvas.height = high }
    low = [max(1, wide >> 1), max(1, high >> 1)]; gl.bindTexture(gl.TEXTURE_2D, mirror); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, ...low, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v)
    gl.bindRenderbuffer(gl.RENDERBUFFER, depth); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, ...low)
    gl.bindFramebuffer(gl.FRAMEBUFFER, pool); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, mirror, 0); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth); gl.bindFramebuffer(gl.FRAMEBUFFER, null); pages = [w, h]
  }

  /** pose: { yaw, pitch, roll (degrees), rise, puts: [[x, y, z, turn, scale]…] one for each thing, time, room (for a picture larger than the section, source/still.mjs: how much wider and higher; how much of its foot and of its top does not go into the dark), lens: { wide (degrees, from top to foot), away, up, lean, x, y (where the middle stands, -1 to 1) }, level, glow } */
  function draw({ yaw, pitch, roll = 0, rise = 0, puts, time, lens, level, glow = 1, ring = [0, 0, 0], room = [1, 1, 0, 0] }) {
    const [a, b, c] = [yaw, pitch, roll].map(v => v * PI / 180), [ca, sa, cb, sb, cc, sc] = [cos(a), sin(a), cos(b), sin(b), cos(c), sin(c)]
    const turnY = [ca, 0, -sa, 0, 0, 1, 0, 0, sa, 0, ca, 0, 0, 0, 0, 1], turnX = [1, 0, 0, 0, 0, cb, sb, 0, 0, -sb, cb, 0, 0, 0, 0, 1], turnZ = [cc, sc, 0, 0, -sc, cc, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
    model = times(times(turnX, turnY), turnZ); model[13] += rise
    const half = tan(lens.wide * PI / 360), aspect = wide / high, near = 200, far = 9000, l = lens.lean * PI / 180, [cl, sl] = [cos(l), sin(l)]
    const eye = [0, lens.up, lens.away], look = [1, 0, 0, 0, 0, cl, sl, 0, 0, -sl, cl, 0, 0, -cl * eye[1] + sl * eye[2], -sl * eye[1] - cl * eye[2], 1]
    const shape = [1 / (half * aspect), 0, 0, 0, 0, 1 / half, 0, 0, -lens.x, -lens.y, (far + near) / (near - far), -1, 0, 0, 2 * far * near / (near - far), 0]
    view = times(shape, look)
    things.forEach((thing, i) => { const [x, y, z, turn, s, gone = 0] = puts[i]; place.set([x, y, z, turn], i * 4); grow.set([s, (thing.t ?? 0) * s, thing.own ? 1 : thing.gloss ?? 0, gone], i * 4) })
    const lamp = [0, 1, 2].map(k => model[k * 4] * KEY[0] + model[k * 4 + 1] * KEY[1] + model[k * 4 + 2] * KEY[2])
    sort(lamp)
    const pass = (view, turned) => {
      gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE); gl.frontFace(turned ? gl.CW : gl.CCW)
      for (const [{ p, at }, { vao, many }, flat, soft] of [[solids, body, false], [inks, ink, true], [inks, rear, true, true]]) {
        if (!many) continue; gl.useProgram(p); gl.bindVertexArray(vao)
        gl.uniform4fv(at('place'), place); gl.uniform4fv(at('grow'), grow); gl.uniform4fv(at('veil'), cast); gl.uniform1iv(at('who'), who); gl.uniform2fv(at('sheet'), sheet); gl.uniform1i(at('grid'), 1); gl.uniformMatrix4fv(at('model'), false, model); gl.uniformMatrix4fv(at('view'), false, view)
        gl.uniform3fv(at('key'), KEY); gl.uniform3fv(at('lamp'), lamp); gl.uniform3fv(at('eye'), eye); gl.uniform1f(at('level'), turned ? level - 4 : level); gl.uniform3f(at('back'), -model[8], -model[9], -model[10]); gl.uniform1i(at('art'), 0); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, texture)
        if (flat) { gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(-1, -4); if (!soft) gl.enable(gl.SAMPLE_ALPHA_TO_COVERAGE); if (turned || soft) { gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA) } }
        gl.drawElements(gl.TRIANGLES, many, gl.UNSIGNED_INT, 0); gl.disable(gl.SAMPLE_ALPHA_TO_COVERAGE); gl.disable(gl.BLEND); gl.disable(gl.POLYGON_OFFSET_FILL)
      }
    }
    const under = [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 2 * level, 0, 1]
    gl.bindFramebuffer(gl.FRAMEBUFFER, pool); gl.viewport(0, 0, ...low); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); pass(times(view, under), true)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, wide, high); gl.clear(gl.DEPTH_BUFFER_BIT); gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE)
    const middle = point(view, point(model, [0, 0, 0])), n = night.at; gl.useProgram(night.p); gl.bindVertexArray(none); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, mirror); gl.uniform1i(n('mirror'), 0)
    gl.uniform3fv(n('eye'), eye); gl.uniform3f(n('heart'), middle[0] / middle[3] / 2 + .5, middle[1] / middle[3] / 2 + .5, 3.2 * room[1] ** 2); gl.uniform4f(n('room'), ...room); gl.uniform4f(n('lens'), half * aspect, half, lens.x, lens.y); gl.uniform2f(n('dots'), wide, high)
    gl.uniform1f(n('level'), level); gl.uniform1f(n('time'), time); gl.uniform1f(n('lean'), l); gl.uniform1f(n('glow'), glow); gl.uniform3fv(n('ring'), ring); gl.drawArrays(gl.TRIANGLES, 0, 3)
    pass(view, false)
  }
  /** Where a point of a thing is now, in pixels of the canvas; `z`: over its foot. */
  function spot(i, [x, y, z = 0]) { const [px, py, pz, , s] = place.subarray(i * 4, i * 4 + 4).length ? [place[i * 4], place[i * 4 + 1], place[i * 4 + 2], 0, grow[i * 4]] : [0, 0, 0, 0, 1], c = point(view, point(model, [px + x * s, py + y * s, pz + z * s])); return [(c[0] / c[3] / 2 + .5) * pages[0], (.5 - c[1] / c[3] / 2) * pages[1]] }
  /** Where a point of the sheet is then, over its foot by z. */
  function where(x, y, z) { const c = point(view, point(model, [x, y, z])); return [(c[0] / c[3] / 2 + .5) * pages[0], (.5 - c[1] / c[3] / 2) * pages[1]] }
  /** The same point in the world: the water is at `level`. */
  const there = (x, y, z) => point(model, [x, y, z]).slice(0, 3)
  const free = () => { gl.getExtension('WEBGL_lose_context')?.loseContext(); canvas.width = canvas.height = 1 }
  return { gl, size, draw, free, spot, where, there, triangles: (body.many + ink.many + rear.many) / 3 }
}
