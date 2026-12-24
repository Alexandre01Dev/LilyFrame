// Every shader of the scene. The only lamp is the picture on the tube: a rectangle whose colours are those of the page shown there.
const HEAD = `#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
`
/** Noise without a table. */
const NOISE = `
float h1(vec2 p){vec3 q=fract(vec3(p.xyx)*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float vn(vec2 p){vec2 i=floor(p),f=p-i;f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(h1(i),h1(i+vec2(1,0)),f.x),mix(h1(i+vec2(0,1)),h1(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){return .5*vn(p)+.25*vn(p*2.03+7.1)+.125*vn(p*4.1+3.7)+.0625*vn(p*8.3+1.3);}
`
/** The lamp and the air: used by everything that is seen. */
const LIGHT = `
uniform mat4 SC;        // world to the picture's own frame: it lies in z = 0 and shines towards +z
uniform vec2 HP;        // half its size, in centimetres
uniform sampler2D PIC;  // the picture, with its smaller copies
uniform vec3 AVG,EYE,LAMP; // its mean colour; where one looks from; the point the mist takes for the lamp
uniform float GLOW,TIME,KEY;
vec3 edgeF(vec3 a,vec3 b){float x=dot(a,b),y=abs(x),v=(.8543985+(.4965155+.0145206*y)*y)/(3.417594+(4.1616724+y)*y);return cross(a,b)*(x>0.?v:.5*inversesqrt(max(1.-x*x,1e-7))-v);}
/** How much of the half space around a point is filled by the picture, as an arrow towards it (exact for a Lambertian rectangle). */
vec3 lampAt(vec3 p){vec3 a=normalize(vec3(-HP.x,-HP.y,0)-p),b=normalize(vec3(HP.x,-HP.y,0)-p),c=normalize(vec3(HP.x,HP.y,0)-p),d=normalize(vec3(-HP.x,HP.y,0)-p);return edgeF(b,a)+edgeF(c,b)+edgeF(d,c)+edgeF(a,d);}
float received(vec3 F,vec3 n){float l=length(F);return max(0.,(l*l+dot(F,n))/(l+1.));}
vec2 onPic(vec2 q){return vec2(q.x,-q.y)/HP*.5+.5;}
/** The colour of the light at a point: near the glass, mostly that of the nearest part of the page; far away, the mean. */
vec3 tint(vec3 p){vec2 q=clamp(p.xy,-HP*.92,HP*.92);float d=length(p-vec3(q,0.));return mix(textureLod(PIC,onPic(q),clamp(log2(1.+d*20.),4.,7.6)).rgb,AVG,.2)*GLOW;}
/** The film is exposed for the shadows: weak light is lifted more than strong light. */
vec3 held(vec3 e){return e*KEY*pow(max(dot(e,vec3(.3,.55,.15)),1e-5),-.22);}
/** What a surface sees of the picture in its polish. */
vec3 mirrored(vec3 p,vec3 r,float rough){if(r.z>-.002||p.z<.01)return vec3(0);float t=-p.z/r.z;vec2 q=(p.xy+r.xy*t)/HP;float s=rough*(t+2.6)/HP.y*.9;vec2 e=clamp((1.+s-abs(q))/(2.*s),0.,1.);e=e*e*(3.-2.*e);return textureLod(PIC,vec2(q.x,-q.y)*.5+.5,clamp(log2(s*300.),0.,9.)).rgb*(e.x*e.y*min(1.,1.6/(.6+s))*smoothstep(0.,rough*1.1,-r.z))*GLOW;}
/** The night: a pale band of mist on the water, darker above, and a paler place high on the right, out of the picture, where the moon is behind the clouds. */
const vec3 MOON=vec3(.503,.503,-.703);
vec3 night(vec3 d){float e=max(d.y,0.),m=max(dot(d,MOON),0.);vec3 c=mix(vec3(.0060,.0330,.0420),vec3(.0011,.0050,.0072),1.-exp(-e*13.));return (c*(1.+.45*exp(-e*9.)*smoothstep(-.9,.9,d.x*.8+.15))+vec3(.0042,.0150,.0190)*m*m*m*m*m*m)*mix(1.,.45,smoothstep(-.2,.75,d.z));}
/** The mist between the eye and a point: it hides what is far, and carries a little of the lamp's light (one point source, integrated along the ray). */
vec3 air(vec3 c,vec3 p){vec3 v=p-EYE;float t=length(v);vec3 d=v/t;c=mix(night(vec3(d.x,abs(d.y)*.5,d.z)),c,exp(-max(t-120.,0.)*.00042));
vec3 q=EYE-LAMP;float b=dot(d,q),s=inversesqrt(max(dot(q,q)-b*b,0.)+160.);float g=s*(atan((t+b)*s)-atan(b*s));vec3 w=normalize(q-d*b);return c+AVG*g*g*GLOW*(.35+.9*max(dot(w,vec3(SC[0].z,SC[1].z,SC[2].z)),0.));}
/** From light to what a screen shows. */
vec3 film(vec3 c){return 1.-exp(-c*1.05);}
`
/** Behind the solids nothing is drawn: is this place of the water hidden, and all that is near it? `HOLE`: where the living page is seen, through the glass. */
const HIDDEN = `
uniform sampler2D STILL;uniform vec2 KS,POND,NEAR;uniform vec4 HOLE;uniform float ROWS;
float solid(vec2 u){if(1.-u.y>ROWS)return 0.;if(all(greaterThan(u,HOLE.xy))&&all(lessThan(u,HOLE.zw)))return 1.;return textureLod(STILL,vec2(u.x*KS.x,1.-(1.-u.y)*KS.y),0.).a;}
bool hidden(){vec2 u=gl_FragCoord.xy/POND;return min(solid(u),min(min(solid(u+NEAR),solid(u-NEAR)),min(solid(u+vec2(NEAR.x,-NEAR.y)),solid(u+vec2(-NEAR.x,NEAR.y)))))>.99;}
`
/** What a triangle covers, for the passes that fill the frame. */
export const FULL = HEAD + `out vec2 uv;void main(){vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);uv=p*.5+.5;gl_Position=vec4(p,1.,1.);}`

