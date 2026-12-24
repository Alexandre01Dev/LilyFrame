// The programs. Colours are linear from end to end; `show` turns them into what a screen wants, at the very end.
const HEAD = `#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
layout(std140) uniform World{vec4 lo[64],hi[64],tint[64],chart[320];};
`;
const FACE = `layout(location=0) in vec4 a0;layout(location=1) in vec4 a1;layout(location=2) in vec4 a2;layout(location=3) in vec4 a3;layout(location=4) in vec4 a4;layout(location=5) in vec4 a5;layout(location=6) in uvec2 a6;
`;
const SHOW = `uniform float Expo,Raw;
float grain(vec2 p){p=fract(p*vec2(.12334,.45621)+.317);p+=dot(p,p+45.32);return (fract(p.x*p.y*17.)-.5)/255.;}
vec3 show(vec3 c){if(Raw>.5)return c;c*=Expo;float t=max(c.r,max(c.g,c.b));if(t>.7){float b=.7+.3*tanh((t-.7)/.42);c=mix(c*(b/t),vec3(b),.55*(1.-exp(-max(t-1.05,0.)*.55)));}return mix(c*12.92,1.055*pow(max(c,1e-5),vec3(1./2.4))-.055,step(.0031308,c));}
`;
// The sky by the height of the eyes, and the fog, which is the sky at the horizon.
const SKY = `uniform vec3 Low,High;
vec3 sky(float up){up=max(up,0.);return mix(Low,High,1.-exp(-up*3.4));}
`;
const FOG = `uniform vec4 Eye;uniform float U,Stand,Mist;
float fog(vec3 p){if(Eye.w<1e-5)return 0.;float d=max(length(p-Eye.xyz/Eye.w)-1./Eye.w+Stand*8.*U,0.)/U;return 1.-exp(-pow(d*Mist,1.25));}
`;
// The shadow of a box, exact: a ray towards the moon passes six edges of it, and each edge is as soft as it is far.
const SHADE = `uniform vec3 Moon;
float shade(vec3 p,uvec2 shadows){float lit=1.;vec3 inv=1./Moon,a=abs(Moon),k=a*a.yzx/sqrt(a*a+a.yzx*a.yzx);
for(int h=0;h<2;h++){uint b=h==0?shadows.x:shadows.y;for(int g=0;g<32&&b!=0u;g++){uint low=b&(~b+1u);b^=low;int i=int(floatBitsToUint(float(low))>>23)-127+32*h;
vec3 s=(lo[i].xyz-p)*inv,e=(hi[i].xyz-p)*inv,n=min(s,e),f=max(s,e);if(min(f.x,min(f.y,f.z))<=0.)continue;
vec3 A=n-f.yzx,B=n.yzx-f,wa=max((n+f.yzx)*.5,0.)*.045+.6,wb=max((n.yzx+f)*.5,0.)*.045+.6;A=1.-smoothstep(-wa,wa,A*k);B=1.-smoothstep(-wb,wb,B*k);
lit*=1.-A.x*A.y*A.z*B.x*B.y*B.z;}}return lit;}
`;

export const FACES_V = HEAD + FACE + `uniform mat4 View;uniform float Turned,Level;out vec3 p;out vec2 ab;flat out vec3 N,along,down,tone;flat out vec4 spot,door,kind;flat out vec2 size;flat out uvec2 shadows;
void main(){vec2 c=vec2(gl_VertexID&1,gl_VertexID>>1);ab=c;p=a0.xyz+a1.xyz*c.x+a2.xyz*c.y;size=vec2(length(a1.xyz),length(a2.xyz));along=a1.xyz/size.x;down=a2.xyz/size.y;N=cross(along,down);tone=a3.rgb;spot=a4;door=a5;kind=vec4(a0.w,a1.w,a2.w,0.);shadows=a6;
gl_Position=View*vec4(p.xy,Turned>.5?2.*Level-p.z:p.z,1.);}`;

