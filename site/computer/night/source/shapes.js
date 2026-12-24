// What stands in each set, as distances (map) and matters (matter), for trace.js. The places come from ../sets.js.
import * as sets from '../sets.js'

const f = n => (Number.isInteger(n) ? n + '.' : String(n)), v3 = a => `vec3(${a.map(f)})`, RAD = Math.PI / 180, turn = a => `rot(${f(a * RAD)})`
/** A lit rectangle; `from`, `to`: the part of its width. */
const pane = ({ at, turn, half }, from = -1, to = 1) => { const { x, z } = sets.axes(turn); return `q=${v3(at)}+${v3(x)}*(mix(${f(from)},${f(to)},u)*${f(half[0])})+vec3(0.,(v*2.-1.)*${f(half[1])},0.)+${v3(z)}*.03;vec3 l=q-p;float r2=dot(l,l);w=max(dot(${v3(z)},-l),0.)*inversesqrt(r2)*${f(half[0] * half[1] * 2 * (to - from))}/(PI*r2);` }
const ball = (at, r) => `vec3 l=${v3(at)}-p;float r2=dot(l,l);q=${v3(at)}+${f(r)}*lobe(normalize(-l),u,v);w=${f(r * r)}/r2;`
const pads = (v, id) => v.pads.map(([x, z, R, a], i) => `r=near(r,vec2(pad(p-vec3(${f(x)},0.,${f(z)}),${f(R)},${f(a)}),${f(id + i)}));`).join('') + `r=near(r,vec2(lotus(p-vec3(${f(v.flower[0])},.55,${f(v.flower[1])}),${f(v.flower[2])}),20.));r=near(r,vec2(lotus(p-vec3(${f(v.bud[0])},.5,${f(v.bud[1])}),3.6),21.));`
const padsMatter = (v, id) => v.pads.map(([x, z, R, a], i) => `if(id==${f(id + i)})return leafy(p-vec3(${f(x)},0.,${f(z)}),n,${f(R)},${f(a)});`).join('') + `if(id==20.)return petal(p-vec3(${f(v.flower[0])},.55,${f(v.flower[1])}),n,${f(v.flower[2])});if(id==21.)return petal(p-vec3(${f(v.bud[0])},.5,${f(v.bud[1])}),n,3.6);`

const deck = ({ at, turn: a, rows, half }) => `
const vec3 DK=${v3(at)};const float DH=${f(half)};
vec3 onDeck(vec3 p){p-=vec3(DK.x,0.,DK.z);p.xz*=${turn(a)};p.x+=DH;return p;}
float deck(vec3 w){vec3 p=onDeck(w);if(p.y>DK.y+5.)return p.y-DK.y-1.;float d=1e3,k=round(p.z/9.6);for(float j=-1.;j<1.5;j++){float r=clamp(k+j,0.,${f(rows - 1)}),s=h1(vec2(r,3.7)),t=h1(vec2(r,8.1));d=min(d,box(p-vec3((s-.5)*3.4,DK.y-.85+(t-.5)*.34,r*9.6),vec3(DH,.85,4.55),.24));}
  for(float j=0.;j<1.5;j++){float x=mix(-DH+9.,DH-9.,j);d=min(d,box(p-vec3(x,DK.y-3.4,${f((rows - 1) * 4.8)}),vec3(1.9,1.7,${f(rows * 4.8 - 1.5)}),.3));for(float i=0.;i<2.5;i++)d=min(d,tube(p-vec3(x,DK.y-9.,i*${f((rows - 1) * 4.8)}),1.9,8.2,.3));}return d;}
Matter deckMatter(vec3 w,vec3 n){vec3 p=onDeck(w);float r=clamp(round(p.z/9.6),0.,${f(rows - 1)}),s=h1(vec2(r,3.7));if(p.y<DK.y-1.9)return plain(vec3(.12,.10,.08)*(.5+.8*fbm(vec2(atan(p.z,p.x)*3.,p.y*.7))),.7,n);
  vec3 a;float ro;vec2 g;wood(vec2(p.x-(s-.5)*3.4,p.z-r*9.6),s+${f(at[0] * .013)},DH,a,ro,g);vec3 m=vec3(0);if(n.y>.5){m=vec3(g.x,0.,g.y)*.8;m.xz=m.xz*${turn(-a)};}return Matter(a,ro,.03,0.,normalize(n+m),-1,0.);}`