// ---- The solids.
export const SOLID_V = HEAD + `
layout(location=0) in vec3 p;layout(location=1) in vec3 n;layout(location=2) in vec3 own;layout(location=3) in vec4 what;
uniform mat4 VP;uniform sampler2D B0,B1;uniform vec2 DOWN[4];uniform vec3 KEYS;out vec3 P,N,O;out vec4 W,L;out float S;
void main(){ivec2 c=ivec2(gl_VertexID&511,gl_VertexID>>9);L=texelFetch(B0,c,0);S=texelFetch(B1,c,0).r;P=p;N=n;O=own;W=what;if(what.x>2.5&&what.x<3.5)for(int i=0;i<4;i++)if(abs(DOWN[i].x-what.y)<.5)P-=KEYS*DOWN[i].y*.36;P.y=max(P.y,0.);gl_Position=VP*vec4(P,1.);}` // (nothing goes below the water: the posts stop there)
/** `at`: where the things of the front are, in centimetres (model.js, `front`). */
export const SOLID_F = at => HEAD + Object.entries(at).map(([k, v]) => `#define ${k} ${v.toFixed(3)}\n`).join('') + NOISE + LIGHT + `
in vec3 P,N,O;in vec4 W,L;in float S;out vec4 color;
uniform sampler2D B0,B1,WOOD,RELIEF,GRAIN,CAPS;uniform mat4 DK;uniform vec4 DECK;uniform float MIRROR,LED;
float FW; // how much of the solid a pixel covers, in centimetres (asked once: inside a branch the card would not know)
float box(vec2 p,vec2 c,vec2 h,float r){vec2 q=abs(p-c)-h+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
/** A cut in the surface, from its distance: how deep (x), and which way its edge leans (yz). */
vec3 cut(float d,vec2 g,float w){float a=max(w,FW);float k=clamp(d/a,-1.,1.);return vec3(smoothstep(a*.5,-a*.5,d),g*(1.-k*k)*min(1.,w*1.6/a));}
#define CUT(F,q,w) cut(F(q),vec2(F(q+vec2(.02,0))-F(q),F(q+vec2(0,.02))-F(q))/.02,w)
// the drive and its mouth, its button, the ribs of the loudspeaker; then slots, for the vents of the tub: the share of a pixel that falls in them
float drive(vec2 q){return box(q,vec2(DRIVE_X,CHIN),vec2(DRIVE_W,HIGH),.22);}
float mouth(vec2 q){return min(box(q,vec2(DRIVE_X,CHIN+HIGH*.26),vec2(DRIVE_W-1.1,.13),.06),box(q,vec2(DRIVE_X,CHIN+HIGH*.16),vec2(.95,HIGH*.38),.28));}
float knob(vec2 q){return box(q,vec2(DRIVE_X+DRIVE_W-1.1,CHIN-HIGH*.52),vec2(.62,HIGH*.22),.08);}
float ribs(vec2 q){return max(abs(fract((q.x+13.2)/.56)-.5)*.56-.1,max(abs(q.y-CHIN)-HIGH*.94,abs(q.x-RIBS_X)-2.52));}
float slots(float x,float period,float open){float w=max(FW*1.3/period,1e-3);vec2 e=x/period+vec2(-.5,.5)*w,k=floor(e)*open+min(fract(e),open);return (k.y-k.x)/w;}
float soft(float d){float a=FW*.8+.02;return smoothstep(a,-a,d);}
void main(){
FW=length(fwidth(O))*.7;
int kind=int(W.x+.5);vec3 n=normalize(N),v=normalize(EYE-P);if(dot(n,v)<0.&&kind!=4)n=normalize(n-v*dot(n,v)*1.02);
vec3 sp=(SC*vec4(P,1.)).xyz,ln=mat3(SC)*n,alb=vec3(.5),emit=vec3(0);float rough=.5,f0=.04,vis=L.a,dark=1.,sky=S;vec3 ind=L.rgb;
if(kind==0){ // the case: cream plastic that has yellowed, more where the sun came
  float old=fbm(O.xy*.11+O.z*.07),dust=fbm(O.xy*.5+O.zy*.3);alb=mix(vec3(.60,.545,.435),vec3(.63,.53,.355),clamp(old*1.5-.2+O.y*.008,0.,1.));alb*=.94+.12*dust;rough=.46;
  vec3 carve=vec3(0);vec2 q=O.xy;float ink=0.;vec3 paint=vec3(0);
  if(ln.z>.75){
    vec3 c1=CUT(drive,q,.12);ln.xy+=c1.yz*.55;alb*=1.-.1*c1.x;ln.xy-=CUT(knob,q,.1).yz*.6;carve=CUT(mouth,q,.07);vec3 c2=CUT(ribs,q,.07);carve=c2.x>carve.x?c2:carve+c2*vec3(0,1,1);
    float d3=box(q,vec2(LAMP_X,CHIN-.1),vec2(.36,.12),.06);emit=vec3(1.,.55,.10)*smoothstep(.03,-.03,d3)*LED;alb*=mix(1.,.25,smoothstep(.09,.0,d3)); // its lamp
    vec2 m=q-vec2(BADGE_X,CHIN);float r=length(m),aa=FW+.004,bead=smoothstep(aa,-aa,length(m-vec2(.3,.3))-.2); // the badge: a leaf and its flower
    ink=max(smoothstep(aa,-aa,max(r-.58,min(m.x,m.y))),bead);paint=mix(vec3(.045,.30,.11),vec3(.85,.17,.36),bead);
  }else if(O.z<-13.&&abs(ln.x)>.5)carve.x=slots(O.z,1.25,.36)*soft(max(abs(O.y-FACE_H*.52-(O.z+14.)*.12)-FACE_H*.17-(O.z+27.)*.16,abs(O.z+21.8)-6.2));
  else if(O.z<-13.&&ln.y>.5)carve.x=slots(O.z,1.25,.36)*soft(max(abs(O.x)-FACE_H*.25+(-14.-O.z)*.12,abs(O.z+24.3)-6.9));
  // two fine grooves run around the whole front part
  if(O.z>-12.2&&abs(ln.y)<.6){float y=O.y-.62,g=abs(abs(y)-.17);float w=max(.075,FW*.8),k=clamp(1.-g/w,0.,1.)*min(1.,.075/w*1.3);dark*=1.-.72*k;ln.y+=sign(abs(y)-.17)*sign(y)*k*.35;}
  if(ln.z>.75)ln.xy+=carve.yz*.75;dark*=1.-.94*carve.x;alb=mix(alb,paint,ink);
  // seen close, the skin of the plastic is not smooth
  vec2 t=abs(ln.z)>.7?O.xy:abs(ln.x)>.7?O.zy:O.xz;vec3 gr=texture(GRAIN,t*.34).xyz*2.-1.;ln.xy+=gr.xy*.055;ln=normalize(ln);
}else if(kind==1){ // around the glass: a darker, smoother plastic
  alb=vec3(.130,.121,.105);rough=.40;vec3 gr=texture(GRAIN,O.xy*.3).xyz*2.-1.;ln=normalize(ln+vec3(gr.xy,0.)*.03);
}else if(kind==2){alb=vec3(.54,.49,.385)*(.95+.1*fbm(O.xz*.4));rough=.5;float in0=max(abs(O.x)-WELL_X,abs(O.z+.1)-WELL_Z);alb*=mix(.28,1.,smoothstep(-.05,.1,in0));vec3 gr=texture(GRAIN,O.xz*.34).xyz*2.-1.;ln=normalize(ln+gr*.05);
}else if(kind==3){ // a key: its letter is printed on the top
  float tone=W.z;alb=tone>1.5?vec3(.80,.235,.375):tone>.5?vec3(.215,.205,.185):vec3(.64,.595,.49);rough=.42;
  if(n.y>.75&&max(abs(O.x),abs(O.y))<1.){float c=floor(W.y+.5);vec2 cell=vec2(mod(c,12.),floor(c/12.)),u=O.xy*.5+.5;float wide=W.w;u.x*=wide;
    if(u.x<1.){float a=texture(CAPS,(cell+vec2(.02)+u*.96)/vec2(12.,8.)).r;alb=mix(alb,tone>.5?vec3(.62,.60,.54):vec3(.06,.055,.05),a*.9);}}
  vec3 gr=texture(GRAIN,P.xz*.5).xyz*2.-1.;ln=normalize(ln+gr*.045);
}else if(kind==4){ // old planks, a little wet
  vec2 u=vec2(O.x/112.+.5,(W.y+.5+clamp(O.z/10.6,-.47,.47))/8.);bool top=n.y>.5;if(!top)u.y+=O.y*.006;
  vec4 a=texture(WOOD,u),b=texture(RELIEF,u);alb=a.rgb*(1.45+.6*W.z);rough=a.a;f0=.03;dark=mix(.55,1.,b.z);
  if(top){vec2 w=(DK*vec4(P,1.)).xz/DECK.xy+.5;w.y=mix(DECK.z,DECK.w,w.y);vec4 f=texture(B0,w);float k=smoothstep(.72,.97,n.y);vis=mix(vis,f.a,k);ind=mix(ind,f.rgb,k);sky=mix(sky,texture(B1,w).r,k); // (the light on the planks was baked in a picture of its own, finer)
    ln=mat3(SC)*normalize(n+vec3(b.x*2.-1.,0.,b.y*2.-1.)*mat3(DK)*.9);}
}else if(kind==5){alb=W.y>.5?vec3(.03):vec3(.10,.095,.085);rough=.38;
}else if(kind==6){alb=vec3(.05,.048,.043);rough=.5;
}else{float r=fbm(vec2(atan(O.z,O.x)*4.,O.y*.6)+O.xz*.4);alb=vec3(.15,.12,.09)*(.6+.8*r);rough=.9;alb*=1.-.55*smoothstep(3.2,1.,P.y);}
ln=normalize(ln);n=normalize(ln*mat3(SC));vec3 lv=mat3(SC)*v;
vec3 F=lampAt(sp);float e=received(F,ln)*smoothstep(-.05,.35,sp.z);
vec3 back=vec3(.0130,.0215,.0245)*sky*1.7; // the night on a surface, almost grey: plastic stays plastic
vec3 haze=AVG*GLOW*.0006*exp(-length(sp-vec3(0,0,12.))*.028)*(.35+.65*max(ln.z,0.))*smoothstep(-12.,2.,sp.z)*sky;
vec3 c=alb*dark*(held(tint(sp)*e*vis+ind*.38*AVG*GLOW+haze)+back);
vec3 r=reflect(-lv,ln);float c0=max(dot(lv,ln),0.),fr=f0+(1.-f0)*pow(1.-c0,5.)*(1.-rough*.75);
float open=smoothstep(.02,.6,vis)*dark;vec3 rw=normalize(r*mat3(SC));
c+=(mirrored(sp,r,rough)*open*2.4+(night(rw)*1.4+vec3(.96,1.26,1.38)*pow(max(dot(rw,MOON),0.),9.))*sky*dark)*fr;
c+=emit;color=vec4(MIRROR>.5?c:film(air(c,P)),1.);}`