export const FACES_F = HEAD + SHOW + SKY + FOG + SHADE + `in vec3 p;in vec2 ab;flat in vec3 N,along,down,tone;flat in vec4 spot,door,kind;flat in vec2 size;flat in uvec2 shadows;out vec4 o;
uniform sampler2D Flat,Light,Mirror,Polish;uniform vec2 LightSize,Page,Res;uniform float Near,Left,Lamp,T,Pale,Level,Gloss;uniform vec3 MoonC,SkyC,Glow;uniform vec4 Ring[12];uniform vec3 Right,Down;
// rings on the water, where someone steps
vec2 slope(vec2 q){vec2 g=vec2(0.);for(int i=0;i<12;i++){float a=T-Ring[i].z;if(Ring[i].w<=0.||a<0.||a>7.)continue;vec2 d=(q-Ring[i].xy)/U;float r=length(d)+1e-4,l=r-a*2.1;g+=d/r*Ring[i].w*exp(-l*l*3.4)*exp(-a*.72)*sin(l*12.5)*smoothstep(0.,.12,r);}return g;}
// the light inside a room, seen through its door: a floor, walls and a ceiling, and the eye finds which one it sees
vec3 room(vec2 q,vec3 v){vec3 d=vec3(dot(v,along),dot(v,down),-dot(v,N));d+=vec3(1e-5);vec3 inv=1./d;float deep=door.z*1.15;vec2 t=max(-q*inv.xy,(door.zw-q)*inv.xy);float back=deep*inv.z,k=min(min(t.x,t.y),back);vec3 h=vec3(q,0.)+d*k;float in_=clamp(h.z/deep,0.,1.);
float w=k==back?1.:k==t.y?(d.y>0.?.66:.86):.74;vec2 e=min(h.xy,door.zw-h.xy)/door.z;float corner=k==back?min(e.x,e.y):min(k==t.y?e.x:e.y,1.-in_);
if(Pale>.5){float up=clamp(1.-h.y/door.w,0.,1.);return mix(Glow,Glow*.16,1.-exp(-up*2.2));}
return Glow*.7*w*(.72+.28*in_)*(1.-.2*exp(-corner*14.));}
void main(){
vec2 q0=p.xy/Page,qx=dFdx(q0),qy=dFdy(q0);
vec3 v=p*Eye.w-Eye.xyz;v=normalize(v);float up=step(.5,N.z);
vec2 at=ab*spot.zw;if(kind.x<.5)at=clamp(at,vec2(.5),spot.zw-.5);vec4 li=spot.z>0.?texture(Light,(spot.xy+at)/LightSize):vec4(0.,0.,0.,1.);
float m=max(dot(N,Moon),0.);if(m>0.&&(shadows.x|shadows.y)!=0u)m*=shade(p+N*.4,shadows);
// (a dark stone is polished: it takes some of the light that a pale one would)
vec3 l=li.rgb*Lamp;l/=1.+.55*max(l.r,max(l.g,l.b)); // (near a door a wall is bright, never brighter than its paint allows)
vec3 c=tone*(MoonC*m+SkyC*li.a+l)+vec3(.030,.052,.062)*(l+SkyC*li.a*.5*Near)*(1.-Pale)*smoothstep(.03,.012,max(tone.r,max(tone.g,tone.b)))*step(kind.x,1.5);
if(kind.y>0.){float e=1.-.22*smoothstep(.5,0.,min(min(ab.x,1.-ab.x),min(ab.y,1.-ab.y)*1.4));c=tone*mix(1.,kind.y*e,Near*(1.-up*.55));}
if(door.z>0.){vec2 q=ab*size-door.xy,f=fwidth(ab*size);vec2 s=clamp(q/f+.5,0.,1.);s.x*=clamp((door.z-q.x)/f.x+.5,0.,1.);c=mix(c,room(clamp(q,vec2(0.),door.zw),v),s.x*s.y);}
if(kind.x>.5&&kind.x<1.5){ // the ground: polished, laid in squares
vec2 g=vec2(p.x-Left,p.y)/U,f=fwidth(g)+1e-5,l=abs(fract(g-.5)-.5);float w=.011,line=max(clamp((w-l.x)/f.x+.5,0.,1.)*min(1.,2.*w/f.x),clamp((w-l.y)/f.y+.5,0.,1.)*min(1.,2.*w/f.y));
float s=pow(1.-max(-v.z,0.),5.),k=(.03+.62*s)*(1.-Pale*.55);vec2 uv=gl_FragCoord.xy/Res;
// (the stone scatters what it mirrors: the foot of a block is sharp, its top is soft, and longer than it is wide)
float up=textureLod(Polish,uv,3.).a*8.*U,far=Eye.w<1e-5?0.:up/(Eye.z/Eye.w+up),lod=log2(1.+Gloss*.03*far);vec3 r=vec3(0.);for(int i=0;i<9;i++){float y=(float(i)-4.)/4.;r+=textureLod(Polish,uv+vec2(0.,y*.05*far),lod).rgb*(1.-.45*y*y);}r/=7.3125;
c=mix(c,r,k*Near);c*=1.-line*Near*mix(.42,.14,Pale);}
if(kind.x>1.5){ // still water: from above its own dark, from near a mirror
vec2 g=slope(p.xy),ahead=normalize(v.xy+1e-6);vec3 n=normalize(vec3(-g*.2,1.));float s=.02+.98*pow(1.-max(-dot(v,n),0.),5.);vec2 uv=gl_FragCoord.xy/Res+vec2(dot(g,Right.xy)*.016,dot(g,ahead)*.045);
c=mix(tone,textureLod(Mirror,uv,0.).rgb,clamp(s,0.,1.))+Low*max(-dot(g,ahead),0.)*.2*(1.-Pale);}
float past=Near<.004?1.:0.;bool page=p.x>=-past&&p.y>=-past&&p.x<=Page.x+past&&p.y<=Page.y+past; // (flat, one point more: the edge of the page may fall between two samples)
c=mix(c,Low,fog(p));o=vec4(show(c)+grain(gl_FragCoord.xy)*(1.-Raw),Raw>.5?clamp((p.z-Level)/(8.*U),0.,1.):1.);
if(up>.5&&page&&Raw<.5){float k=smoothstep(.0,.42,Near);if(k<1.)o.rgb=mix(textureGrad(Flat,q0,qx,qy).rgb,o.rgb,k);}

}`;

