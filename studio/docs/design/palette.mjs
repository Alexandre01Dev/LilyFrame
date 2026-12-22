// One hue (the lily pad) and its exact complement (the flower), in OKLCH: neutrals carry a trace of the main hue.
const H=172,C=(H+180)%360;
const hex=(l,c,h)=>{const a=c*Math.cos(h*Math.PI/180),b=c*Math.sin(h*Math.PI/180);const L=(l+.3963377774*a+.2158037573*b)**3,M=(l-.1055613458*a-.0638541728*b)**3,S=(l-.0894841775*a-1.291485548*b)**3;
const r=[4.0767416621*L-3.3077115913*M+.2309699292*S,-1.2684380046*L+2.6097574011*M-.3413193965*S,-.0041960863*L-.7034186147*M+1.707614701*S];
const bad=r.some(v=>v<-.002||v>1.002);return ["#"+r.map(v=>{v=Math.min(1,Math.max(0,v));v=v<=.0031308?12.92*v:1.055*v**(1/2.4)-.055;return Math.round(v*255).toString(16).padStart(2,"0")}).join(""),bad]};
const T={light:{frame:[.885,.009,H],frame2:[.935,.008,H],onframe:[.225,.012,H],onframe2:[.42,.016,H],pub:[.225,.012,H],onpub:[.985,.004,H],board:[.945,.005,H],pane:[.997,.001,H],ink:[.225,.012,H],dim:[.5,.014,H],soft:[.958,.005,H],line:[.905,.007,H],sel:[.55,.195,C],rowsel:[.945,.012,H],prop:[.5,.085,H],propbg:[.94,.028,H],onprop:[.99,.005,H]},
dark:{frame:[.275,.008,H],frame2:[.345,.01,H],onframe:[.945,.005,H],onframe2:[.76,.012,H],pub:[.945,.005,H],onpub:[.2,.01,H],board:[.19,.006,H],pane:[.248,.007,H],ink:[.945,.005,H],dim:[.725,.012,H],soft:[.305,.01,H],line:[.335,.011,H],sel:[.735,.165,C],rowsel:[.315,.014,H],prop:[.8,.075,H],propbg:[.315,.03,H],onprop:[.22,.035,H]}};
const lum=h=>{const c=[1,3,5].map(i=>parseInt(h.substr(i,2),16)/255).map(v=>v<=.03928?v/12.92:((v+.055)/1.055)**2.4);return .2126*c[0]+.7152*c[1]+.0722*c[2]},CR=(a,b)=>{a=lum(a);b=lum(b);return (Math.max(a,b)+.05)/(Math.min(a,b)+.05)};
const out={};for(const t in T){out[t]={};for(const k in T[t]){const [h,bad]=hex(...T[t][k]);out[t][k]=h;if(bad)console.error("out of gamut",t,k)}}
const pairs=[["onframe","frame",4.5],["onframe2","frame",4.5],["onframe","frame2",4.5],["onpub","pub",7],["ink","pane",7],["dim","pane",4.5],["dim","soft",4.5],["dim","board",4.5],["dim","rowsel",4.5],["sel","pane",4.5],["sel","rowsel",4.5],["prop","pane",4.5],["prop","propbg",4.5],["onprop","prop",4.5],["ink","board",7]];
for(const t in out)for(const [a,b,m] of pairs){const c=CR(out[t][a],out[t][b]);if(c<m)console.error("LOW",t,a,b,c.toFixed(2))}
for(const t in out)console.log((t==="light"?":root":".dark")+"{"+Object.entries(out[t]).map(([k,v])=>`--${k}:${v}`).join(";")+"}");