// ---- The old wood, drawn once in two pictures: colour and polish; relief and cracks.
export const WOOD_F = HEAD + NOISE + `
in vec2 uv;layout(location=0) out vec4 color;layout(location=1) out vec4 relief;
float grain(vec2 p,float s,out float crack,out float tone){ // p in centimetres: along the plank, across it
  float bend=(fbm(vec2(p.x*.021+s*17.,p.y*.10+s*5.))-.45)*7.5,knot=0.;
  for(int i=0;i<2;i++){vec2 k=vec2((h1(vec2(s*91.,float(i)))-.5)*96.,(h1(vec2(float(i)+4.,s*37.))-.5)*6.4);vec2 d=(p-k)*vec2(.28,1.);float l=length(d);bend+=2.1*exp(-l*l*.55)*sign(d.y+.001);knot=max(knot,smoothstep(.75,.2,l));}
  float y=p.y+bend*.62,ring=fract(y*1.55+.35*vn(vec2(p.x*.03,y*.6+s*9.)));float late=smoothstep(.45,.93,ring)*smoothstep(1.,.95,ring);
  float fibre=vn(vec2(p.x*.35+s*40.,y*4.6))*.65+vn(vec2(p.x*.8,y*8.5+s*11.))*.35;
  float line=abs(fract(y*.41+s*3.+.12*vn(vec2(p.x*.09,s*70.)))-.5);crack=smoothstep(.022,.004,line)*smoothstep(.56,.70,vn(vec2(p.x*.045+s*31.,floor(y*.41+s*3.+.5)*3.7)));
  tone=late*.55+fibre*.45;tone=mix(tone,.05,knot*.8);return late*.55+fibre*.42-crack*1.5-knot*.25;}
void main(){
  float v=uv.y*8.,s=floor(v);vec2 p=vec2((uv.x-.5)*112.,(fract(v)-.5)*10.6);float seed=h1(vec2(s,3.7));
  float c,t,c2,t2;float h=grain(p,seed,c,t);
  // two nails at each end
  vec2 nail=vec2(abs(p.x)-49.5,abs(p.y)-2.6);float nd=length(nail),head=smoothstep(.36,.30,nd);
  float worn=fbm(p*vec2(.05,.22)+seed*50.),pool=smoothstep(.50,.72,fbm(p*vec2(.055,.13)+seed*23.+3.));
  {float hx=grain(p+vec2(.12,0),seed,c2,t2),hy=grain(p+vec2(0,.09),seed,c2,t2);vec2 g=vec2(h-hx,h-hy)*mix(.85,.22,pool)*(1.-head);g+=nail/max(nd,.01)*smoothstep(.34,.30,nd)*smoothstep(.12,.34,nd)*.5*sign(p);relief=vec4(clamp(g*.5+.5,0.,1.),1.-.85*c,h);}
  {vec3 a=mix(vec3(.070,.052,.040),vec3(.360,.305,.245),clamp(t*1.15+.02+(worn-.45)*.9,0.,1.));a=mix(a,a*vec3(.52,.50,.48),pool);a*=1.-.8*c;a=mix(a,vec3(.075,.06,.05),smoothstep(1.5,.2,nd)*.45);a=mix(a,vec3(.10,.095,.09),head);float r=mix(.62,.24,pool)-.10*t;r=mix(r,.34,head);color=vec4(a,r);}
}`
/** The skin of moulded plastic: tiny bumps that repeat. */
export const GRAIN_F = HEAD + NOISE + `in vec2 uv;out vec4 color;float t(vec2 p,float n){vec2 i=floor(p*n),f=p*n-i;f=f*f*(3.-2.*f);
#define Q(a) h1(mod(i+a,n)+n)
return mix(mix(Q(vec2(0)),Q(vec2(1,0)),f.x),mix(Q(vec2(0,1)),Q(vec2(1)),f.x),f.y);}
float s(vec2 p){return t(p,32.)*.6+t(p,64.)*.4;}void main(){float e=1./256.,h=s(uv);color=vec4(vec2(h-s(uv+vec2(e,0)),h-s(uv+vec2(0,e)))*1.6+.5,1.,1.);}`

