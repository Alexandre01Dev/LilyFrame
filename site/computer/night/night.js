// night.js: the night and the water of the computer (../glsl.js, the same formulas, the same water), for the scenes under it.
// What stands on the water was drawn beforehand, once for each lamp (source/trace.js). Here the lamps are lit with the colours of the moment: a film on the cloth
// really lights the planks, the leaves and the water, and a picture costs the card very little. Only the water is computed each time.
//
//   const n = await night(canvas, view, folder, { lamps, words })      null without WebGL 2
//   n.size(width, height, dots)            the canvas, in pixels of the page
//   n.picture(source)                      what the lit rectangle shows (a canvas), when it has changed
//   n.draw({ time, lights, … })
//   n.place([x, y, z])                     where a point of the world is, in pixels of the page
import { axes, dot, look, square } from './sums.js'
const HEAD = `#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
`
const NOISE = `
float h1(vec2 p){vec3 q=fract(vec3(p.xyx)*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float vn(vec2 p){vec2 i=floor(p),f=p-i;f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(h1(i),h1(i+vec2(1,0)),f.x),mix(h1(i+vec2(0,1)),h1(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){return .5*vn(p)+.25*vn(p*2.03+7.1)+.125*vn(p*4.1+3.7)+.0625*vn(p*8.3+1.3);}
`
export const VIEW = `
uniform vec3 FIT;       // from a pixel of the page to one of the set: where it begins (xy), how large it is (z)
uniform vec2 SIZE;      // the canvas, in pixels of the page
uniform vec3 EYE;uniform vec4 CAM; // CAM: focal length, middle, lean
uniform mat4 SC;uniform vec2 HP;   // the world to the frame of the lit rectangle (it lies in z = 0 and shines towards +z); half its size
uniform sampler2D PIC;uniform float GLOW,TIME,KEY,ROUND;
vec3 ray(vec2 x){vec3 d=vec3((x.x-CAM.y)/CAM.x,(CAM.z-x.y)/CAM.x,-1.);float c=cos(CAM.w),s=sin(CAM.w);return normalize(vec3(d.x,d.y*c+d.z*s,d.z*c-d.y*s));}
vec2 seen(vec3 p){p-=EYE;float c=cos(CAM.w),s=sin(CAM.w);vec3 q=vec3(p.x,p.y*c-p.z*s,p.z*c+p.y*s);return vec2(CAM.y,CAM.z)+vec2(q.x,-q.y)/-q.z*CAM.x;}
vec3 mean(){return textureLod(PIC,vec2(.5),12.).rgb;}
vec3 half0(float s){return textureLod(PIC,vec2(.5+.25*s,.5),float(textureQueryLevels0)-2.).rgb;}
const vec3 MOON=vec3(.503,.503,-.703);
vec3 night(vec3 d){float e=max(d.y,0.),m=max(dot(d,MOON),0.);vec3 c=mix(vec3(.0060,.0330,.0420),vec3(.0011,.0050,.0072),1.-exp(-e*13.));return (c*(1.+.45*exp(-e*9.)*smoothstep(-.9,.9,d.x*.8+.15))+vec3(.0042,.0150,.0190)*m*m*m*m*m*m)*mix(1.,.45,smoothstep(-.2,.75,d.z));}
/** The mist between the eye and a point: it hides what is far, and carries a little of the lamp's light. */
uniform vec4 MIST; // the point it takes for the lamp, and how much
vec3 air(vec3 c,vec3 p,vec3 avg){vec3 v=p-EYE;float t=length(v);vec3 d=v/t;c=mix(night(vec3(d.x,abs(d.y)*.5,d.z)),c,exp(-max(t-120.,0.)*.00042));
vec3 q=EYE-MIST.xyz;float b=dot(d,q),s=inversesqrt(max(dot(q,q)-b*b,0.)+260.);float g=s*(atan((t+b)*s)-atan(b*s));vec3 w=normalize(q-d*b);return c+avg*g*g*GLOW*MIST.w*(.35+.9*max(dot(w,vec3(SC[0].z,SC[1].z,SC[2].z)),0.));}
vec3 film(vec3 c){return 1.-exp(-c*1.05);}
vec3 enc(vec3 c){c=max(c,0.);return mix(1.055*pow(c,vec3(.41667))-.055,c*12.92,lessThan(c,vec3(.0031308)));}
vec3 held(vec3 e){return e*KEY*pow(max(dot(e,vec3(.3,.55,.15)),1e-5),-.22);}
float corner(vec2 p,vec2 h,float r){vec2 q=abs(p)-h+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
/** What the lit rectangle shows along a ray, and how much of the pixel it fills. */
vec4 shown(vec3 o,vec3 d,out float t){vec3 a=(SC*vec4(o,1.)).xyz,l=mat3(SC)*d;t=-a.z/l.z;vec2 q=a.xy+l.xy*t;float s=corner(q,HP,ROUND),w=max(fwidth(s),1e-4);float k=t>0.&&a.z>0.?clamp(.5-s/w,0.,1.):0.;vec2 u=vec2(q.x,-q.y)/HP*.5+.5;return vec4(texture(PIC,clamp(u,0.,1.),-.4).rgb,k);}
`.replace('float(textureQueryLevels0)-2.', 'LEVELS-2.')
const FULL = HEAD + `out vec2 uv;void main(){vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);uv=p*.5+.5;gl_Position=vec4(p,1.,1.);}`
/** What stands there, in the light of the moment. `A`: its colour; `T`, `U`: what each lamp gives it. */
const SET = `
uniform sampler2D A,T,U,WORDS;uniform vec2 FRAME;uniform vec3 L2,L3,L4,DARK;uniform mat3 PUT[4];uniform vec4 CUT[4],INKS;uniform int PUTS;
vec3 level(vec3 v){return (exp(v*9.392745)-1.)/3000.;} // log(1 + 3000 x 4)
vec4 standing(vec2 x,bool words){vec2 u=x/FRAME;if(u.x<0.||u.x>1.||u.y<0.||u.y>1.)return vec4(0);vec4 a=texture(A,u);if(a.a<.004)return vec4(0);vec3 c=pow(a.rgb/a.a,vec3(2.2)),t=level(texture(T,u).rgb),k=level(texture(U,u).rgb);
  if(words)for(int i=0;i<PUTS;i++){vec3 h=PUT[i]*vec3(x,1.);vec2 q=h.xy/h.z;if(all(greaterThan(q,vec2(0)))&&all(lessThan(q,vec2(1)))){vec4 ink=texture(WORDS,mix(CUT[i].xy,CUT[i].zw,q));c=mix(c,ink.rgb/max(ink.a,.001)*.9*INKS[i],ink.a*.94);}}
  vec3 e=PAIR+L2*t.z+L3*k.g+L4*k.b;return vec4(c*(held(e)+DARK*k.r),a.a);}
`
const pair = '(half0(-1.)*t.x+half0(1.)*t.y)*GLOW', single = 'L0*t.x+L1*t.y'
/** The upside-down picture that still water would give back. */
const MIRROR_F = (head, set) => head + `in vec2 uv;out vec4 color;void main(){vec2 x=FIT.xy+vec2(uv.x,1.-uv.y)*SIZE*FIT.z;vec3 d=ray(x);vec4 c=vec4(0);if(d.y<0.){vec3 o=vec3(EYE.x,-EYE.y,EYE.z);d.y=-d.y;float t;vec4 p=shown(o,d,t);float up=o.y+d.y*t;p.a*=step(0.,up);c=vec4(p.rgb*GLOW*p.a,p.a);
  vec4 s=${set};c=mix(c,vec4(s.rgb,1.),s.a);}color=vec4(min(c.rgb,1.),c.a);}`