export const SKY_V = `#version 300 es
uniform mat3 Ray;out vec3 d;void main(){vec2 q=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);d=Ray*vec3(q,1.);gl_Position=vec4(q,.99999,1.);}`;
export const SKY_F = `#version 300 es
precision highp float;in vec3 d;out vec4 o;uniform float Turned;
` + SHOW + SKY + `void main(){float up=normalize(d).z;if(Turned>.5)up=-up;o=vec4(show(sky(up))+grain(gl_FragCoord.xy)*(1.-Raw),1.);}`;

export const WORDS_V = `#version 300 es
layout(location=0) in vec4 a0;layout(location=1) in vec4 a1;layout(location=2) in vec4 a2;layout(location=3) in vec4 a3;layout(location=4) in vec4 a4;uniform mat4 View;uniform float Turned,Level;out vec3 p;out vec2 uv;flat out vec4 ink;
void main(){vec2 c=vec2(gl_VertexID&1,gl_VertexID>>1);p=a0.xyz+a1.xyz*c.x+a2.xyz*c.y;uv=a3.xy+a3.zw*c;ink=a4;gl_Position=View*vec4(p.xy,Turned>.5?2.*Level-p.z:p.z,1.);
if(Turned>.5&&abs(a2.z)<1e-3)gl_Position=vec4(9.,9.,9.,1.);}`; // (words that lie flat are never seen in the water)
export const WORDS_F = `#version 300 es
precision highp float;precision highp sampler2D;in vec3 p;in vec2 uv;flat in vec4 ink;out vec4 o;uniform sampler2D Ink;uniform vec2 InkSize;uniform float Seen;
` + SHOW + SKY + FOG + `// The picture of the letters, read softly (four looks instead of one): magnified, their edges stay smooth.
float near(vec2 q){vec2 c=floor(q-.5)+.5,f=q-c,f2=f*f,f3=f2*f,a=(1.-f)*(1.-f)*(1.-f)/6.,b=(4.-6.*f2+3.*f3)/6.,d=f3/6.,h=a+b,k=1.-h,l=(c-1.+b/h)/InkSize,r=(c+1.+d/k)/InkSize;
return h.y*(h.x*textureLod(Ink,l,0.).r+k.x*textureLod(Ink,vec2(r.x,l.y),0.).r)+k.y*(h.x*textureLod(Ink,vec2(l.x,r.y),0.).r+k.x*textureLod(Ink,r,0.).r);}
// One dot of the screen covers a long and narrow piece of that picture when the letters lie on the ground: several looks along it, each cut sharp, then their mean.
void main(){vec2 t=uv*InkSize,X=dFdx(t),Y=dFdy(t);float x=length(X),y=length(Y),m=max(x,y),n=min(x,y),a=texture(Ink,uv).r,looks=m<.7?1.:ink.w>1.?0.:6.;
if(n<.8&&looks>0.){float s=0.;for(float i=0.;i<looks;i++)s+=clamp((near(t+(x>y?X:Y)*((i+.5)/looks-.5))-.5)/max(n*.62,.02)+.5,0.,1.);a=mix(s/looks,a,max(smoothstep(.45,.8,n),smoothstep(14.,26.,m)));}
if(a<.004)discard;o=vec4(show(mix(ink.rgb,Low,fog(p))),1.)*a*Seen*min(ink.w,1.);}`;