// ---- The water.
export const WATER_V = HEAD + `layout(location=0) in vec2 p;uniform mat4 VP;uniform vec3 EYE;out vec3 P;void main(){vec2 q=vec2(EYE.x+(p.x-.5)*30000.,mix(EYE.z+60.,EYE.z-14000.,p.y));P=vec3(q.x,0.,q.y);gl_Position=VP*vec4(P,1.);}`
export const WATER_F = HEAD + NOISE + LIGHT + HIDDEN + `
in vec3 P;out vec4 color;uniform sampler2D REF;uniform mat4 MV,DK;uniform vec4 RING[8];uniform vec2 PLANE,HALF;uniform float LIVE;
float swell(vec2 p){float t=TIME;return vn(p*vec2(.042,.105)+vec2(t*.10,t*.23))*.9+.42*vn(p*vec2(.10,.27)+vec2(-t*.21,t*.34)+7.)+.17*vn(p*vec2(.24,.66)+vec2(t*.3,-t*.52)+19.);}
void main(){
  if(hidden()){color=vec4(0);return;}
  vec3 v=EYE-P;float dist=length(v);v/=dist;float far=1./(1.+dist*dist*5e-6);
  float e=.7,h=swell(P.xz);vec2 g=vec2(swell(P.xz+vec2(e,0))-h,swell(P.xz+vec2(0,e))-h)/e*vec2(1.0,.95)*far;float crest=0.;
  for(int i=0;i<8;i++){float a=TIME-RING[i].z;if(RING[i].w<=0.||a<0.||a>6.)continue;vec2 q=P.xz-RING[i].xy;float r=length(q)+1e-3,l=r-a*15.;float A=RING[i].w*exp(-l*l*.05)*exp(-a*.8)*smoothstep(0.,3.,r);g+=q/r*A*sin(l*1.25)*.16;crest+=A;}
  vec3 n=normalize(vec3(-g.x,1.,-g.y));
  float j=h1(gl_FragCoord.xy+fract(TIME)*61.*LIVE);vec4 c=vec4(0);float rowdy=.016+.014*smoothstep(300.,60.,dist);
  for(int i=0;i<8;i++){float k=(float(i)+j)/8.*2.-1.;k*=abs(k)*.6+.4;vec3 r=reflect(-v,normalize(vec3(-g.x+rowdy*.35*sin(float(i)*2.4+j*6.3),1.,-g.y+rowdy*k*1.5)));r.y=abs(r.y)+1e-3;
    // where the ray meets the upright plane through the machine; the mirrored camera sees that point there
    if(r.z<-.02){float t=(PLANE.x-P.z)/r.z;t=t<0.?(PLANE.y-P.z)/r.z:t;if(t>0.){vec3 hit=P+r*t;hit.y+=9.*smoothstep(3.,15.,hit.y);vec4 q=MV*vec4(hit,1.);vec2 u=q.xy/q.w*.5+.5;if(q.w>0.&&max(abs(u.x-.5),abs(u.y-.5))<.5)c+=textureLod(REF,u,clamp(log2(dist*.004+1.),0.,2.));}}}
  c*=.125;c.rgb*=1.+2.*c.rgb;vec2 u0=abs((DK*vec4(P,1.)).xz)-HALF;c=mix(vec4(.0008,.0016,.0018,1.),c,smoothstep(-.6,.2,max(u0.x,u0.y))); // (under the planks the water only sees their dark side)
  {vec3 r=reflect(-v,n);r.y=abs(r.y)+1e-3;c.rgb+=night(r)*(1.-c.a);}
  float cosv=max(dot(v,n),0.),fr=.02+.98*pow(1.-cosv,5.);fr=pow(fr,.52);
  vec3 deep=mix(vec3(.0030,.0118,.0152),vec3(.0052,.0240,.0300),smoothstep(100.,900.,dist));
  // the lamp also goes a little way into the water
  vec3 sp=(SC*vec4(P,1.)).xyz;vec3 F=lampAt(sp);float lit=received(F,mat3(SC)*vec3(0,1,0))*smoothstep(0.,4.,sp.z);
  vec3 k=deep+tint(sp)*lit*vec3(.020,.050,.050)+c.rgb*fr+(AVG*GLOW*.05+vec3(.004,.012,.014))*crest*.35;
  color=vec4(film(air(k,P)),1.);}`

