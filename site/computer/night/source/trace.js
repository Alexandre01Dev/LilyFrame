// trace.js: draws the sets of the scenes under the computer, by following the light. It runs once, here, not in the visitor's page.
// For each lamp it keeps what the set gives back when that lamp alone is lit: the page then only adds them up, with the colours of the moment.
//   const files = await trace(set, { view: 'wide', mirror: false, scale: 1.6, many: 200 })   → { a, t, u }, three pictures (Blob)
//   a: the colour of things, and in its alpha where they are; t: the light of lamps 0, 1, 2; u: that of the night, of lamps 3 and 4
const HEAD = `#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
`
export const NOISE = `
float h1(vec2 p){vec3 q=fract(vec3(p.xyx)*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float vn(vec2 p){vec2 i=floor(p),f=p-i;f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(h1(i),h1(i+vec2(1,0)),f.x),mix(h1(i+vec2(0,1)),h1(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){return .5*vn(p)+.25*vn(p*2.03+7.1)+.125*vn(p*4.1+3.7)+.0625*vn(p*8.3+1.3);}
`
// ---- Shapes, and the things that several sets share.
const SHAPES = `
#define PI 3.14159265
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float box(vec3 p,vec3 h,float r){vec3 q=abs(p)-h+r;return length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.)-r;}
float box2(vec2 p,vec2 h,float r){vec2 q=abs(p)-h+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
float stick(vec3 p,vec3 a,vec3 b,float r){vec3 q=p-a,d=b-a;return length(q-d*clamp(dot(q,d)/dot(d,d),0.,1.))-r;}
float tube(vec3 p,float r,float h,float e){vec2 q=vec2(length(p.xz)-r+e,abs(p.y)-h+e);return min(max(q.x,q.y),0.)+length(max(q,0.))-e;}
vec2 near(vec2 a,vec2 b){return a.x<b.x?a:b;}
/** A leaf on the water: R its radius, a where its cut looks. */
float pad(vec3 p,float R,float a){if(abs(p.y)>2.||dot(p.xz,p.xz)>R*R*1.7)return max(abs(p.y)-1.4,length(p.xz)-R*1.1);p.xz*=rot(a);float r=length(p.xz),t=atan(p.z,p.x),e=R*(1.+.016*sin(t*9.+a*7.)+.010*sin(t*17.+a)),k=r/R;
  float d=max(abs(p.y-.30-.75*pow(min(k,1.1),7.)*(.6+.4*sin(t*3.+a*5.))+.05*sin(t*22.)*k*k)-.11,r-e),w=abs(p.z)*.985-p.x*.17;return max(d,-w)*.62;}
/** A petal: L long, W wide, leaning by f, at one of n places of a round. */
float petals(vec3 p,float n,float off,float L,float W,float f,float cup){float t=atan(p.z,p.x)/(2.*PI)*n-off,k=floor(t+.5),d=1e3;
  for(float s=-1.;s<1.5;s++){float a=(k+s+off)/n*2.*PI,c=cos(a),e=sin(a);vec3 q=vec3(p.x*c+p.z*e,p.y,-p.x*e+p.z*c);float u=(q.x-.25)*cos(f)+q.y*sin(f),b=-(q.x-.25)*sin(f)+q.y*cos(f),v=clamp(u/L,0.,1.);
    float w=W*sqrt(max(sin(PI*pow(v,.72)),0.))*(1.-.25*v);b-=L*.16*v*v-L*.10*v+cup*q.z*q.z/max(W,.1);d=min(d,max(max(abs(b)-.055,abs(q.z)-w),max(-u,u-L)));}
  return d*.55;}
float lotus(vec3 p,float R){float o=length(p-vec3(0,R*.4,0))-R*1.15;if(o>1.)return o;return min(min(petals(p,11.,0.,R,R*.20,.30,.35),petals(p,9.,.36,R*.88,R*.19,.70,.4)),min(petals(p,7.,.1,R*.72,R*.17,1.05,.45),petals(p,5.,.5,R*.5,R*.14,1.32,.5)));}
`
/** Old planks, the same ones as under the computer (../../glsl.js, WOOD_F), asked for one point. */
const WOOD = `
float grainW(vec2 p,float s,float half0,out float crack,out float tone){float bend=(fbm(vec2(p.x*.021+s*17.,p.y*.10+s*5.))-.45)*7.5,knot=0.;
  for(int i=0;i<2;i++){vec2 k=vec2((h1(vec2(s*91.,float(i)))-.5)*1.7*half0,(h1(vec2(float(i)+4.,s*37.))-.5)*6.4);vec2 d=(p-k)*vec2(.28,1.);float l=length(d);bend+=2.1*exp(-l*l*.55)*sign(d.y+.001);knot=max(knot,smoothstep(.75,.2,l));}
  float y=p.y+bend*.62,ring=fract(y*1.55+.35*vn(vec2(p.x*.03,y*.6+s*9.)));float late=smoothstep(.45,.93,ring)*smoothstep(1.,.95,ring);
  float fibre=vn(vec2(p.x*.35+s*40.,y*4.6))*.65+vn(vec2(p.x*.8,y*8.5+s*11.))*.35;
  float line=abs(fract(y*.41+s*3.+.12*vn(vec2(p.x*.09,s*70.)))-.5);crack=smoothstep(.022,.004,line)*smoothstep(.56,.70,vn(vec2(p.x*.045+s*31.,floor(y*.41+s*3.+.5)*3.7)));
  tone=late*.55+fibre*.45;tone=mix(tone,.05,knot*.8);return late*.55+fibre*.42-crack*1.5-knot*.25;}
void wood(vec2 p,float seed,float half0,out vec3 a,out float r,out vec2 g){float c,t,c2,t2,h=grainW(p,seed,half0,c,t);vec2 nail=vec2(abs(p.x)-half0+6.5,abs(p.y)-2.6);float nd=length(nail),head=smoothstep(.36,.30,nd);
  float worn=fbm(p*vec2(.05,.22)+seed*50.),pool=smoothstep(.50,.72,fbm(p*vec2(.055,.13)+seed*23.+3.));
  g=vec2(h-grainW(p+vec2(.12,0),seed,half0,c2,t2),h-grainW(p+vec2(0,.09),seed,half0,c2,t2))*mix(.85,.22,pool)*(1.-head);
  a=mix(vec3(.070,.052,.040),vec3(.360,.305,.245),clamp(t*1.15+.02+(worn-.45)*.9,0.,1.));a=mix(a,a*vec3(.52,.50,.48),pool);a*=1.-.8*c;a=mix(a,vec3(.075,.06,.05),smoothstep(1.5,.2,nd)*.45);a=mix(a,vec3(.10,.095,.09),head);r=mix(.62,.27,pool)-.10*t;r=mix(r,.34,head);a*=1.15+.6*(h1(vec2(seed,9.))-.5);r=max(r,.40);}
`
const COMMON = NOISE + SHAPES + WOOD + `
struct Matter{vec3 c;float rough,f0,thin;vec3 n;int glow;float shine;}; // thin: how much of the light goes through; glow: which lamp it is the skin of
Matter plain(vec3 c,float r,vec3 n){return Matter(c,r,.04,0.,n,-1,0.);}
Matter leafy(vec3 p,vec3 n,float R,float a){p.xz*=rot(a);float r=length(p.xz)/R,t=atan(p.z,p.x),v=abs(fract(t/(2.*PI)*13.)-.5),w=fbm(p.xz*.5+a*9.);float rib=smoothstep(.10,.02,v*r*2.6)*smoothstep(1.,.85,r)*step(.06,r);
  vec3 c=mix(vec3(.030,.150,.075),vec3(.085,.33,.155),clamp(r*.75+w*.6-.25,0.,1.));c=mix(c,vec3(.19,.44,.22),rib*.55);c=mix(c,vec3(.16,.10,.06),smoothstep(.93,1.02,r)*.5);if(n.y<0.)c=vec3(.10,.05,.05);return Matter(c,.62,.022,.12,n,-1,0.);}
Matter petal(vec3 p,vec3 n,float R){float k=clamp(length(p)/R,0.,1.);vec3 c=mix(vec3(.55,.05,.20),vec3(.97,.60,.74),smoothstep(.12,.95,k));c=mix(c,vec3(.95,.62,.10),smoothstep(.24*R,.05*R,length(p.xz))*step(p.y,R*.5));return Matter(c,.5,.035,.5,n,-1,0.);}
`
const TRACE = `
uniform vec4 FRAME;uniform vec3 EYE;uniform vec4 CAM;uniform vec2 ORIGIN;uniform int FIRST,MANY;uniform bool MIRROR; // FRAME: its size, the scale of this picture; CAM: focal length, middle x and y, lean
layout(location=0) out vec4 O0;layout(location=1) out vec4 O1;layout(location=2) out vec4 O2;layout(location=3) out vec4 O3;layout(location=4) out vec4 O4;layout(location=5) out vec4 O5;
uint seed;float rnd(){seed=seed*747796405u+2891336453u;uint w=((seed>>((seed>>28u)+4u))^seed)*277803737u;w=(w>>22u)^w;return float(w)/4294967296.;}
vec3 way(vec3 p){vec2 e=vec2(.012,-.012);return normalize(e.xyy*map(p+e.xyy).x+e.yyx*map(p+e.yyx).x+e.yxy*map(p+e.yxy).x+e.xxx*map(p+e.xxx).x);}
bool march(vec3 o,vec3 d,float far,inout float t,out float id){id=-1.;for(int i=0;i<230;i++){vec3 p=o+d*t;if(p.y<-.4&&d.y<=0.)return false;if(p.y>TOP&&d.y>=0.)return false;vec2 h=map(p);if(h.x<.0004*t+.0012){id=h.y;return true;}t+=h.x*.92;if(t>far)return false;}return false;}
bool blocked(vec3 o,vec3 d,float far){float t=.03,id;return march(o,d,far,t,id);}
vec3 lobe(vec3 n,float u,float v){float s=n.z>=0.?1.:-1.,a=-1./(s+n.z),b=n.x*n.y*a;vec3 t=vec3(1.+s*n.x*n.x*a,s*b,-s*n.x),w=vec3(b,s+n.y*n.y*a,-n.y);float r=sqrt(u),p=2.*PI*v;return t*r*cos(p)+w*r*sin(p)+n*sqrt(max(0.,1.-u));}
float ggx(float nh,float nv,float nl,float r){float a=r*r,a2=a*a,d=nh*nh*(a2-1.)+1.;float g=.5/(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2)+1e-5);return a2/(PI*d*d)*g;}
float skyAt(vec3 d){float e=max(d.y,0.);return ((.30+.9*exp(-e*4.))*mix(1.,.45,smoothstep(-.2,.75,d.z))+3.4*pow(max(dot(d,vec3(.503,.503,-.703)),0.),5.))*(d.y<0.?.22:1.);}
float fresnel(float c,float f0){return f0+(1.-f0)*pow(1.-clamp(c,0.,1.),5.);}
/** A point of lamp k, and what it sends to p when nothing stands between (for a radiance of one). */
void lampPoint(int k,vec3 p,out vec3 q,out float w){float u=rnd(),v=rnd();LAMPS w=0.;}
vec3 bright(Matter m,vec3 v,vec3 n,vec3 l){float c=dot(n,l);if(c<=0.)return m.c*m.thin*(-c)*(1.-.0);vec3 h=normalize(l+v);float s=ggx(max(dot(n,h),0.),max(dot(n,v),1e-3),c,max(m.rough,.2));return m.c*c*(1.-m.thin*.5)+PI*s*c*fresnel(dot(v,h),m.f0);}
void main(){
  vec3 L[6];for(int i=0;i<6;i++)L[i]=vec3(0);float cov=0.;ivec2 px=ivec2(gl_FragCoord.xy+ORIGIN);
  for(int s=0;s<MANY;s++){seed=uint(px.x)*1973u+uint(px.y)*9277u+uint(FIRST+s)*26699u+7u;for(int i=0;i<3;i++)rnd();
    vec2 f=vec2(rnd(),rnd());f=f*2.-1.;f=sign(f)*(1.-sqrt(1.-abs(f)));vec2 x=(vec2(px)+.5+f)/FRAME.z;x.y=FRAME.y-x.y;
    vec3 d=normalize(vec3((x.x-CAM.y)/CAM.x,(CAM.z-x.y)/CAM.x,-1.));d.yz*=rot(-CAM.w);vec3 o=EYE;float t=.5;if(MIRROR){o.y=-o.y;d.y=-d.y;if(d.y<=0.)continue;t=-o.y/d.y+.001;}
    vec3 thr=vec3(1);
    for(int b=0;b<5;b++){
      float far=600.;bool sea=d.y<0.;float tw=sea?-o.y/d.y:1e9;if(sea)far=min(far,tw);float id;bool hit=march(o,d,far,t,id);
      if(b==0){if(!hit)break;if(id==0.)break;cov+=1.;}
      if(!hit){if(sea&&tw<2000.){vec3 p=o+d*tw;vec3 n=normalize(vec3((rnd()-.5)*.10,1.,(rnd()-.5)*.16));thr*=fresnel(-dot(d,n),.03);o=p+vec3(0,.01,0);d=reflect(d,n);d.y=abs(d.y);t=.02;continue;}L[3]+=thr*skyAt(d);break;}
      if(id==0.)break; // (the back or the skin of what is lit: its light is counted with the lamps)
      vec3 p=o+d*t,n=way(p);if(dot(n,d)>0.)n=normalize(n-d*dot(n,d)*1.02);Matter m=matter(id,p,n);n=normalize(m.n);if(dot(n,-d)<.02)n=normalize(n-d*(.03+dot(n,d)));
      if(m.glow>=0){L[m.glow]+=thr*m.c*m.shine;break;}
      vec3 v=-d,P=p+n*.02;
      for(int k=0;k<COUNT;k++){vec3 q;float w;lampPoint(k,P,q,w);int at=k<3?k:k+1;
        if(w>1e-7){vec3 l=q-P;float r=length(l);l/=r;vec3 e=bright(m,v,n,l);vec3 from=dot(n,l)<0.?p-n*.12:P;if(max(e.x,max(e.y,e.z))*w>1e-7&&!blocked(from,l,r-.04))L[at]+=min(thr*e*w,vec3(14.));}
        if(b<2){vec3 q2;lampPoint(k,vec3(P.x,-P.y,P.z),q2,w);vec3 qm=vec3(q2.x,-q2.y,q2.z),l=qm-P;float r=length(l);l/=r;if(l.y<-.01&&w>1e-7){float ts=-P.y/l.y;vec3 e=bright(m,v,n,l);if(max(e.x,max(e.y,e.z))*w>1e-6&&!blocked(P,l,ts)){vec3 s0=P+l*ts;vec3 u=vec3(l.x,-l.y,l.z);if(!blocked(s0+vec3(0,.02,0),u,r-ts-.04))L[at]+=min(thr*e*w*fresnel(-l.y,.03),vec3(14.));}}}
      }
      float F=fresnel(dot(n,v),m.f0)*(1.-m.rough*.6),ps=clamp(F*1.5,.06,.6);t=.03;
      if(rnd()<ps){vec3 h=normalize(n+lobe(n,rnd(),rnd())*m.rough*m.rough*.9);d=reflect(d,h);if(dot(d,n)<=0.)break;thr*=F/ps;o=P;}
      else{thr*=m.c/(1.-ps);if(m.thin>0.&&rnd()<m.thin*.5){d=-lobe(n,rnd(),rnd());o=p-n*.12;}else{d=lobe(n,rnd(),rnd());o=P;}}
      if(max(thr.x,max(thr.y,thr.z))<.01)break;
    }}
  O0=vec4(L[0],cov);O1=vec4(L[1],0);O2=vec4(L[2],0);O3=vec4(L[3],0);O4=vec4(L[4],0);O5=vec4(L[5],0);}`