/** The title: one box for each line, and in it the letters, found by following the ray of each dot (sign.js). Only the far sides of the box are drawn: each dot once. */
export const SIGN_V = `#version 300 es
layout(location=0) in vec4 a0;layout(location=1) in vec4 a1;layout(location=2) in vec4 a2;layout(location=3) in vec4 a3;layout(location=4) in vec4 a4;uniform mat4 View;uniform float Turned,Level;uniform highp vec4 Eye;
out vec3 p;flat out vec3 C,A,D,B,size;flat out float point;flat out vec4 spot;
void main(){int f=gl_InstanceID%6,axis=f>>1;float e=float(f&1);vec2 c=vec2(gl_VertexID&1,gl_VertexID>>1);vec3 q=axis==0?vec3(e,c):axis==1?vec3(c.x,e,c.y):vec3(c,e);p=a0.xyz+a1.xyz*q.x+a2.xyz*q.y+a3.xyz*q.z;
size=vec3(length(a1.xyz),length(a2.xyz),length(a3.xyz));C=a0.xyz;A=a1.xyz/size.x;D=a2.xyz/size.y;B=a3.xyz/size.z;point=a0.w;spot=a4;
vec3 h=Eye.xyz-C*Eye.w;float a=axis==0?dot(h,A):axis==1?dot(h,D):dot(h,B);bool near=e<.5?a<0.:a>size[axis]*Eye.w;gl_Position=near?vec4(9.,9.,9.,1.):View*vec4(p.xy,Turned>.5?2.*Level-p.z:p.z,1.);}`;
export const SIGN_F = `#version 300 es
precision highp float;precision highp sampler2D;in vec3 p;flat in vec3 C,A,D,B,size;flat in float point;flat in vec4 spot;out vec4 o;
uniform sampler2D Edge;uniform vec2 EdgeSize;uniform mat4 View;uniform float Turned,Level,Dot;uniform vec3 Moon,MoonC,SkyC,Ink,Stone;
` + SHOW + SKY + FOG + `// how far the nearest edge of a letter is, and which way is out of it
float away(vec2 q){return textureLod(Edge,(spot.xy+q/size.xy*spot.zw)/EdgeSize,0.).r*point;}
vec2 out_(vec2 q){float e=1.5*size.x/spot.z;vec2 g=vec2(away(q+vec2(e,0.))-away(q-vec2(e,0.)),away(q+vec2(0.,e))-away(q-vec2(0.,e)));return g/(length(g)+1e-6);}
// a side: the moon, unless another letter stands before it, and the sky, less of it in the hollow of a letter
vec3 side(vec2 q,float z,vec2 n){vec3 N=A*n.x+D*n.y,l=vec3(dot(Moon,A),dot(Moon,D),dot(Moon,B));float m=max(dot(N,Moon),0.),k=1.,s=.02*U,last=-.003*U,end=((l.z>0.?size.z:0.)-z)/l.z,v=length(l.xy);
// (only what the ray comes nearer to can shade it; between two strides it may pass closer than at either end: how close is worked out from both)
if(m>0.)for(int i=0;i<26&&s<end&&k>.004;i++){float e=away(q+l.xy*s);if(e<last){float y=e>0.?e*e/(2.*last):0.,d=y>0.?sqrt(e*e-y*y):e;k=min(k,smoothstep(-.02,.08,d/(max(s*v-y,0.)+.1*U)));}last=max(e,0.);s+=max(e*.7,.02*U)/v;}
return Stone*(MoonC*m*k+SkyC*(.55+.45*N.z)*(.3+.7*clamp(away(q+n*.16*U)/(.16*U),0.,1.)));}
// what one ray finds: its colour times how much of it a letter covers, that part, and the place
vec4 look(vec3 p,float fine,out vec3 at){vec3 d=normalize(p*Eye.w-Eye.xyz),i=p-C,q=vec3(dot(i,A),dot(i,D),dot(i,B)),r=vec3(dot(d,A),dot(d,D),dot(d,B));r+=vec3(lessThan(abs(r),vec3(1e-6)))*2e-6;
vec3 n=min(-q/r,(size-q)/r);float t=max(n.x,max(n.y,n.z));bool face=t==n.z;if(Eye.w>1e-5){float e=-length(p-Eye.xyz/Eye.w);if(e>t){t=e;face=false;}}
vec3 h=p+d*t;q+=r*t;float w=(View*vec4(h.xy,Turned>.5?2.*Level-h.z:h.z,1.)).w*Dot*fine,v=length(r.xy),e=away(q.xy),full=0.,rest=0.;vec2 g=vec2(0.),c=q.xy;vec3 lit=vec3(0.);at=h;
#define WIDE w*sqrt(1.+pow(dot(g,r.xy)/r.z,2.))
if(face){g=out_(q.xy);full=clamp(.5-e/(WIDE),0.,1.);}
if(full<1.&&v>1e-5){vec2 k=r.xy/v;float end=-t*v,s=0.,m=1e9;bool met=false;if(face&&e<.5*w){c+=g*(.5*w-e);e=.5*w;}
for(int j=0;j<48;j++){if(e<.08*w){met=true;break;}m=min(m,e);if(s>=end)break;s=min(end,s+max(e*.96,.06*w));e=away(c+k*s);}
g=out_(c+k*s);if(met)for(float j=.5;j<20.;j*=2.)m=min(m,away(c+k*min(end,s+j*w)));rest=clamp(.5-m/(s>=end-.5*w?WIDE:w),0.,1.);
if(rest>0.){if(full<.5)at=h+d*(s/v);lit=side(c+k*s,q.z+r.z*s/v,g);}}
vec3 x=(full>0.?(r.z>0.?Ink:Stone*(MoonC*max(dot(B,Moon),0.)+SkyC)):vec3(0.))*full+lit*(1.-full)*rest;float a=full+(1.-full)*rest;return vec4(mix(x,Low*a,fog(at)),a);}
// (four rays for one dot: the edges between the sides are smooth too; one is enough in a mirror. The dot is as near as the nearest of them.)
void main(){vec3 X=dFdx(p),Y=dFdy(p),at;vec4 all=vec4(0.),z,first=vec4(0.,0.,1.,1.);int n=Raw>.5?1:4;for(int i=0;i<n;i++){vec2 k=n<2?vec2(0.):vec2(i==0?-.125:i==1?.375:i==2?.125:-.375,i==0?-.375:i==1?-.125:i==2?.375:.125);vec4 c=look(p+X*k.x+Y*k.y,n<2?1.:.7,at);all+=c;z=View*vec4(at.xy,Turned>.5?2.*Level-at.z:at.z,1.);if(c.a>.02&&z.z*first.w<first.z*z.w)first=z;}
if(all.a<.01)discard;o=vec4(show(all.rgb/all.a),1.)*all.a/float(n);gl_FragDepth=clamp(first.z/first.w*.5+.5,0.,1.);}`;