export const cinema = {
  ...sets.cinema,
  lamps: v => [pane(v.lamp, -1, 0), pane(v.lamp, 0, 1), ball([v.lantern[0], v.lantern[1] + 3.5, v.lantern[2]], 3.5), ball([v.tape.at[0], v.tape.at[1] + 11.5, v.tape.at[2] + 1], 2.2)],
  shapes: v => `${deck(v.deck)}
const vec3 SCR=${v3(v.lamp.at)},TP=${v3([v.tape.at[0], v.tape.at[1] + 3.9, v.tape.at[2]])},LN=${v3(v.lantern)};const float HW=${f(v.lamp.half[0])},HH=${f(v.lamp.half[1])};
vec3 onScreen(vec3 p){p-=SCR;p.xz*=${turn(v.lamp.turn)};return p;}vec3 onTape(vec3 p){p-=TP;p.xz*=${turn(v.tape.turn)};return p;}
vec2 frame(vec3 w){vec3 p=onScreen(w);float o=box(p-vec3(0,0,-14.),vec3(HW+9.,60.,20.),0.);if(o>4.)return vec2(o,2.);vec2 r=vec2(box(p+vec3(0,0,.12),vec3(HW+.55,HH+.55,.1),.05),0.);
  float d=min(box(p-vec3(0,HH+4.1,0),vec3(HW+7.4,1.05,1.),.4),box(p+vec3(0,HH+4.1,0),vec3(HW+7.4,1.05,1.),.4));vec3 q=vec3(abs(p.x)-HW-4.4,p.yz);float bend=.18*sin(p.y*.21+sign(p.x));d=min(d,tube(q-vec3(bend,-8.,-1.7),1.45,HH+17.,.4));
  d=min(d,stick(q,vec3(0,HH+5.,-2.),vec3(2.,-SCR.y-3.,-30.),.75));d=min(d,stick(vec3(p.x,p.yz),vec3(-HW-4.,-HH-4.,-3.2),vec3(HW+4.,-SCR.y-1.5,-3.2),.6));r=near(r,vec2(d,2.));
  float c=1e3;{float x=abs(mod(p.x,4.8)-2.4);if(abs(p.x)<HW+.4)c=min(c,stick(vec3(x,abs(p.y)-HH,p.z),vec3(0,.35,.1),vec3(2.4,3.9,1.05),.13));float y=abs(mod(p.y,4.5)-2.25);if(abs(p.y)<HH+.4)c=min(c,stick(vec3(y,abs(p.x)-HW,p.z),vec3(0,.35,.1),vec3(2.25,3.3,.2),.13));}
  {vec3 k=vec3(q.x,abs(p.y)-HH-4.1,p.z+.8);c=min(c,(tube(k,1.75,1.5,.2)+.09*sin(k.y*9.)));}
  return near(r,vec2(c*.8,3.));}
vec2 tape(vec3 w){vec3 p=onTape(w);float o=length(p)-9.;if(o>2.)return vec2(o,6.);
  float body=box(p,vec3(6.2,3.9,1.05),.3),win=box2(p.xy-vec2(0,-1.25),vec2(3.55,1.3),.4);body=max(body,-max(win,.45-p.z));body=max(body,-box(p-vec3(0,3.9,0),vec3(3.5,.7,.3),.1));body=max(body,-(max(abs(abs(p.x)-5.35)-.10,box2(p.xy,vec2(9.,2.9),.0))+max(0.,.93-abs(p.z))));
  body=max(body,-max(length(vec2(abs(p.x)-5.75,abs(p.y)-3.4))-.2,.95-p.z));vec2 r=vec2(body,6.);vec2 q=vec2(abs(p.x)-1.95,p.y+1.25);float l=length(q),R=p.x<0.?1.75:1.1;r=near(r,vec2(max(max(l-R,abs(p.z-.42)-.12),win),9.));
  float t=atan(q.y,q.x);r=near(r,vec2(max(max(l-.66,-(l-.36-.07*cos(t*6.))),abs(p.z-.55)-.16)*.8,10.));return near(r,vec2(box(p-vec3(0,1.7,1.05),vec3(5.0,1.25,.055),.04),11.));}
vec2 lantern(vec3 w){vec3 p=w-LN;float o=length(p-vec3(0,5.,0))-8.;if(o>1.5)return vec2(o,8.);float l=length(p.xz);vec2 r=vec2(tube(p-vec3(0,3.6,0),2.35+.10*abs(sin(p.y*2.6)),2.35,.25)*.8,7.);r=near(r,vec2(min(tube(p-vec3(0,.45,0),2.75,.42,.18),tube(p-vec3(0,6.45,0),2.6,.35,.18)),8.));
  float h=length(vec2(length(vec2(p.x,(p.y-6.7)*.72))-2.4,p.z))-.11;if(p.y>6.7)r=near(r,vec2(h*.7,3.));return r;}
vec2 map(vec3 p){vec2 r=vec2(1e3,-1.);r=near(r,vec2(deck(p),1.));r=near(r,frame(p));r=near(r,tape(p));r=near(r,lantern(p));if(p.y<9.){${pads(v, 12)}}else r=near(r,vec2(p.y-8.2,-1.));return r;}
Matter matter(float id,vec3 p,vec3 n){
  if(id==1.)return deckMatter(p,n);
  if(id==2.){vec3 q=onScreen(p);float g=fbm(abs(q.x)>HW+2.?vec2(atan(q.z,q.x)*4.,q.y*.35):vec2(q.y*3.,q.x*.22));return plain(mix(vec3(.10,.072,.05),vec3(.33,.255,.185),g*1.1),.6,n);}
  if(id==3.)return plain(vec3(.56,.50,.40),.8,n);
  if(id==6.){vec3 q=onTape(p);vec3 c=vec3(.80,.18,.33);return Matter(c*(.94+.08*fbm(q.xy*3.)),.33,.045,0.,normalize(n+(vec3(h1(q.xy*40.),h1(q.yz*40.),h1(q.xz*40.))-.5)*.05),-1,0.);}
  if(id==7.){float y=p.y-LN.y;return Matter(vec3(1.,.60,.24),.8,.04,0.,n,2,.09+.30*exp(-(y-2.6)*(y-2.6)*.22));}
  if(id==8.)return plain(vec3(.16,.10,.06),.5,n);
  if(id==9.)return plain(vec3(.045,.032,.028),.22,n);
  if(id==10.)return plain(vec3(.78,.76,.70),.35,n);
  if(id==11.)return plain(vec3(.88,.83,.70),.75,n);
  ${padsMatter(v, 12)}return plain(vec3(.4),.5,n);}`,
}