// ---- What is behind everything: mist, and a far bank one can only guess.
export const NIGHT_F = HEAD + NOISE + LIGHT + HIDDEN + `in vec2 uv;out vec4 color;uniform mat3 RAY;
void main(){if(hidden()){color=vec4(0);return;}vec3 d=normalize(RAY*vec3(uv*2.-1.,1.));vec3 c=night(d);float x=atan(d.x,-d.z)*9.,bank=.022+.055*fbm(vec2(x*.55+4.,2.))+.012*vn(vec2(x*4.,9.))+.004*vn(vec2(x*17.,3.));
c*=1.-.34*smoothstep(.014,-.016,d.y-bank)*smoothstep(-.012,.030,d.y);c*=1.+.22*(fbm(vec2(x*.5+TIME*.012,d.y*30.))-.45)*exp(-abs(d.y)*18.);color=vec4(film(air(c,EYE+d*4000.)),1.);}`

// ---- The picture itself, seen by the water.
export const EMIT_V = HEAD + `layout(location=0) in vec2 p;uniform mat4 VP,SW;uniform vec2 HP;out vec2 q;void main(){q=p*2.-1.;gl_Position=VP*SW*vec4(q*HP,0.,1.);}`
export const EMIT_F = HEAD + `in vec2 q;out vec4 color;uniform sampler2D PIC;uniform float GLOW,SOFT;void main(){vec2 a=abs(q);float e=smoothstep(1.,.975,a.x)*smoothstep(1.,.97,a.y);color=vec4(textureLod(PIC,vec2(q.x,-q.y)*.5+.5,SOFT).rgb*GLOW*(1.-.25*dot(q,q)*.5),1.)*e;}`