const FULL = HEAD + `void main(){vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);gl_Position=vec4(p,0.,1.);}`
// What was gathered, made into pictures. The light goes from very weak to very strong: it is kept as a logarithm.
export const RANGE = 3000
const WRITE = HEAD + `uniform sampler2D S0,S1,S2,S3,S4,S5;uniform float N;uniform int WHAT;out vec4 o;
void gather(ivec2 c,out vec3 L[6],out float cov){c=clamp(c,ivec2(0),textureSize(S0,0)-1);vec4 a=texelFetch(S0,c,0);cov=a.a/N;float k=1./max(a.a,1.);L[0]=a.rgb*k;L[1]=texelFetch(S1,c,0).rgb*k;L[2]=texelFetch(S2,c,0).rgb*k;L[3]=texelFetch(S3,c,0).rgb*k;L[4]=texelFetch(S4,c,0).rgb*k;L[5]=texelFetch(S5,c,0).rgb*k;}
float lum(vec3 c){return dot(c,vec3(.3,.59,.11));}float code(float v){return log(1.+v*${RANGE}.)/log(1.+${RANGE}.*4.);}
void main(){ivec2 c=ivec2(gl_FragCoord.xy);vec3 L[6];float cov;gather(c,L,cov);float real=cov;
  if(cov<.004){vec3 M[6];for(int i=0;i<6;i++)M[i]=vec3(0);float w=0.;for(int r=1;r<=12&&w==0.;r+=r<4?1:4)for(int i=0;i<8;i++){float a=float(i)*.785398;vec3 T[6];float k;gather(c+ivec2(round(vec2(cos(a),sin(a))*float(r))),T,k);if(k>.004){for(int j=0;j<6;j++)M[j]+=T[j];w+=1.;}}
    if(w>0.)for(int i=0;i<6;i++)L[i]=M[i]/w;}
  vec3 sum=vec3(1e-6);for(int i=0;i<6;i++)sum+=L[i]*(i==3?.25:1.)/(lum(L[i])+.02);float top=max(sum.r,max(sum.g,sum.b));vec3 A=sum/top;float la=lum(A);
  if(WHAT==0)o=vec4(pow(A,vec3(1./2.2)),real);else if(WHAT==1)o=vec4(code(lum(L[0])/la),code(lum(L[1])/la),code(lum(L[2])/la),1.);else o=vec4(code(lum(L[3])/la),code(lum(L[4])/la),code(lum(L[5])/la),1.);}`