export const far = {
  ...sets.far,
  lamps: v => [pane(v.lamp)],
  shapes: v => `
const vec3 PC=${v3(v.home)};vec3 onPc(vec3 p){p-=PC;p.xz*=${turn(v.lamp.turn)};return p;}
${deck({ at: [0, 5.2, 0], turn: 0, rows: 8, half: 58 }).replace('p-=vec3(DK.x,0.,DK.z);p.xz*=rot(0.);p.x+=DH;', `p-=vec3(PC.x,0.,PC.z);p.xz*=${turn(v.lamp.turn + 6)};p-=vec3(-4.,0.,-44.);`)}
vec2 pc(vec3 w){vec3 p=onPc(w);float o=box(p-vec3(0,14.,-8.),vec3(24.,17.,34.),0.);if(o>3.)return vec2(o,4.);
  float d=box(p-vec3(0,13.83,-6.1),vec3(20.78,13.83,6.1),1.),hole=box2(p.xy-vec2(0,14.7),vec2(18.9,11.4),2.4);vec2 r=vec2(max(d,-max(hole,-2.9-p.z)),4.);if(hole<.1&&p.z<.2&&p.z>-3.4)r.y=abs(p.x)<17.9&&abs(p.y-14.7)<10.4&&p.z<-2.6?0.:5.;
  float k=clamp((-p.z-12.5)/24.,0.,1.);vec2 h=vec2(20.3,13.5)*mix(vec2(1),vec2(.68,.61),k*k*(3.-2.*k));r=near(r,vec2(max(box2(p.xy-vec2(0,mix(13.8,10.4,k)),h,mix(1.8,4.,k)),max(p.z+12.2,-37.5-p.z))*.75,4.));
  r=near(r,vec2(box(p-vec3(0,-.6,-16.),vec3(16.6,.9,10.),.3),6.));
  vec3 q=p-vec3(-2.,-1.7,17.);q.yz*=rot(-.09);q.xz*=rot(.05);r=near(r,vec2(box(q-vec3(0,1.1,0),vec3(19.5,1.15,7.6),.5),4.));vec2 g=vec2(q.x,q.z+.2)/2.06;vec2 c=clamp(round(g),vec2(-8,-3),vec2(8,3));r=near(r,vec2(box(vec3(q.x-c.x*2.06,q.y-2.55,q.z+.2-c.y*2.06),vec3(.9,.55,.9),.22),7.));
  float t=length(p.xz-vec2(27.,-2.));r=near(r,vec2(length(vec2(abs(length(p.xz-vec2(24.,2.))-9.)-.0,p.y+1.2))-.42+(p.x<20.?9.:0.),6.));return r;}
vec2 map(vec3 p){vec2 r=vec2(1e3,-1.);r=near(r,pc(p));r=near(r,vec2(deck(p),1.));if(p.y<9.){${pads(v, 12)}}else r=near(r,vec2(p.y-8.2,-1.));return r;}
Matter matter(float id,vec3 p,vec3 n){
  if(id==1.)return deckMatter(p,n);
  if(id==4.){vec3 q=onPc(p);vec3 c=mix(vec3(.60,.545,.435),vec3(.63,.53,.355),clamp(fbm(q.xy*.11)*1.5-.2,0.,1.));if(q.z>-.6&&q.y<3.4&&q.y>1.){if(abs(q.x+13.2)<2.6&&fract(q.x/.8)<.45)c*=.12;if(abs(q.x-13.2)<4.6&&abs(q.y-2.5)<.2)c*=.1;if(length(q.xy-vec2(-18.6,2.2))<.6)c=vec3(.05,.3,.11);}return plain(c,.46,n);}
  if(id==5.)return plain(vec3(.13,.121,.105),.4,n);if(id==6.)return plain(vec3(.05),.5,n);
  if(id==7.){vec3 q=onPc(p)-vec3(-2.,-1.7,17.);q.yz*=rot(-.09);q.xz*=rot(.05);vec2 c=round(vec2(q.x,q.z+.2)/2.06);return plain(c==vec2(6,1)?vec3(.80,.235,.375):c.y<-2.5||abs(c.x)>6.5?vec3(.215,.205,.185):vec3(.64,.595,.49),.42,n);}
  ${padsMatter(v, 12)}return plain(vec3(.4),.5,n);}`,
}

