// The Studio's palette in OKLCH: `node palette.mjs` prints its variables and fails when a text loses its contrast.
// One warm hue for every neutral; vermilion is what you do, teal what the assistant proposes. The lily keeps its own.
const hex=(l,c,h)=>{const a=c*Math.cos(h*Math.PI/180),b=c*Math.sin(h*Math.PI/180);const L=(l+.3963377774*a+.2158037573*b)**3,M=(l-.1055613458*a-.0638541728*b)**3,Q=(l-.0894841775*a-1.291485548*b)**3;
const r=[4.0767416621*L-3.3077115913*M+.2309699292*Q,-1.2684380046*L+2.6097574011*M-.3413193965*Q,-.0041960863*L-.7034186147*M+1.707614701*Q];
return "#"+r.map(v=>{v=Math.min(1,Math.max(0,v));v=v<=.0031308?12.92*v:1.055*v**(1/2.4)-.055;return Math.round(v*255).toString(16).padStart(2,"0")}).join("")};
const lum=h=>{const c=[1,3,5].map(i=>parseInt(h.substr(i,2),16)/255).map(v=>v<=.03928?v/12.92:((v+.055)/1.055)**2.4);return .2126*c[0]+.7152*c[1]+.0722*c[2]},CR=(a,b)=>{a=lum(a);b=lum(b);return (Math.max(a,b)+.05)/(Math.min(a,b)+.05)};
const N=72,V=34,T=215;
const P={light:{frame:[.905,.009,N],well:[.948,.006,N],sheet:[.995,.002,N],ink:[.225,.012,N],dim:[.5,.012,N],line:[.905,.006,N],soft:[.958,.005,N],raised:[.999,.001,N],you:[.558,.195,V],onyou:[.995,.004,V],youbg:[.945,.028,V],ai:[.475,.083,T],onai:[.99,.006,T],aibg:[.94,.026,T]},
dark:{frame:[.185,.005,N],well:[.158,.004,N],sheet:[.245,.006,N],ink:[.945,.005,N],dim:[.735,.01,N],line:[.335,.007,N],soft:[.3,.007,N],raised:[.4,.008,N],you:[.735,.165,38],onyou:[.2,.045,V],youbg:[.335,.05,V],ai:[.8,.09,T-5],onai:[.21,.035,T],aibg:[.32,.036,T]}};
let css="";for(const t in P){const o=Object.fromEntries(Object.entries(P[t]).map(([k,v])=>[k,hex(...v)]));
for(const [a,b,m] of [["ink","frame",7],["dim","frame",4.5],["dim","sheet",4.5],["dim","soft",4.5],["dim","well",4.5],["ink","raised",7],["onyou","you",4.5],["you","sheet",4.5],["you","soft",4.5],["you","well",3],["onai","ai",4.5],["ai","sheet",4.5],["ink","youbg",7],["ink","aibg",7]]){const c=CR(o[a],o[b]);if(c<m){console.error("LOW",t,a,"on",b,c.toFixed(2));process.exitCode=1}}
css+=(t==="light"?":root":".dark")+"{"+Object.entries(o).map(([k,v])=>`--${k}:${v}`).join(";")+"}\n";}
process.stdout.write(css);
