// L'eau de l'etang : WebGL 2, un seul rectangle. Elle renvoie la lumiere des fenetres, et fait des ronds quand on la touche.
import { borne } from '../commun.js'
const VS = `#version 300 es
in vec2 p;out vec2 v;void main(){v=vec2(p.x*.5+.5,.5-p.y*.5);gl_Position=vec4(p,0.,1.);}`
const FS = `#version 300 es
precision highp float;in vec2 v;out vec4 s;uniform sampler2D R;uniform vec2 D;uniform float T,F,M;uniform vec4 O[12];
float h(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float b(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
float houle(vec2 p){return b(p*vec2(1.,1.7)+vec2(T*.07,T*.19))+.55*b(p*vec2(2.3,4.3)+vec2(-T*.15,T*.27)+7.)+.28*b(p*vec2(4.9,9.7)+vec2(T*.21,-T*.38)+19.);}
void main(){
vec2 px=v*D;float d=px.y/430.,z=1./(d*.92+.085);vec2 w=vec2((px.x-D.x*.5)*z/390.,z*2.9);
float e=.07,n=houle(w);vec2 g=vec2(houle(w+vec2(e,0.))-n,houle(w+vec2(0.,e))-n)/e;g/=1.+z*.16;
float cr=0.;for(int i=0;i<12;i++){float a=T-O[i].z;if(O[i].w<=0.||a<0.||a>5.)continue;vec2 q=(px-O[i].xy)*z/390.;q.y*=2.6;float r=length(q)+1e-4,l=r-a*.34;float A=O[i].w*exp(-l*l*190.)*exp(-a*.95)*smoothstep(0.,.05,r);g+=q/r*A*sin(l*62.)*5.2;cr+=A;}
vec2 o=vec2(g.x*(4.+38.*d),g.y*(3.+58.*d));float st=2.+64.*d;vec4 c=vec4(0.);float j=h(px+fract(T))-.5;
for(int i=0;i<12;i++){float t=(float(i)+.5+j)/12.-.5;vec2 q=px+o*(1.+t*.9)+vec2(0.,t*st);c+=textureLod(R,q/D,clamp(d*1.6-.2,0.,2.));}c/=12.;
vec3 hal=textureLod(R,(px+o*1.5)/D,5.2).rgb;
float f=.74*(1.-smoothstep(.04,1.,d/M));
vec3 eau=mix(vec3(.050,.158,.190),vec3(.027,.086,.106),smoothstep(0.,1.,d));
vec3 k=eau*(1.-c.a*f*.72)+c.rgb*f+hal*(.24*(1.-smoothstep(.1,1.2,d/M)));
k+=(hal*1.6+vec3(.02,.05,.06))*pow(max(g.y,0.),2.)*.05*(1.-smoothstep(.4,1.1,d/M))+vec3(.30,.50,.54)*cr*.30;
k=mix(k,vec3(.027,.086,.106),smoothstep(F-.22,F,v.y));
s=vec4(k+(h(px*1.7)-.5)/170.,1.);}`
export function eau(toile) {
  const g = toile.getContext('webgl2', { alpha: false, antialias: false }); if (!g) return null
  const p = g.createProgram(); for (const [t, s] of [[g.VERTEX_SHADER, VS], [g.FRAGMENT_SHADER, FS]]) { const o = g.createShader(t); g.shaderSource(o, s); g.compileShader(o); if (!g.getShaderParameter(o, g.COMPILE_STATUS)) throw Error(g.getShaderInfoLog(o)); g.attachShader(p, o) }
  g.linkProgram(p); g.useProgram(p); const u = n => g.getUniformLocation(p, n), U = { D: u('D'), T: u('T'), F: u('F'), M: u('M'), O: u('O') }
  g.bindBuffer(g.ARRAY_BUFFER, g.createBuffer()); g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), g.STATIC_DRAW); const l = g.getAttribLocation(p, 'p'); g.enableVertexAttribArray(l); g.vertexAttribPointer(l, 2, g.FLOAT, false, 0, 0)
  g.bindTexture(g.TEXTURE_2D, g.createTexture()); for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true)
  const carte = document.createElement('canvas'), x = carte.getContext('2d'), O = new Float32Array(48); let n = 0, L = 1, H = 1, q = .5
  return {
    x, get q() { return q },
    taille(l, h) { L = l; H = h; const d = Math.min(devicePixelRatio || 1, 1.5); toile.width = l * d; toile.height = h * d; q = borne(720 / l, .4, 1); carte.width = Math.ceil(l * q); carte.height = Math.ceil(h * q); g.viewport(0, 0, toile.width, toile.height) },
    onde(px, py, t, a) { O.set([px, py, t, a], n * 4); n = (n + 1) % 12 },
    dessine(t, mots = 1, fond = 1) { g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, carte); g.generateMipmap(g.TEXTURE_2D); g.uniform2f(U.D, L, H); g.uniform1f(U.T, t); g.uniform1f(U.F, fond); g.uniform1f(U.M, mots); g.uniform4fv(U.O, O); g.drawArrays(g.TRIANGLES, 0, 3) },
  }
}
/** L'image d'une fenetre, redessinee depuis ses propres elements : c'est elle que l'eau renvoie. */
export function empreinte(e, c, k) {
  const R = e.getBoundingClientRect(), s = R.width / e.offsetWidth || 1, q = k / s, l = Math.max(1, Math.round(e.offsetWidth * k)), h = Math.max(1, Math.round(e.offsetHeight * k)), x = c.getContext('2d')
  c.width = l; c.height = h; const boite = r => [(r.left - R.left) * q, (r.top - R.top) * q, r.width * q, r.height * q], ray = (v, a) => (v.endsWith('%') ? parseFloat(v) / 100 * a : (parseFloat(v) || 0) * k)
  const forme = (X, Y, W, H, r) => { x.beginPath(); x.roundRect(X, Y, W, H, Math.min(r, W / 2, H / 2)) }, mots = (t, st, X, Y) => { x.fillStyle = st.color; x.font = `${st.fontStyle === 'italic' ? 'italic ' : ''}${st.fontWeight} ${parseFloat(st.fontSize) * k}px ${st.fontFamily}`; x.textBaseline = 'middle'; x.textAlign = 'left'; x.fillText(t, X, Y) }
  const va = n => {
    if (n.nodeType === 3) { if (!n.data.trim()) return; const r = document.createRange(); r.selectNodeContents(n); const b = r.getClientRects()[0]; if (!b) return; const [X, Y, , H] = boite(b); mots(n.data.trim(), getComputedStyle(n.parentElement), X, Y + H / 2); return }
    if (n.nodeType !== 1) return; const st = getComputedStyle(n); if (st.display === 'none' || st.visibility === 'hidden' || st.opacity === '0') return
    const b = n.getBoundingClientRect(), [X, Y, W, H] = boite(b)
    if (W > 0 && H > 0) {
      const r = ray(st.borderTopLeftRadius, W), im = st.backgroundImage; if (st.backgroundColor !== 'rgba(0, 0, 0, 0)') { forme(X, Y, W, H, r); x.fillStyle = st.backgroundColor; x.fill() }
      if (im.includes('gradient')) { const L = im.match(/rgba?\([^)]+\)/g) || [], d = x.createLinearGradient(0, Y, 0, Y + H); L.forEach((v, i) => d.addColorStop(i / Math.max(1, L.length - 1), v)); forme(X, Y, W, H, r); x.fillStyle = d; x.fill() }
      if (n.tagName === 'CANVAS') { x.imageSmoothingEnabled = st.imageRendering !== 'pixelated'; x.drawImage(n, X, Y, W, H); x.imageSmoothingEnabled = true; return }
      if (n.tagName === 'INPUT') { mots(n.value || n.placeholder, st, X + 10 * k, Y + H / 2); return }
    }
    if (n.tagName === 'svg') {
      for (const f of n.querySelectorAll('path,circle,rect,line')) {
        const a = getComputedStyle(f), m = f.getScreenCTM(); if (!m || a.opacity === '0' || a.display === 'none') continue; const P = new Path2D(f.tagName === 'path' ? f.getAttribute('d') || '' : ''), v = i => +f.getAttribute(i) || 0
        if (f.tagName === 'circle') P.arc(v('cx'), v('cy'), v('r'), 0, 7); if (f.tagName === 'rect') P.rect(v('x'), v('y'), v('width'), v('height')); if (f.tagName === 'line') { P.moveTo(v('x1'), v('y1')); P.lineTo(v('x2'), v('y2')) }
        x.save(); x.setTransform(m.a * q, m.b * q, m.c * q, m.d * q, (m.e - R.left) * q, (m.f - R.top) * q); x.globalAlpha = +a.opacity; const plein = f.dataset.c || a.fill; if (plein !== 'none') { x.fillStyle = plein; if (f.dataset.c) x.globalAlpha *= .4; x.fill(P) }
        if (a.stroke !== 'none') { x.globalAlpha = +a.opacity; x.strokeStyle = a.stroke; x.lineWidth = parseFloat(a.strokeWidth); x.lineCap = a.strokeLinecap; if (a.strokeDasharray !== 'none') x.setLineDash(a.strokeDasharray.split(/[ ,]+/).map(parseFloat)); x.stroke(P) } x.restore()
      } return
    }
    for (const f of n.childNodes) va(f)
  }
  x.save(); forme(0, 0, l, h, ray(getComputedStyle(e).borderTopLeftRadius, l)); x.clip(); va(e); x.restore()
}