// ---- The glass, over the living page: it takes light away (alpha) and adds some (rgb).
export const GLASS_V = HEAD + `layout(location=0) in vec3 p;layout(location=1) in vec3 n;uniform mat4 VP;out vec3 P,N;void main(){P=p;N=n;gl_Position=VP*vec4(p,1.);}`
export const GLASS_F = HEAD + NOISE + LIGHT + `
in vec3 P,N;out vec4 color;uniform float TAPE,CUT,PXY,LINE,FILL;uniform vec2 BOW; // FILL: how much of the picture's box the page takes when it does not bend; PXY: how many pixels high the picture is shown
float round0(vec2 p,vec2 h,float r){vec2 q=abs(p)-h+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
vec3 enc(vec3 c){c=max(c,0.);return mix(1.055*pow(c,vec3(.41667))-.055,c*12.92,lessThan(c,vec3(.0031308)));}vec3 dec(vec3 c){c=max(c,0.);return mix(pow((c+.055)/1.055,vec3(2.4)),c/12.92,lessThan(c,vec3(.04045)));}
void main(){
  vec3 d=normalize(P-EYE),o=(SC*vec4(EYE,1.)).xyz,l=mat3(SC)*d;vec2 q=o.xy-l.xy*o.z/l.z,u=q/HP; // u: where this ray meets the picture, -1 to 1
  // the picture follows the bulge: its sides bow out, its corners are round
  vec2 t=u*(1.+u.yx*u.yx*BOW);float px=length(vec2(dFdx(q.y),dFdy(q.y))),s=round0(t*HP,HP,1.15),inside=smoothstep(px*.8,-px*.8,s+.02);
  inside*=1.-smoothstep(-px*.8,px*.8,max(abs(q.x)-HP.x*FILL,abs(q.y)-HP.y*FILL)); // (a flat page is a little smaller than its box: its corners stay whole)
  vec2 uv=vec2(t.x,-t.y)*.5+.5;float through=1.;vec3 add=vec3(0),late0=vec3(0);
  // it turns away towards the rim, and gets darker there
  through*=1.-.22*smoothstep(.45,2.,dot(u*u,u*u)+.25*dot(u,u));through*=.72+.28*smoothstep(.04,-.65,s);
  if(TAPE>0.){ // an old tape, for those who ask for it
    // the lines of the picture, always about three pixels apart
    float lv=log2(max(PXY/LINE,1.)),k=floor(lv),f=lv-k,y=u.y*.5+.5,a=.5+.5*cos(6.28318*y*exp2(k)),b=.5+.5*cos(6.28318*y*exp2(k+1.));through*=1.-.24*TAPE*mix(a,b,smoothstep(.25,.95,f));
    // a slow band that climbs, noise, a torn line near the bottom
    float roll=fract(uv.y+TIME*.075);through*=1.-.085*TAPE*smoothstep(.0,.10,roll)*smoothstep(.30,.12,roll);
    vec2 cell=floor(vec2(uv.x*420.,uv.y*300.));float grain=h1(cell+floor(TIME*24.)*17.)-.5;add+=max(grain,0.)*.055*TAPE;through*=1.+min(grain,0.)*.10*TAPE;
    float foot=smoothstep(.962,.99,uv.y),row=floor(uv.y*170.),beat=floor(TIME*18.),tear=smoothstep(.52,.86,vn(vec2(uv.x*(9.+14.*h1(vec2(row,beat)))+h1(vec2(beat,row))*60.,row*1.7+beat*5.3)));add+=foot*tear*.17*TAPE;through*=1.-foot*.30*TAPE;
    // colour arrives late and spreads
    vec3 pic=textureLod(PIC,uv,1.).rgb,late=textureLod(PIC,uv-vec2(.0085,0.),2.2).rgb,early=textureLod(PIC,uv+vec2(.0065,0.),2.2).rgb;late0=max(vec3(late.r,0.,early.b)-pic*vec3(1,0,1),0.)*vec3(.42,0.,.46)*TAPE;
    // snow, when it begins
    if(CUT>0.){float sn=h1(floor(vec2(uv.x*260.,uv.y*190.))+floor(TIME*60.)*31.),bar=smoothstep(.35,.0,abs(fract(uv.y*1.4+TIME*2.6)-.5));float c=CUT*(.55+.45*bar);through*=1.-c*.86;add+=c*sn*sn*.34;}
  }
  // light spreads a little in thick glass
  vec3 base=textureLod(PIC,uv,4.).rgb;add+=(enc(base+late0+textureLod(PIC,uv,5.).rgb*.05)-enc(base))*GLOW;
  through*=GLOW;add*=GLOW*inside;float alpha=1.-inside*clamp(through,0.,1.);
  // the glass itself is dark, and sends back a little of what it faces: the lit planks below, one paler place in the clouds above, bent by the bulge
  vec3 n=mat3(SC)*normalize(N),r=reflect(l,n);float c0=clamp(-dot(l,n),0.,1.),fr=.035+.965*pow(1.-c0,5.);vec3 w=normalize(r*mat3(SC));
  vec3 env=night(vec3(w.x,abs(w.y),w.z))*2.2+AVG*GLOW*vec3(.30,.26,.20)*smoothstep(.15,-.55,w.y)*smoothstep(-.2,.6,r.z)*.30;
  float cloud=smoothstep(.20,.42,w.y)*smoothstep(.45,.98,dot(normalize(w.xz),vec2(-.966,.26)));
  float rim=(1.-inside)*smoothstep(1.4,.05,s);vec3 sheen=film(air(env*fr+vec3(.0012,.0016,.0017)+tint(vec3(clamp(q,-HP,HP),.6))*rim*.06,P));
  color=vec4(dec(add)+sheen*mix(1.,.12,inside)+vec3(.34,.58,.63)*.062*cloud,alpha);}`