const WATER = `
uniform sampler2D REF;uniform vec4 RING[8];uniform float PLANE,LIVE;
vec3 edgeF(vec3 a,vec3 b){float x=dot(a,b),y=abs(x),v=(.8543985+(.4965155+.0145206*y)*y)/(3.417594+(4.1616724+y)*y);return cross(a,b)*(x>0.?v:.5*inversesqrt(max(1.-x*x,1e-7))-v);}
vec3 lampAt(vec3 p){vec3 a=normalize(vec3(-HP.x,-HP.y,0)-p),b=normalize(vec3(HP.x,-HP.y,0)-p),c=normalize(vec3(HP.x,HP.y,0)-p),d=normalize(vec3(-HP.x,HP.y,0)-p);return edgeF(b,a)+edgeF(c,b)+edgeF(d,c)+edgeF(a,d);}
float received(vec3 F,vec3 n){float l=length(F);return max(0.,(l*l+dot(F,n))/(l+1.));}
float swell(vec2 p){float t=TIME;return vn(p*vec2(.042,.105)+vec2(t*.10,t*.23))*.9+.42*vn(p*vec2(.10,.27)+vec2(-t*.21,t*.34)+7.)+.17*vn(p*vec2(.24,.66)+vec2(t*.3,-t*.52)+19.);}
vec3 water(vec3 P,vec3 avg){
  vec3 v=EYE-P;float dist=length(v);v/=dist;float far=1./(1.+dist*dist*5e-6);
  float e=.7,h=swell(P.xz);vec2 g=vec2(swell(P.xz+vec2(e,0))-h,swell(P.xz+vec2(0,e))-h)/e*vec2(1.0,.95)*far;float crest=0.;
  for(int i=0;i<8;i++){float a=TIME-RING[i].z;if(RING[i].w<=0.||a<0.||a>6.)continue;vec2 q=P.xz-RING[i].xy;float r=length(q)+1e-3,l=r-a*15.;float A=RING[i].w*exp(-l*l*.05)*exp(-a*.8)*smoothstep(0.,3.,r);g+=q/r*A*sin(l*1.25)*.16;crest+=A;}
  vec3 n=normalize(vec3(-g.x,1.,-g.y));float j=h1(gl_FragCoord.xy+fract(TIME)*61.*LIVE);vec4 c=vec4(0);float rowdy=.016+.014*smoothstep(300.,60.,dist);
  for(int i=0;i<8;i++){float k=(float(i)+j)/8.*2.-1.;k*=abs(k)*.6+.4;vec3 r=reflect(-v,normalize(vec3(-g.x+rowdy*.35*sin(float(i)*2.4+j*6.3),1.,-g.y+rowdy*k*1.5)));r.y=abs(r.y)+1e-3;
    float z=PLANE;if(P.z<PLANE+6.)z=P.z-26.;if(r.z<-.02){float t=(z-P.z)/r.z;vec3 hit=P+r*t;vec2 u=(seen(vec3(hit.x,-hit.y,hit.z))-FIT.xy)/(SIZE*FIT.z);if(u.x>0.&&u.x<1.&&u.y>0.&&u.y<1.)c+=textureLod(REF,vec2(u.x,1.-u.y),clamp(log2(dist*.004+1.),0.,2.))*smoothstep(1.,.97,u.y)*smoothstep(0.,.02,u.x)*smoothstep(1.,.98,u.x);}}
  c*=.125;c.rgb*=1.+2.*c.rgb;{vec3 r=reflect(-v,n);r.y=abs(r.y)+1e-3;c.rgb+=night(r)*(1.-c.a);}
  float cosv=max(dot(v,n),0.),fr=.02+.98*pow(1.-cosv,5.);fr=pow(fr,.52);
  vec3 deep=mix(vec3(.0030,.0118,.0152),vec3(.0052,.0240,.0300),smoothstep(100.,900.,dist));
  vec3 sp=(SC*vec4(P,1.)).xyz;float lit=received(lampAt(sp),mat3(SC)*vec3(0,1,0))*smoothstep(0.,4.,sp.z);
  vec3 k=deep+avg*GLOW*lit*vec3(.020,.050,.050)+c.rgb*fr+(avg*GLOW*.05+vec3(.004,.012,.014))*crest*.35;return film(air(k,P,avg));}
vec3 bank(vec3 d,vec3 avg){vec3 c=night(d);float x=atan(d.x,-d.z)*9.,bank=.022+.055*fbm(vec2(x*.55+4.,2.))+.012*vn(vec2(x*4.,9.))+.004*vn(vec2(x*17.,3.));
c*=1.-.34*smoothstep(.014,-.016,d.y-bank)*smoothstep(-.012,.030,d.y);c*=1.+.22*(fbm(vec2(x*.5+TIME*.012,d.y*30.))-.45)*exp(-abs(d.y)*18.);return film(air(c,EYE+d*4000.,avg));}
`
const MAIN_F = (head, set) => head + WATER + `
in vec2 uv;out vec4 color;uniform sampler2D HALO;uniform vec4 FLY[4];uniform vec3 FLYC;uniform vec2 ENDS;uniform vec3 GROUND;uniform float BLOOM;
void main(){vec2 at=vec2(uv.x,1.-uv.y)*SIZE,x=FIT.xy+at*FIT.z;vec3 d=ray(x),avg=mean();float t;vec4 p=shown(EYE,d,t);float tw=d.y<-1e-4?-EYE.y/d.y:1e6;
  vec4 s=${set};vec3 lit=film(s.rgb),c=lit;
  if(s.a<1.){
    c=vec3(0);if(t>=tw||p.a<1.)c=d.y<-1e-4?water(EYE+d*tw,avg):bank(d,avg);
    if(t<tw)c=mix(c,p.rgb*min(GLOW,1.)*.97,p.a);
    c=mix(c,lit,s.a);
  }
  c+=textureLod(HALO,uv,0.).rgb*BLOOM*(t<tw?1.-.86*p.a*(1.-s.a):1.);
  for(int i=0;i<4;i++)if(FLY[i].w>0.){float r=length(at-FLY[i].xy)/FLY[i].z;c+=FLYC*FLY[i].w*(1.4*exp(-r*r*5.)+.055*exp(-r*.75));}
  vec2 q=(uv-.5)*vec2(1.05,1.);c=enc(c)*(1.-.5*dot(q,q));
  c=mix(GROUND,c,smoothstep(0.,ENDS.x,at.y)*smoothstep(0.,ENDS.y,SIZE.y-at.y));
  c+=(h1(gl_FragCoord.xy+fract(TIME*LIVE)*vec2(311.,173.))+h1(gl_FragCoord.yx*1.7+fract(TIME*LIVE*1.3)*91.)-1.)*.0035;color=vec4(max(c,0.),1.);}`