export async function trace(set, { view = 'wide', mirror = false, scale = 1.6, many = 64, step = 2, quality = [.86, .9, .88] } = {}) {
  const v = set.views[view], [fw, fh] = v.frame, w = Math.round(fw * scale), h = Math.round(fh * scale), canvas = document.createElement('canvas'); canvas.width = w; canvas.height = h
  const g = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: false, antialias: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' }); g.getExtension('EXT_color_buffer_float'); g.getExtension('EXT_float_blend')
  const program = (vert, frag) => { const p = g.createProgram(); for (const [k, s] of [[g.VERTEX_SHADER, vert], [g.FRAGMENT_SHADER, frag]]) { const o = g.createShader(k); g.shaderSource(o, s); g.compileShader(o); if (!g.getShaderParameter(o, g.COMPILE_STATUS)) throw Error(g.getShaderInfoLog(o)); g.attachShader(p, o) } g.linkProgram(p); if (!g.getProgramParameter(p, g.LINK_STATUS)) throw Error(g.getProgramInfoLog(p)); return p }
  const lamps = set.lamps(v).map((l, k) => `if(k==${k}){${l}return;}`).join(''), count = set.lamps(v).length
  const light = program(FULL, HEAD + `#define COUNT ${count}\n#define TOP ${(v.top ?? 90).toFixed(1)}\n` + COMMON + set.shapes(v) + TRACE.replace('LAMPS', lamps)), write = program(FULL, WRITE)
  g.bindVertexArray(g.createVertexArray())
  const layers = Array.from({ length: 6 }, () => { const t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); g.texStorage2D(g.TEXTURE_2D, 1, g.RGBA32F, w, h); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.NEAREST); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.NEAREST); return t })
  const f = g.createFramebuffer(); g.bindFramebuffer(g.FRAMEBUFFER, f); layers.forEach((t, i) => g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0 + i, g.TEXTURE_2D, t, 0)); g.drawBuffers(layers.map((_, i) => g.COLOR_ATTACHMENT0 + i)); for (let i = 0; i < 6; i++) g.clearBufferfv(g.COLOR, i, [0, 0, 0, 0])
  const at = n => g.getUniformLocation(light, n); g.useProgram(light); g.uniform4f(at('FRAME'), fw, fh, scale, 0); g.uniform3fv(at('EYE'), v.eye); g.uniform4f(at('CAM'), v.focal, v.middle[0], v.middle[1], (v.lean ?? 0) * Math.PI / 180); g.uniform1i(at('MIRROR'), mirror); g.uniform2f(at('ORIGIN'), 0, 0)
  g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE); g.enable(g.SCISSOR_TEST); g.viewport(0, 0, w, h)
  const tile = 384, probe = new Uint8Array(4), sync = async () => { const s = g.fenceSync(g.SYNC_GPU_COMMANDS_COMPLETE, 0); g.flush(); while (g.clientWaitSync(s, 0, 0) === g.TIMEOUT_EXPIRED) await new Promise(r => setTimeout(r, 1)); g.deleteSync(s) }
  for (let n = 0; n < many; n += step) for (let y = 0; y < h; y += tile) { for (let x = 0; x < w; x += tile) { g.scissor(x, y, tile, tile); g.uniform1i(at('FIRST'), n + (mirror ? 5000 : 0)); g.uniform1i(at('MANY'), Math.min(step, many - n)); g.drawArrays(g.TRIANGLES, 0, 3) } await sync() }
  g.disable(g.BLEND); g.disable(g.SCISSOR_TEST); g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, w, h); g.useProgram(write); layers.forEach((t, i) => { g.activeTexture(g.TEXTURE0 + i); g.bindTexture(g.TEXTURE_2D, t); g.uniform1i(g.getUniformLocation(write, 'S' + i), i) }); g.uniform1f(g.getUniformLocation(write, 'N'), many)
  const out = {}; for (const [i, name] of ['a', 't', 'u'].entries()) { g.uniform1i(g.getUniformLocation(write, 'WHAT'), i); g.drawArrays(g.TRIANGLES, 0, 3); out[name] = await new Promise(r => canvas.toBlob(r, 'image/webp', quality[i])) }
  g.getExtension('WEBGL_lose_context').loseContext(); return out
}