// ---- The last passes.
export const BLUR_F = HEAD + `in vec2 uv;out vec4 color;uniform sampler2D A;uniform vec2 STEP;void main(){vec4 c=texture(A,uv)*.2270270;c+=(texture(A,uv+STEP*1.3846154)+texture(A,uv-STEP*1.3846154))*.3162162;c+=(texture(A,uv+STEP*3.2307692)+texture(A,uv-STEP*3.2307692))*.0702703;color=c;}`
const CODE = `
vec3 enc(vec3 c){c=max(c,0.);return mix(1.055*pow(c,vec3(.41667))-.055,c*12.92,lessThan(c,vec3(.0031308)));}vec3 dec(vec3 c){c=max(c,0.);return mix(pow((c+.055)/1.055,vec3(2.4)),c/12.92,lessThan(c,vec3(.04045)));}
`
/** The solids: what is out of focus is softened, and the halo that a bright screen makes in a lens is added. This picture is kept as long as nothing moves. Its alpha: how much of the place the solids cover; inside `HOLE`, how much the glass hides of the page. */
export const STILL_F = HEAD + CODE + `
out vec4 color;uniform sampler2D A,Z,HALO;uniform vec2 FROM,INV,LAST,WHOLE,PROJ;uniform vec4 HOLE;uniform float BASE,FOCUS,LENS,DPR; // FROM: from a dot of the picture to the dot that was drawn for it; LAST: the last one that was; WHOLE: the window, in dots; BASE: its lowest row
vec2 near(vec2 u){return clamp(u,.5*INV,LAST);}
float depth(vec2 u){float z=texture(Z,near(u)).r;return z>.99999?0.:(z*2.-1.+PROJ.x)/PROJ.y;} // one over the distance; 0: nothing there
float blur(float d){return d==0.?2.*DPR:min(abs(1./FOCUS-d)*LENS*WHOLE.y,4.*DPR);}
void main(){
  vec2 at=gl_FragCoord.xy,uv=(at+FROM)*INV,win=(at-vec2(0.,BASE))/WHOLE;vec4 c=texture(A,uv);float d=depth(uv),b=blur(d);
  bool glass=all(greaterThan(win,HOLE.xy))&&all(lessThan(win,HOLE.zw));vec2 e=b*INV;
  if(!glass&&b>.7*DPR&&(d>0.||max(max(depth(uv+e),depth(uv-e)),max(depth(uv+vec2(e.x,-e.y)),depth(uv+vec2(-e.x,e.y))))>0.)){float m=floor(9.+b*1.4/DPR),w=1.;vec4 s=c;
    for(float i=0.;i<m;i++){float r=sqrt((i+.7)/m),t=i*2.39996;vec2 o=uv+vec2(cos(t),sin(t))*r*e;vec4 q=texture(A,near(o));float k=smoothstep(r*b-1.5*DPR,r*b+.5*DPR,max(blur(depth(o)),.3*DPR))*(1.+.66*(q.r+q.g+q.b));s+=q*k;w+=k;}
    c=s/w;}
  vec3 halo=texture(HALO,win).rgb;color=vec4(mix(c.rgb+halo*.9,dec(enc(c.rgb)+halo*.35),glass?1.-c.a:0.),c.a);}`
/** The water and the night, softened by their distance alone: `ROW` gives the slope of the look for each row, and with it how far the water is. */
export const SOFT_F = HEAD + `in vec2 uv;out vec4 color;uniform sampler2D A;uniform vec2 SIZE,ROW;uniform float UP,FOCUS,LENS;
void main(){vec4 c=texture(A,uv);float y=uv.y*ROW.x+ROW.y,b=min(abs(1./FOCUS-max(-y/UP,0.))*LENS,1.)*SIZE.y;if(c.a<.5){color=vec4(0);return;}if(b<.7||y>b/SIZE.y*ROW.x){color=c;return;}
  float m=min(22.,floor(9.+b*1.6)),l=clamp(log2(b*.4),0.,1.6),w=0.;vec3 s=vec3(0);for(float i=0.;i<m;i++){float r=sqrt((i+.5)/m),t=i*2.39996;vec4 q=textureLod(A,uv+vec2(cos(t),sin(t))*r*b/SIZE,l);float k=1.+.66*(q.r+q.g+q.b);s+=q.rgb*k;w+=q.a*k;}
  color=vec4(s/w,1.);}`
/** What one sees: the solids over the water (two pictures of them while the light changes, `T` from the first to the second), then grain. Where the page is, only what the glass adds. */
export const FILM_F = HEAD + NOISE + CODE + `
in vec2 uv;out vec4 color;uniform sampler2D A,B,WATER;uniform vec2 KA,KB;uniform vec4 HOLE;uniform float T,ROWS,PULSE,TIME,LIVE;
vec4 still(sampler2D t,vec2 k){return texture(t,vec2(uv.x*k.x,1.-(1.-uv.y)*k.y));}
void main(){
  vec4 s=vec4(0);if(1.-uv.y<ROWS){s=still(B,KB);if(T<1.)s=mix(still(A,KA),s,T);}
  vec3 c=s.rgb*PULSE;float page=0.;if(all(greaterThan(uv,HOLE.xy))&&all(lessThan(uv,HOLE.zw)))page=1.-s.a;else c+=texture(WATER,uv).rgb*(1.-s.a);
  vec2 q=(uv-.5)*vec2(1.05,1.);c=enc(c)*(1.-.5*dot(q,q)*(1.-page));
  c+=(h1(gl_FragCoord.xy+fract(TIME*LIVE)*vec2(311.,173.))+h1(gl_FragCoord.yx*1.7+fract(TIME*LIVE*1.3)*91.)-1.)*.020*(1.-page);color=vec4(max(c,0.),1.-page);}`

