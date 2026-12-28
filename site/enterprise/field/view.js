// What one sees behind the desk: the sea and the sky before sunrise, drawn by a small shader. The turbines are not in it (field.js).
const VERT = 'attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}'
const FRAG = `precision highp float;uniform vec2 size;uniform float time,line,sun;
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){float v=0.,a=.5;for(int i=0;i<4;i++){v+=a*noise(p);p=p*2.03+7.1;a*=.5;}return v;}
vec3 sky(float x,float h){float d=abs(x-sun),near=exp(-d*d*1.7);
 vec3 low=mix(vec3(.15,.27,.31),vec3(.95,.66,.43),near),mid=mix(vec3(.055,.15,.18),vec3(.22,.33,.36),near*.8),top=vec3(.027,.086,.106);
 vec3 c=mix(low,mid,smoothstep(0.,.17+.05*near,h));c=mix(c,top,smoothstep(.12,.62,h));
 float band=fbm(vec2(x*1.5+time*.004,h*13.))*smoothstep(.0,.06,h)*smoothstep(.46,.1,h);
 return c+(low-c)*smoothstep(.46,.78,band*1.5)*.34;}
void main(){vec2 u=gl_FragCoord.xy/size.y;float y=1.-u.y,h=line-y,x=u.x;vec3 c;
 if(h>0.)c=sky(x,h);else{float z=.055/(-h+.004);vec2 p=vec2((x-sun)*z*9.,z*13.);
  float a=fbm(p*vec2(.55,1.)+vec2(time*.10,time*.16)),b=fbm(p*vec2(1.4,2.6)-vec2(time*.13,time*.05)),wave=(a-.47)*.8+(b-.47)*.5;
  float far=smoothstep(.0,.05,-h),up=abs(wave)*.42*far+.012;c=sky(x+wave*.16*far,up+(-h)*.32);
  vec3 deep=vec3(.02,.082,.1);float shine=mix(.92,.26,smoothstep(0.,.36,-h));c=mix(deep,c,shine);
  float path=exp(-pow((x-sun)*(2.6-min(2.,-h*3.)),2.)*3.);c+=vec3(1.,.72,.46)*pow(max(0.,wave*1.9),3.)*path*.55*far;}
 c+=(hash(gl_FragCoord.xy+time)-.5)*.012;gl_FragColor=vec4(c,1.);}`
/** view(canvas, { line, sun }) : `line` the height of the horizon, from the top, and `sun` where it will rise, both in heights of the canvas. */
export function view(canvas, spot) {
  const gl = canvas.getContext('webgl', { antialias: false, alpha: false, powerPreference: 'low-power' }); if (!gl) return { draw() {}, size() {} }
  const part = (kind, text) => { const s = gl.createShader(kind); gl.shaderSource(s, text); gl.compileShader(s); return s }
  let at = null
  const make = () => { const p = gl.createProgram(); gl.attachShader(p, part(gl.VERTEX_SHADER, VERT)); gl.attachShader(p, part(gl.FRAGMENT_SHADER, FRAG)); gl.linkProgram(p); gl.useProgram(p); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.bindAttribLocation(p, 0, 'p'); gl.vertexAttribPointer(gl.getAttribLocation(p, 'p'), 2, gl.FLOAT, false, 0, 0); at = Object.fromEntries(['size', 'time', 'line', 'sun'].map(n => [n, gl.getUniformLocation(p, n)])) }
  make(); canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); at = null }); canvas.addEventListener('webglcontextrestored', make)
  return {
    size(w, h) { const k = Math.min(1, 1100 / w); canvas.width = Math.round(w * k); canvas.height = Math.round(h * k); gl.viewport(0, 0, canvas.width, canvas.height) },
    draw(time) { if (!at || !canvas.width) return; const s = spot(); gl.uniform2f(at.size, canvas.width, canvas.height); gl.uniform1f(at.time, time); gl.uniform1f(at.line, s.line); gl.uniform1f(at.sun, s.sun); gl.drawArrays(gl.TRIANGLES, 0, 3) },
  }
}