const BLUR_F = HEAD + `in vec2 uv;out vec4 color;uniform sampler2D SRC;uniform vec2 STEP;void main(){vec4 c=texture(SRC,uv)*.2270270;c+=(texture(SRC,uv+STEP*1.3846154)+texture(SRC,uv-STEP*1.3846154))*.3162162;c+=(texture(SRC,uv+STEP*3.2307692)+texture(SRC,uv-STEP*3.2307692))*.0702703;color=c;}`
const GLOW_F = head => head + `in vec2 uv;out vec4 color;void main(){vec2 x=FIT.xy+vec2(uv.x,1.-uv.y)*SIZE*FIT.z;float t;vec4 p=shown(EYE,ray(x),t);color=vec4(p.rgb*GLOW*p.a,1.);}`

/** `width`: no larger than it will be shown. */
const picture = async (url, width) => {
  const r = await fetch(url); if (!r.ok) throw Error('no ' + url); const how = { premultiplyAlpha: 'premultiply', colorSpaceConversion: 'none' }, whole = await createImageBitmap(await r.blob(), how); if (whole.width < width * 1.12) return whole
  const w = Math.round(width), less = await createImageBitmap(whole, { ...how, resizeWidth: w, resizeHeight: Math.round(w * whole.height / whole.width), resizeQuality: 'medium' }); whole.close(); return less
}