// ---- The baking: for each point of the solids, how much of the lamp it sees, what the other surfaces send it, how much night sky.
export const BAKE_F = HEAD + `
layout(location=0) out vec4 A;layout(location=1) out vec4 B;
uniform sampler2D WHERE,WAY,BOX;uniform mat4 G[3],GI[3];uniform ivec4 R;uniform vec4 HULL[2];uniform mat4 SW;uniform vec2 HP;uniform int FIRST,MANY;
/** Points spread evenly, the same for every place: no speckle, and what is missing is missing smoothly. */
float seq(int i,float a,float s){return fract(s+a*float(i));}
void enter(int g,vec3 o,vec3 d,inout vec3 lo,inout vec3 ld){lo=(GI[g]*vec4(o,1.)).xyz;ld=mat3(GI[g])*d;ld=mix(ld,vec3(1e-5),lessThan(abs(ld),vec3(1e-5)));}
ivec2 span(int g){return g==0?ivec2(0,R.x):g==1?ivec2(R.x,R.y):ivec2(R.y,R.z);}
vec2 slab(vec3 o,vec3 k,vec3 c,vec3 h){vec3 m=k*(o-c),q=abs(k)*h,a=-m-q,b=-m+q;return vec2(max(max(a.x,a.y),a.z),min(min(b.x,b.y),b.z));}
bool stopped(vec3 o,vec3 d,float far){for(int g=0;g<3;g++){vec3 lo,ld;enter(g,o,d,lo,ld);vec3 k=1./ld;if(g>0){vec2 s=slab(lo,k,vec3(0.,HULL[g-1].w,g==1?-18.:0.),HULL[g-1].xyz);if(s.x>s.y||s.y<0.||s.x>far)continue;}ivec2 r=span(g);
  for(int i=r.x;i<r.y;i++){vec2 s=slab(lo,k,texelFetch(BOX,ivec2(0,i),0).xyz,texelFetch(BOX,ivec2(1,i),0).xyz);if(s.x<s.y&&s.x>0.&&s.x<far)return true;}}return false;}
float nearest(vec3 o,vec3 d,out vec3 n,out float tone){float t=1e9;n=vec3(0);tone=0.;for(int g=0;g<3;g++){vec3 lo,ld;enter(g,o,d,lo,ld);vec3 k=1./ld;if(g>0){vec2 s=slab(lo,k,vec3(0.,HULL[g-1].w,g==1?-18.:0.),HULL[g-1].xyz);if(s.x>s.y||s.y<0.||s.x>t)continue;}ivec2 r=span(g);
  for(int i=r.x;i<r.y;i++){vec4 c=texelFetch(BOX,ivec2(0,i),0),h=texelFetch(BOX,ivec2(1,i),0);vec2 s=slab(lo,k,c.xyz,h.xyz);if(s.x<s.y&&s.x>0.&&s.x<t){t=s.x;vec3 q=(lo+ld*t-c.xyz)/h.xyz,a=abs(q);n=a.x>a.y&&a.x>a.z?vec3(sign(q.x),0,0):a.y>a.z?vec3(0,sign(q.y),0):vec3(0,0,sign(q.z));n=mat3(G[g])*n;tone=c.w;}}}return t;}
vec3 lobe(vec3 n,float u,float v){float s=n.z>=0.?1.:-1.,a=-1./(s+n.z),b=n.x*n.y*a;vec3 t=vec3(1.+s*n.x*n.x*a,s*b,-s*n.x),w=vec3(b,s+n.y*n.y*a,-n.y);float r=sqrt(u),p=6.2831853*v;return t*r*cos(p)+w*r*sin(p)+n*sqrt(max(0.,1.-u));}
/** From one point of the lamp: what arrives if nothing stands between (x), and what does arrive (y). */
vec2 lamp(vec3 p,vec3 n,float u,float v){vec3 l=(SW*vec4((u*2.-1.)*HP.x,(v*2.-1.)*HP.y,0.,1.)).xyz-p;float d=length(l);l/=d;float w=max(dot(n,l),0.)*max(-dot(SW[2].xyz,l),0.)*4.*HP.x*HP.y/(3.14159265*(d*d+1.));if(w<1e-6)return vec2(0);return vec2(w,stopped(p,l,d-.05)?0.:w);}
float skyAt(vec3 d){float e=max(d.y,0.);return ((.30+.9*exp(-e*4.))*mix(1.,.35,smoothstep(-.2,.75,d.z))+3.4*pow(max(dot(d,vec3(.503,.503,-.703)),0.),5.))*(d.y<0.?.22:1.);}
void main(){
  ivec2 c=ivec2(gl_FragCoord.xy);vec4 w=texelFetch(WHERE,c,0);if(w.w<.5){A=B=vec4(0);return;}vec3 N=normalize(texelFetch(WAY,c,0).xyz),P=w.xyz+N*.07;
  vec2 dir=vec2(0);float ind=0.,warm=0.,sky=0.;
  for(int k=0;k<MANY;k++){int i=FIRST+k;dir+=lamp(P,N,seq(i,.7548776662,.13),seq(i,.5698402910,.41));
    vec3 p=P,n=N;float thr=1.;
    for(int b=0;b<3;b++){vec3 d=b==0?lobe(n,seq(i,.8191725134,.27),seq(i,.6710436067,.63)):lobe(n,seq(i*3+b,.7548776662,.77),seq(i*3+b,.5698402910,.19)),m;float tone;float t=nearest(p,d,m,tone);if(t>1e8){sky+=thr*skyAt(d);break;}
      thr*=tone;if(thr<.02)break;p+=d*t+m*.02;n=m;float e=lamp(p,n,seq(i*2+b,.8191725134,.51),seq(i*2+b,.6710436067,.07)).y;ind+=thr*e;warm+=thr*e*tone;}}
  float q=1./float(MANY);A=vec4(vec3(ind,ind*.93,ind*.80)*q,dir.x>1e-6?dir.y/dir.x:0.);B=vec4(sky*q,dir.x*q,0.,1.);}`
