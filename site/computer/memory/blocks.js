// blocks.js: what stands on the pond in this scene, computed for each picture (night.js calls `standing`): the case of the lit window, the lily pads, and
// four blocks of coloured glass whose height is a quantity of memory. The window behind shines through them.
export const blocks = dense => `
uniform vec4 BLK[4];uniform vec3 INK[4];uniform vec2 LEAK;uniform vec4 LEAF[6]; // BLK: x, z, half its width, its height; LEAK: from which height the first one is made of the last one, and how much the mark shines; LEAF: x, z, radius, where its notch is
const float GROUND0=1.15;
vec3 eF(vec3 a,vec3 b){float x=dot(a,b),y=abs(x),v=(.8543985+(.4965155+.0145206*y)*y)/(3.417594+(4.1616724+y)*y);return cross(a,b)*(x>0.?v:.5*inversesqrt(max(1.-x*x,1e-7))-v);}
float shine0(vec3 w,vec3 n){vec3 p=(SC*vec4(w,1.)).xyz;n=mat3(SC)*n;vec3 a=normalize(vec3(-HP.x,-HP.y,0)-p),b=normalize(vec3(HP.x,-HP.y,0)-p),c=normalize(vec3(HP.x,HP.y,0)-p),d=normalize(vec3(-HP.x,HP.y,0)-p);vec3 F=eF(b,a)+eF(c,b)+eF(d,c)+eF(a,d);float l=length(F);return max(0.,(l*l+dot(F,n))/(l+1.))*smoothstep(0.,2.,p.z);}
float cube(vec3 o,vec3 d,vec3 c,vec3 h,out float far,out vec3 n){vec3 m=1./d,a=(c-o)*m,k=abs(m)*h,t1=a-k,t2=a+k;float tn=max(max(t1.x,t1.y),t1.z);far=min(min(t2.x,t2.y),t2.z);if(tn>far||tn<0.)return -1.;n=-sign(d)*step(t1.yzx,t1.xyz)*step(t1.zxy,t1.xyz);return tn;}
vec3 ink(int i,float y){return i==0?mix(INK[0],INK[3],smoothstep(LEAK.x-.05,LEAK.x+.05,y)):INK[i];}
/** What is left of the window's light once it has gone through the blocks. */
vec3 through(vec3 p){vec3 k=vec3(0);for(int s=0;s<4;s++){float u=(float(s)-1.5)/2.;vec3 to=vec3(SC[0].x,0.,SC[2].x)*HP.x*u,C=MIST.xyz+to+vec3(0,(s&1)==0?HP.y*.5:-HP.y*.4,0),d=normalize(C-p);vec3 one=vec3(1);for(int i=0;i<4;i++){if(BLK[i].w<.05)continue;float f;vec3 n;float h=BLK[i].w*.5,t=cube(p,d,vec3(BLK[i].x,GROUND0+h,BLK[i].y),vec3(BLK[i].z,h,BLK[i].z),f,n);if(t>0.)one*=ink(i,p.y+d.y*t)*.8;}k+=one;}return k*.25;}
vec4 once(vec2 x,bool turned){
  vec3 o=EYE,d=ray(x);if(turned){if(d.y>=0.)return vec4(0);o.y=-o.y;d.y=-d.y;}
  vec4 all=vec4(0);vec3 avg=mean()*GLOW;float front=1e6;
  // the case of the window
  {vec3 a=(SC*vec4(o,1.)).xyz,l=mat3(SC)*d;float t=-(a.z+.6)/l.z;vec2 q=a.xy+l.xy*t;float s=corner(q,HP+vec2(.75),1.1);if(t>0.&&s<0.){float in_=corner(q,HP,.4);all=vec4(mix(vec3(.020,.052,.056),vec3(.10,.20,.19),smoothstep(-.16,-.02,s))+avg*.05*exp(-max(in_,0.)*3.),in_>0.?1.:0.);front=t;}}
  // the pads
  if(!turned)for(int i=0;i<6;i++){vec4 L=LEAF[i];float h=i==0?GROUND0:GROUND0-.55-.1*float(i),t=(h-o.y)/d.y;if(t<0.)continue;vec3 p=o+d*t;vec2 q=p.xz-L.xy;float r=length(q);if(t>=front||r>L.z*1.02+.35)continue;float a=atan(q.y,q.x)-L.w;a=mod(a+3.14159,6.28318)-3.14159;float R=L.z*(1.+.012*sin(a*9.+float(i))+.008*sin(a*23.));
    float side=smoothstep(R,R-.10,r),slit=abs(a)*r-(.02+.20*r);if(r<R+.35&&slit>-.3){bool rim=r>R-.08||slit<.0;
      float vein=0.;for(int k=0;k<1;k++){float n=13.,g=(abs(a)/3.14159)*n,f=abs(fract(g)-.5)*2.;vein=smoothstep(1.-.30/max(r*.42,.6),1.,f)*smoothstep(R*.96,R*.7,r);}
      vec3 g=mix(vec3(.018,.115,.075),vec3(.035,.19,.12),fbm(q*.35+float(i)*7.));g=mix(g,vec3(.10,.34,.22),vein*.75);if(rim)g=vec3(.012,.06,.045);g*=1.-.35*smoothstep(R*.82,R,r);
      vec3 light=avg*shine0(p,vec3(0,1,0))*through(p)*13.+vec3(.050,.085,.092);
      float shade=1.;for(int k=0;k<4;k++)if(BLK[k].w>.05){vec2 e=abs(p.xz-BLK[k].xy)-BLK[k].z;shade*=1.-.55*exp(-max(length(max(e,0.)),0.)*.7)*step(-50.,e.x);}
      vec3 c=g*light*mix(1.,shade,.8);vec3 v=reflect(d,normalize(vec3(.02*sin(q.x*1.7),1.,.02*cos(q.y*1.9))));vec3 qq=(SC*vec4(p,1.)).xyz,w=mat3(SC)*v;float u=-qq.z/w.z;if(u>0.){vec2 z=qq.xy+w.xy*u;c+=textureLod(PIC,vec2(z.x,-z.y)/HP*.5+.5,6.).rgb*GLOW*.05*smoothstep(3.,-3.,corner(z,HP,1.));}
      if(t<front){all=vec4(c,1.);front=t;}}}
  // the blocks, the farthest first
  int order[4]=int[4](0,1,2,3);
  for(int j=0;j<4;j++){int i=order[j];vec4 B=BLK[i];if(B.w<.05)continue;float h=B.w*.5,f;vec3 n,c0=vec3(B.x,GROUND0+h,B.y),H=vec3(B.z,h,B.z);float t=cube(o,d,c0,H,f,n);if(t<0.||t>front)continue;vec3 p=o+d*t,q=o+d*f,l=p-c0;
    vec3 T=ink(i,p.y),e=H-abs(l);e+=abs(n)*9.;float edge=min(min(e.x,e.y),e.z);
    // one sees the window through it, blurred and in its colour
    vec3 bent=normalize(d-n*.16*sign(dot(n,d))*-1.);vec3 a=(SC*vec4(q,1.)).xyz,w=mat3(SC)*bent;float u=-a.z/w.z;vec2 z=a.xy+w.xy*u;float seen0=u>0.?smoothstep(2.5,-2.5,corner(z,HP,1.)):0.;
    vec3 back=textureLod(PIC,clamp(vec2(z.x,-z.y)/HP*.5+.5,0.,1.),4.6).rgb*GLOW*seen0;
    float inside=shine0(q,vec3(0,.2,-1.))+.55*shine0(p,n)+.35*shine0(c0,vec3(0,0,-1));vec3 deep=T*T*(.6+.4*T);
    vec3 c=T*back*1.25+deep*avg*inside*11.+T*vec3(.012,.020,.022);
    c+=T*avg*(.55*smoothstep(.34,.05,edge)+.25*smoothstep(.10,.0,edge))*(.25+3.*shine0(p,vec3(0,1,0)))*2.2;
    if(n.y>.5)c+=mix(T,vec3(1),.25)*avg*shine0(p,n)*4.2;
    float fr=pow(1.-abs(dot(n,d)),4.);c+=night(reflect(d,n))*(.10+fr)*2.;
    if(i==0)c+=vec3(1.,.95,.82)*LEAK.y*smoothstep(.13,.05,abs(p.y-LEAK.x+.02))*1.3;
    c*=mix(.72,1.,smoothstep(0.,3.,p.y-GROUND0));all=vec4(c,1.);front=min(front,t);}
  return all;}
// Four sub-samples are for 1x displays. At 2x those samples are already
// separate output pixels. Do not shade the same glass sixteen times per CSS pixel.
vec4 standing(vec2 x,bool turned){
#if ${dense ? 1 : 0}
  return once(x,turned);
#else
  if(turned)return once(x,true);
  float s=FIT.z*.25;vec4 a=once(x+vec2(-s,-s*.4),turned),b=once(x+vec2(s*.4,-s),turned),c=once(x+vec2(s,s*.4),turned),e=once(x+vec2(-s*.4,s),turned);vec4 m=vec4(a.rgb*a.a+b.rgb*b.a+c.rgb*c.a+e.rgb*e.a,a.a+b.a+c.a+e.a);return vec4(m.rgb/max(m.a,1e-4),m.a*.25);
#endif
}
`