const light = ([x, z]) => [x, 15.5, z + 1]
export const box = {
  ...sets.box,
  lamps: v => [ball(light(v.manual), 1.1), ball(light(v.disk), 1.1), ball(light(v.card), 1.1), pane(v.lamp)],
  shapes: v => `${deck(v.deck)}
vec3 on(vec3 p,vec2 c,float a){p-=vec3(c.x,DK.y+.02,c.y);p.xz*=rot(a);return p;}
#define MAN on(p,vec2(${v.manual.slice(0, 2).map(f)}),${f(v.manual[2] * RAD)})
#define DSK on(p,vec2(${v.disk.slice(0, 2).map(f)}),${f(v.disk[2] * RAD)})
#define CRD on(p,vec2(${v.card.slice(0, 2).map(f)}),${f(v.card[2] * RAD)})
vec2 manual(vec3 p){float o=box(p,vec3(9.,2.4,12.),0.);if(o>2.)return vec2(o,22.);float lift=.0016*max(p.x+2.,0.)*max(p.x+2.,0.);vec2 r=vec2(box(p-vec3(0,1.28+lift,0),vec3(7.6,.07,10.8),.05)*.85,22.);r=near(r,vec2(box(p-vec3(.05,.68,0),vec3(7.35,.56,10.55),.05)-.012*sin(p.y*46.),23.));r=near(r,vec2(box(p-vec3(0,.07,0),vec3(7.6,.07,10.8),.05),22.));
  float z=mod(p.z,1.35)-.675;if(abs(p.z)<10.2)r=near(r,vec2(length(vec2(length(p.xy-vec2(-7.35,.72))-.92,z))-.085,24.));return r;}
vec2 disk(vec3 p){float o=box(p,vec3(9.,1.,9.),0.);if(o>2.)return vec2(o,25.);vec2 r;vec3 e=p-vec3(1.1,.05,3.1);e.xz*=rot(-.12);r=vec2(box(e,vec3(7.,.045,5.6),.03),27.);
  vec3 q=p-vec3(0,.24,0);q.yz*=rot(.012);float l=length(q.xz),d=box(q,vec3(6.67,.09,6.67),.05);d=max(d,-(l-1.75));float slot=length(vec2(q.x,abs(q.z-4.05)-1.25+min(0.,0.)*1.)-vec2(0,clamp(abs(q.z-4.05)-1.25,-1.25,0.)))-.62;d=max(d,-slot);d=max(d,-box(q-vec3(6.67,0,-4.3),vec3(.42,.3,.32),.04));d=max(d,-(length(q.xz-vec2(2.35,-1.1))-.32));r=near(r,vec2(d,25.));
  r=near(r,vec2(max(max(l-6.4,abs(q.y)-.02),-(l-1.42)),26.));return near(r,vec2(box(q-vec3(-1.35,.10,-4.55),vec3(4.75,.022,1.55),.015),28.));}
vec2 card(vec3 p){float o=box(p,vec3(10.5,1.6,8.),0.);if(o>2.)return vec2(o,29.);float c=.0032*p.x*p.x;vec2 r=vec2(box(p-vec3(0,.16+c*.55,0),vec3(8.1,.028,5.5),.02)*.9,29.);vec3 e=p-vec3(-.5,.05,.5);e.xz*=rot(.09);r=near(r,vec2(box(e,vec3(8.1,.028,5.5),.02),27.));
  vec3 q=p-vec3(4.6,.95,3.4);q.xz*=rot(-.62);r=near(r,vec2(stick(q,vec3(-6.2,-.05,0),vec3(4.2,.05,0),.42),30.));r=near(r,vec2(max(length(q.yz)-.42*clamp((7.7+q.x)/1.5,0.05,1.),max(-7.6-q.x,q.x+6.2))*.6,31.));r=near(r,vec2(max(length(q.yz)-.47,abs(q.x-.2)-.16),31.));return r;}
vec2 map(vec3 p){vec2 r=vec2(1e3,-1.);r=near(r,vec2(deck(p),1.));r=near(r,manual(MAN));r=near(r,disk(DSK));r=near(r,card(CRD));if(p.y<9.){${pads(v, 12)}}else r=near(r,vec2(p.y-8.2,-1.));return r;}
Matter matter(float id,vec3 p,vec3 n){
  if(id==1.)return deckMatter(p,n);
  if(id==22.){vec3 q=MAN;return Matter(mix(vec3(.030,.155,.125),vec3(.036,.18,.14),fbm(q.xz*2.)),.42,.045,0.,normalize(n+(vec3(h1(q.xz*31.),0.,h1(q.zx*37.))-.5)*.06),-1,0.);}
  if(id==23.)return plain(vec3(.80,.75,.62),.8,n);if(id==24.)return Matter(vec3(.62),.25,.55,0.,n,-1,0.);
  if(id==25.){vec3 q=DSK;return Matter(vec3(.030,.030,.034),.40,.05,0.,normalize(n+(vec3(h1(q.xz*43.),0.,h1(q.zx*47.))-.5)*.07),-1,0.);}
  if(id==26.){vec3 q=DSK;return Matter(vec3(.055,.038,.028),.24,.06,0.,normalize(n+vec3(q.x,0.,q.z)*.01*sin(length(q.xz)*30.)),-1,0.);}
  if(id==27.)return plain(vec3(.70,.63,.50)*(.95+.1*fbm(p.xz*4.)),.85,n);if(id==28.)return plain(vec3(.90,.86,.75),.75,n);
  if(id==29.)return plain(vec3(.86,.80,.66)*(.96+.08*fbm(p.xz*3.)),.8,n);if(id==30.)return plain(vec3(.045,.05,.075),.24,n);if(id==31.)return Matter(vec3(.86,.62,.28),.28,.7,0.,n,-1,0.);
  ${padsMatter(v, 12)}return plain(vec3(.4),.5,n);}`,
}