/** `live`: instead of drawn pictures, a shader that gives what stands there: { code, uniforms } (../memory/). `puts`: places for words, each four corners in the world, and where they lie in the sheet of words; `ink`: how much lighter than its ground (a light word on a dark thing). */
export async function night(canvas, view, folder, { live = null, name = 'wide', puts = [], levels = [1280, 720], alone = false, more = {}, fine = 9 } = {}) {
  const g = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, powerPreference: 'low-power' }); if (!g) return null
  const wait = g.getExtension('KHR_parallel_shader_compile'), aniso = g.getExtension('EXT_texture_filter_anisotropic'), LEVELS = Math.floor(Math.log2(Math.max(...levels))) + 1
  const files = live ? Promise.resolve(null) : Promise.all(['a', 't', 'u', 'ma', 'mt', 'mu'].map(k => picture(new URL(`${name}-${k}.webp`, folder), view.frame[0] * fine * (k[1] ? .6 : 1))))
  const head = HEAD + `#define LEVELS ${LEVELS}.\n` + NOISE + VIEW, set = live ? live.code : SET.replace('PAIR', alone ? single : pair).replace('uniform vec3 L2', `uniform vec3 ${alone ? 'L0,L1,' : ''}L2`)
  const make = (v, f) => { const id = g.createProgram(), parts = [[g.VERTEX_SHADER, v], [g.FRAGMENT_SHADER, f]].map(([t, s]) => { const o = g.createShader(t); g.shaderSource(o, s); g.compileShader(o); g.attachShader(id, o); return o }); g.linkProgram(id); return { id, parts } }
  const P = { mirror: make(FULL, MIRROR_F(head + set, live ? 'standing(x,true)' : 'standing(x,false)')), main: make(FULL, MAIN_F(head + set, live ? 'standing(x,false)' : 'standing(x,true)')), blur: make(FULL, BLUR_F), glow: make(FULL, GLOW_F(head)), ...Object.fromEntries(Object.entries(more).map(([k, [v, f]]) => [k, make(v ?? FULL, head + f)])) }
  if (wait) for (let i = 0; i < 4000; i++) { if (Object.values(P).every(p => g.getProgramParameter(p.id, wait.COMPLETION_STATUS_KHR))) break; await new Promise(r => setTimeout(r, 8)) }
  const learn = p => { p.want = []; const n = g.getProgramParameter(p.id, g.ACTIVE_UNIFORMS); let unit = 0; for (let i = 0; i < n; i++) { const a = g.getActiveUniform(p.id, i); p.want.push([a.name.replace('[0]', ''), g.getUniformLocation(p.id, a.name), a.type, a.type === g.SAMPLER_2D ? unit++ : 0]) } }
  for (const [k, p] of Object.entries(P)) { if (!g.getProgramParameter(p.id, g.LINK_STATUS)) throw Error(k + ': ' + p.parts.map(o => g.getShaderInfoLog(o)).join('\n')); learn(p) }
  const SET_ = { [g.FLOAT]: (w, v) => typeof v === 'number' ? g.uniform1f(w, v) : g.uniform1fv(w, v), [g.INT]: (w, v) => g.uniform1i(w, v), [g.FLOAT_VEC2]: (w, v) => g.uniform2fv(w, v), [g.FLOAT_VEC3]: (w, v) => g.uniform3fv(w, v), [g.FLOAT_VEC4]: (w, v) => g.uniform4fv(w, v), [g.FLOAT_MAT3]: (w, v) => g.uniformMatrix3fv(w, false, v), [g.FLOAT_MAT4]: (w, v) => g.uniformMatrix4fv(w, false, v) }
  const use = (p, values) => { g.useProgram(p.id); for (const [key, where, type, unit] of p.want) { const v = values[key]; if (v === undefined) throw Error('no value for ' + key); if (type === g.SAMPLER_2D) { g.activeTexture(g.TEXTURE0 + unit); g.bindTexture(g.TEXTURE_2D, v); g.uniform1i(where, unit) } else SET_[type](where, v) } }
  const none = g.createVertexArray(), fill = (p, values) => { g.bindVertexArray(none); use(p, values); g.drawArrays(g.TRIANGLES, 0, 3) }

  const texture = (w, h, format, { mips = false, image = null, sharp = false } = {}) => {
    const t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); g.texStorage2D(g.TEXTURE_2D, mips ? Math.floor(Math.log2(Math.max(w, h))) + 1 : 1, format, w, h)
    if (image) { g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); g.texSubImage2D(g.TEXTURE_2D, 0, 0, 0, g.RGBA, g.UNSIGNED_BYTE, image); if (mips) g.generateMipmap(g.TEXTURE_2D) }
    for (const [k, v] of [[g.TEXTURE_MIN_FILTER, mips ? g.LINEAR_MIPMAP_LINEAR : g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v)
    if (sharp && aniso) g.texParameterf(g.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, 4); return t
  }
  const target = t => { const f = g.createFramebuffer(); g.bindFramebuffer(g.FRAMEBUFFER, f); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, t, 0); return f }
  g.disable(g.DEPTH_TEST); g.disable(g.BLEND)
  const images = await files, maps = images?.map(image => { const t = texture(image.width, image.height, g.RGBA8, { mips: true, image }); image.close(); return t })
  const pic = texture(...levels, g.SRGB8_ALPHA8, { mips: true, sharp: true }), screen = target(pic); let words = texture(4, 4, g.RGBA8)
  g.clearColor(0, 0, 0, 1); g.clear(g.COLOR_BUFFER_BIT); g.bindTexture(g.TEXTURE_2D, pic); g.generateMipmap(g.TEXTURE_2D)

  // the lit rectangle, and the places for words
  const { x: X, z: Z } = axes(view.lamp.turn), C = view.lamp.at, SC = [X[0], 0, Z[0], 0, 0, 1, 0, 0, X[2], 0, Z[2], 0, -dot(X, C), -C[1], -dot(Z, C), 1], HP = view.lamp.half
  const corners = [[-1, 1], [1, 1], [1, -1], [-1, -1]].map(([a, b]) => C.map((c, i) => c + X[i] * a * HP[0] + (i === 1 ? b * HP[1] : 0)))
  let W = 1, H = 1, k = 1, fit = [0, 0, 1], w = 1, h = 1, mirror = null, halo = [], ringAt = 0; const rings = new Float32Array(32), kept = []
  const sheet = (w, h, format, o) => { const t = texture(w, h, format, o), f = target(t); kept.push([t, f]); return { t, f, w, h } }

  const n = {
    g, P, use, fill, texture, target, none, view, corners, SC, HP, screen, pic,
    /** The set covers the canvas; `focus`: which part of it stays in view (0 to 1). */
    size(width, height, dots, focus = [.5, .5]) {
      W = width; H = height; w = Math.max(1, Math.round(W * dots)); h = Math.max(1, Math.round(H * dots)); if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h }
      k = Math.max(W / view.frame[0], H / view.frame[1]); fit = [(view.frame[0] - W / k) * focus[0], (view.frame[1] - H / k) * focus[1], 1 / k]
      for (const [t, f] of kept) { g.deleteTexture(t); g.deleteFramebuffer(f) } kept.length = 0; const s = Math.min(1, .62 * dots); mirror = sheet(Math.max(2, Math.round(W * s)), Math.max(2, Math.round(H * s)), g.SRGB8_ALPHA8, { mips: true }); halo = [0, 1].map(() => sheet(Math.max(2, Math.ceil(W / 8)), Math.max(2, Math.ceil(H / 8)), g.RGBA8)); n.dots = dots
    },
    get fit() { return fit }, get scale() { return k },
    place(p) { const [x, y] = look(view, p); return [(x - fit[0]) * k, (y - fit[1]) * k] },
    /** The picture that shines: a canvas of the size `levels`. */
    picture(source) { g.bindTexture(g.TEXTURE_2D, pic); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); g.pixelStorei(g.UNPACK_FLIP_Y_WEBGL, false); g.texSubImage2D(g.TEXTURE_2D, 0, 0, 0, g.RGBA, g.UNSIGNED_BYTE, source); g.generateMipmap(g.TEXTURE_2D) },
    /** The words that lie on things: one sheet for all of them. */
    words(source) { g.deleteTexture(words); words = texture(source.width, source.height, g.RGBA8, { mips: true, image: source, sharp: true }) },
    ring(x, z, time, strength = 1) { rings.set([x, z, time, strength], ringAt * 4); ringAt = (ringAt + 1) % 8 },
    /** `between(target)`: draws something more, once in the reflection ('mirror') and once in the picture ('main'). */
    draw({ time, glow = 1, lights = [], dark = [.0130, .0215, .0245], key = 11, mist = .35, bloom = .5, round = .01, flies = null, flyc = [1, .66, .3], ends = [90, 90], ground = [.0275, .0863, .1059], liveliness = 1, between = null, more = {} }) {
      const put = puts.map(p => square(p.corners.map(c => look(view, c))).to), cut = puts.flatMap(p => p.cut), L = i => lights[i] ?? [0, 0, 0]
      const all = { FIT: fit, SIZE: [W, H], EYE: view.eye, CAM: [view.focal, ...view.middle, (view.lean ?? 0) * Math.PI / 180], SC, HP, PIC: pic, GLOW: glow, TIME: time, KEY: key, ROUND: round, MIST: [...C, mist], FRAME: view.frame, L0: L(0), L1: L(1), L2: L(2), L3: L(3), L4: L(4), DARK: dark, WORDS: words, PUT: [...put.flat(), ...Array(36).fill(0)].slice(0, 36), CUT: [...cut, ...Array(16).fill(0)].slice(0, 16), PUTS: puts.length, INKS: [0, 1, 2, 3].map(i => puts[i]?.ink ?? 1), RING: rings, PLANE: view.plane, LIVE: liveliness, ...more }
      n.all = all; g.bindFramebuffer(g.FRAMEBUFFER, mirror.f); g.viewport(0, 0, mirror.w, mirror.h); fill(P.mirror, maps ? { ...all, A: maps[3], T: maps[4], U: maps[5] } : all); between?.('mirror', all); g.bindTexture(g.TEXTURE_2D, mirror.t); g.generateMipmap(g.TEXTURE_2D)
      const { w: l, h: m } = halo[0]; g.bindFramebuffer(g.FRAMEBUFFER, halo[0].f); g.viewport(0, 0, l, m); fill(P.glow, all); between?.('halo', all)
      for (const q of [1, 2.4, 4.6]) for (const [i, d] of [[1, [q / l, 0]], [0, [0, q / m]]]) { g.bindFramebuffer(g.FRAMEBUFFER, halo[i].f); fill(P.blur, { SRC: halo[1 - i].t, STEP: d }) }
      g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, w, h); fill(P.main, { ...all, ...(maps ? { A: maps[0], T: maps[1], U: maps[2] } : {}), REF: mirror.t, HALO: halo[0].t, FLY: [...(flies ?? []).flat(), ...Array(16).fill(0)].slice(0, 16), FLYC: flyc, ENDS: ends, GROUND: ground, BLOOM: bloom * .25 }); between?.('main', all)
    },
    free() { for (const t of [...(maps ?? []), pic, words]) g.deleteTexture(t); for (const [t, f] of kept) { g.deleteTexture(t); g.deleteFramebuffer(f) } kept.length = 0; g.getExtension('WEBGL_lose_context')?.loseContext() },
  }
  return n
}