/** The light of the lamps and of the sky, worked out once for every spot of every face: rays, and the exact light of a lit rectangle. */
export const BAKE_V = HEAD + FACE + `uniform vec2 Size;out vec3 p;flat out vec3 N;flat out float own;
void main(){vec2 c=vec2(gl_VertexID&1,gl_VertexID>>1);p=a0.xyz+a1.xyz*c.x+a2.xyz*c.y;N=normalize(cross(a1.xyz,a2.xyz));own=a2.w;if(N.z>.5&&own<0.)p.z=0.;gl_Position=vec4(a4.z>0.?(a4.xy+a4.zw*c)/Size*2.-1.:vec2(9.),0.,1.);}`;
export const BAKE_F = HEAD + `in vec3 p;flat in vec3 N;flat in float own;out vec4 o;
uniform int Count,Lamps,Pass;uniform vec4 lampLo[12],lampHi[12],lampGlow[12],Ground;uniform vec3 Moon,Land;uniform vec2 Size,Page;uniform float U,MoonK,Foot;uniform sampler2D Before;
const int RAYS=16,SPOTS=12;const vec2 GOLD=vec2(.7548776662466927,.5698402909980532);
float grey(vec3 c){return dot(c,vec3(.3,.59,.11));}
bool blocked(vec3 a,vec3 d,int skip){vec3 inv=1./(d+1e-6);for(int i=0;i<Count;i++){if(i==skip)continue;vec3 s=(lo[i].xyz-a)*inv,e=(hi[i].xyz-a)*inv,n=min(s,e),f=max(s,e);float t=max(n.x,max(n.y,n.z)),u=min(f.x,min(f.y,f.z));if(t<u&&u>1e-4&&t<.999)return true;}return false;}
float side(vec3 a,vec3 b){vec3 c=cross(a,b);float l=length(c);return l<1e-7?0.:acos(clamp(dot(a,b),-1.,1.))*dot(c,N)/l;}
vec3 facing(float k){return k<1.5?vec3(0.,1.,0.):k<2.5?vec3(-1.,0.,0.):k<3.5?vec3(0.,-1.,0.):vec3(1.,0.,0.);}
vec4 lightAt(vec4 c,vec2 q){return textureLod(Before,(c.xy+clamp(q*c.zw,vec2(.5),c.zw-.5))/Size,0.);}
void main(){vec3 a=p;int me=int(own);
if(me<0)for(int i=0;i<Count;i++){vec3 l=lo[i].xyz,h=hi[i].xyz;if(a.x>l.x&&a.x<h.x&&a.y>l.y&&a.y<h.y){vec4 e=vec4(a.x-l.x,h.x-a.x,a.y-l.y,h.y-a.y);float m=min(min(e.x,e.y),min(e.z,e.w));if(m==e.x)a.x=l.x-.02*U;else if(m==e.y)a.x=h.x+.02*U;else if(m==e.z)a.y=l.y-.02*U;else a.y=h.y+.02*U;break;}}
a.z=max(a.z,.004*U);a+=N*.012*U;vec3 X=abs(N.z)>.5?vec3(1.,0.,0.):vec3(-N.y,N.x,0.),Y=cross(N,X),lamp=vec3(0.);float open=0.;
for(int k=0;k<RAYS;k++){vec2 r=fract(.5+float(Pass*RAYS+k)*GOLD);float s=sqrt(r.y),w=6.2831853*r.x;vec3 d=X*(s*cos(w))+Y*(s*sin(w))+N*sqrt(1.-r.y)+1e-6,inv=1./d;float t=1e9;int hit=-1;vec3 n0;
for(int i=0;i<Count;i++){if(i==me)continue;vec3 u=(lo[i].xyz-a)*inv,e=(hi[i].xyz-a)*inv,n=min(u,e),f=max(u,e);float m=max(n.x,max(n.y,n.z));if(m>0.&&m<min(f.x,min(f.y,f.z))&&m<t){t=m;hit=i;n0=n;}}
float g=d.z<0.?-a.z*inv.z:1e9;
if(g<t){vec3 q=a+d*g;if(q.x>0.&&q.y>0.&&q.x<Page.x&&q.y<Page.y){vec4 b=lightAt(Ground,q.xy/Page);lamp+=Land*b.rgb;open+=grey(Land)*b.a;if(!blocked(q+vec3(0.,0.,.02*U),Moon*1e4,-1))open+=grey(Land)*MoonK*Moon.z;}else open+=.10;}
else if(hit<0)open+=1.;
else{vec3 q=a+d*t,l=lo[hit].xyz,h=hi[hit].xyz,z=h-l,n;int f;vec2 c;float v=(h.z-q.z)/(h.z-Foot);if(t==n0.z){f=0;n=vec3(0.,0.,1.);c=(q.xy-l.xy)/z.xy;}else if(t==n0.y){if(d.y<0.){f=1;n=vec3(0.,1.,0.);c=vec2((q.x-l.x)/z.x,v);}else{f=3;n=vec3(0.,-1.,0.);c=vec2((h.x-q.x)/z.x,v);}}else if(d.x>0.){f=2;n=vec3(-1.,0.,0.);c=vec2((q.y-l.y)/z.y,v);}else{f=4;n=vec3(1.,0.,0.);c=vec2((h.y-q.y)/z.y,v);}
vec4 b=lightAt(chart[hit*5+f],c);lamp+=tint[hit].rgb*b.rgb;float m=max(dot(n,Moon),0.);if(m>0.&&blocked(q+n*.02*U,Moon*1e4,hit))m=0.;open+=grey(tint[hit].rgb)*(b.a+m*MoonK);}}
lamp/=float(RAYS);open/=float(RAYS);
for(int j=0;j<Lamps;j++){vec3 L=facing(lampHi[j].w);if(dot(a-lampLo[j].xyz,L)<=.001*U)continue;vec3 l=max(lampLo[j].xyz,mix(vec3(-1e6),a,max(N,0.))),h=min(lampHi[j].xyz,mix(vec3(1e6),a,max(-N,0.)));if(any(greaterThan(l,h)))continue;
vec3 z=h-l,A=abs(L.x)>.5?vec3(0.,z.y,0.):vec3(z.x,0.,0.),B=vec3(0.,0.,z.z),v0=normalize(l-a),v1=normalize(l+A-a),v2=normalize(h-a),v3=normalize(l+B-a);float e=abs(side(v0,v1)+side(v1,v2)+side(v2,v3)+side(v3,v0))/6.2831853;if(e<2e-4)continue;
int free=0;for(int k=0;k<SPOTS;k++){vec2 r=fract(.5+float(Pass*SPOTS+k)*GOLD);if(!blocked(a,l+A*r.x+B*r.y+L*.02*U-a,me))free++;}
lamp+=lampGlow[j].rgb*e*float(free)/float(SPOTS);}
o=mix(texelFetch(Before,ivec2(gl_FragCoord.xy),0),vec4(lamp,open),1./float(Pass+1));}`;
