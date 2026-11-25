// Overlay two pictures (PNG or BMP) to SEE where they differ: node overlay.mjs <a> <b> [out.html] [--a name] [--b name]
// Writes one self-contained HTML page (both pictures inside it) and prints its path. In the page:
//   1 A · 2 B · 3 blink (A/B twice a second) · 4 onion (B over A, opacity slider) · 5 swipe (A left, B right)
//   6 difference (|A-B| amplified) · 7 mask (pixels differing by more than the threshold, magenta over a greyed A)
//   wheel = zoom at the pointer, drag = pan, the status line gives the pixel under the pointer in A and in B.
// The numbers (identical, within 8, within 32, mean, the box that holds every difference) are computed in the page.
import fs from 'node:fs';
import path from 'node:path';

const argv = process.argv.slice(2);
const opt = (n, d) => { const i = argv.indexOf(n); if (i < 0) return d; const v = argv[i + 1]; argv.splice(i, 2); return v; };
const nameA = opt('--a', null), nameB = opt('--b', null);
const [a, b, outArg] = argv;
if (!a || !b) { console.error('usage: node overlay.mjs <a> <b> [out.html] [--a name] [--b name]'); process.exit(2); }
const uri = (f) => {
  const d = fs.readFileSync(f);
  const mime = d[0] === 0x42 && d[1] === 0x4d ? 'image/bmp' : d[0] === 0x89 ? 'image/png' : d[0] === 0xff ? 'image/jpeg' : null;
  if (!mime) throw new Error('unknown picture ' + f);
  return `data:${mime};base64,${d.toString('base64')}`;
};
const out = outArg ?? path.join(path.dirname(b), `overlay-${path.basename(a, path.extname(a))}-vs-${path.basename(b, path.extname(b))}.html`);
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const html = `<!doctype html><meta charset="utf-8"><title>overlay ${esc(path.basename(a))} / ${esc(path.basename(b))}</title>
<style>
html,body{margin:0;height:100%;background:#1e1e1e;color:#ddd;font:13px system-ui,sans-serif;overflow:hidden}
#bar{position:fixed;top:0;left:0;right:0;padding:6px 10px;background:#2b2b2b;display:flex;gap:10px;align-items:center;flex-wrap:wrap;z-index:2}
button{background:#3a3a3a;color:#ddd;border:1px solid #555;padding:3px 8px;cursor:pointer}button.on{background:#0a64ad;border-color:#39f}
#stage{position:absolute;top:72px;left:0;right:0;bottom:22px;overflow:hidden;cursor:crosshair}
canvas{position:absolute;left:0;top:0;transform-origin:0 0;image-rendering:pixelated}
#status{position:fixed;bottom:0;left:0;right:0;padding:3px 10px;background:#2b2b2b;font-family:consolas,monospace;white-space:pre}
#stats{font-family:consolas,monospace}label{display:flex;gap:4px;align-items:center}
</style>
<div id="bar">
<span id="modes"></span>
<label>opacity/swipe <input id="mix" type="range" min="0" max="100" value="50"></label>
<label>amplify <input id="amp" type="range" min="1" max="32" value="8"></label>
<label>threshold <input id="thr" type="number" min="0" max="255" value="8" style="width:48px"></label>
<button id="fit">fit</button><button id="one">1:1</button><button id="goto">go to differences</button>
<span id="stats"></span>
<div style="flex-basis:100%"><b>A</b> ${esc(nameA ?? a)} &nbsp; <b>B</b> ${esc(nameB ?? b)}</div>
</div>
<div id="stage"><canvas id="c"></canvas></div><div id="status"></div>
<img id="ia" src="${uri(a)}" hidden><img id="ib" src="${uri(b)}" hidden>
<script>
const $=(i)=>document.getElementById(i),c=$('c'),g=c.getContext('2d',{willReadFrequently:true});
const names=['A','B','blink','onion','swipe','difference','mask'];let mode=2,blink=0,scale=1,ox=0,oy=0,A,B,W,H,box=null;
names.forEach((n,i)=>{const b=document.createElement('button');b.textContent=(i+1)+' '+n;b.onclick=()=>set(i);$('modes').append(b,' ');});
function set(i){mode=i;[...$('modes').children].forEach((b,j)=>b.classList.toggle('on',j===i));draw();}
function px(img){const k=document.createElement('canvas');k.width=W;k.height=H;const x=k.getContext('2d');x.drawImage(img,0,0);return x.getImageData(0,0,W,H);}
function start(){const a=$('ia'),b=$('ib');W=Math.min(a.naturalWidth,b.naturalWidth);H=Math.min(a.naturalHeight,b.naturalHeight);c.width=W;c.height=H;A=px(a);B=px(b);
 let same=0,w8=0,w32=0,sum=0,x0=W,y0=H,x1=-1,y1=-1;const p=A.data,q=B.data;
 for(let i=0,n=0;i<p.length;i+=4,n++){const d=Math.max(Math.abs(p[i]-q[i]),Math.abs(p[i+1]-q[i+1]),Math.abs(p[i+2]-q[i+2]));sum+=Math.abs(p[i]-q[i])+Math.abs(p[i+1]-q[i+1])+Math.abs(p[i+2]-q[i+2]);
  if(d===0)same++;if(d<=8)w8++;if(d<=32)w32++;if(d>8){const x=n%W,y=(n/W)|0;if(x<x0)x0=x;if(x>x1)x1=x;if(y<y0)y0=y;if(y>y1)y1=y;}}
 const N=W*H,pc=(v)=>(100*v/N).toFixed(2)+'%';if(x1>=0)box=[x0,y0,x1,y1];
 $('stats').textContent=W+'x'+H+(a.naturalWidth!==b.naturalWidth||a.naturalHeight!==b.naturalHeight?' (A '+a.naturalWidth+'x'+a.naturalHeight+', B '+b.naturalWidth+'x'+b.naturalHeight+')':'')+'  identical '+pc(same)+'  within 8 '+pc(w8)+'  within 32 '+pc(w32)+'  mean '+(sum/N).toFixed(2)+'/765'+(box?'  differences in '+x0+','+y0+' - '+x1+','+y1:'  no difference above 8');
 fit();set(2);setInterval(()=>{blink^=1;if(mode===2)draw();},500);}
function draw(){const mix=$('mix').value/100,amp=+$('amp').value,thr=+$('thr').value,p=A.data,q=B.data;
 if(mode===0||(mode===2&&!blink)){g.putImageData(A,0,0);return;}if(mode===1||mode===2){g.putImageData(B,0,0);return;}
 const o=g.createImageData(W,H),d=o.data,cut=Math.round(W*mix);
 for(let i=0,n=0;i<p.length;i+=4,n++){let r,gr,b;
  if(mode===3){r=p[i]+(q[i]-p[i])*mix;gr=p[i+1]+(q[i+1]-p[i+1])*mix;b=p[i+2]+(q[i+2]-p[i+2])*mix;}
  else if(mode===4){const s=(n%W)<cut?p:q;r=s[i];gr=s[i+1];b=s[i+2];if((n%W)===cut){r=255;gr=0;b=255;}}
  else if(mode===5){r=Math.abs(p[i]-q[i])*amp;gr=Math.abs(p[i+1]-q[i+1])*amp;b=Math.abs(p[i+2]-q[i+2])*amp;}
  else{const m=Math.max(Math.abs(p[i]-q[i]),Math.abs(p[i+1]-q[i+1]),Math.abs(p[i+2]-q[i+2]));if(m>thr){r=255;gr=0;b=255;}else{const y=(p[i]*.3+p[i+1]*.59+p[i+2]*.11)*.5+64;r=gr=b=y;}}
  d[i]=r;d[i+1]=gr;d[i+2]=b;d[i+3]=255;}
 g.putImageData(o,0,0);}
function place(){c.style.transform='translate('+ox+'px,'+oy+'px) scale('+scale+')';}
let fitted=true;
function fit(){const s=$('stage'),sw=s.clientWidth||innerWidth||W,sh=s.clientHeight||(innerHeight-94)||H;scale=Math.max(.05,Math.min(sw/W,sh/H,1));ox=(sw-W*scale)/2;oy=0;fitted=true;place();}
addEventListener('resize',()=>{if(fitted)fit();});
$('fit').onclick=fit;$('one').onclick=()=>{scale=1;ox=oy=0;place();};
$('goto').onclick=()=>{if(!box)return;const s=$('stage'),bw=box[2]-box[0]+1,bh=box[3]-box[1]+1;scale=Math.max(1,Math.min(16,Math.floor(Math.min(s.clientWidth/(bw+20),s.clientHeight/(bh+20)))));ox=s.clientWidth/2-(box[0]+bw/2)*scale;oy=s.clientHeight/2-(box[1]+bh/2)*scale;place();};
['mix','amp','thr'].forEach((i)=>$(i).oninput=draw);
$('stage').addEventListener('wheel',(e)=>{e.preventDefault();const r=$('stage').getBoundingClientRect(),mx=e.clientX-r.left,my=e.clientY-r.top,f=e.deltaY<0?1.25:0.8,n=Math.max(.05,Math.min(64,scale*f));ox=mx-(mx-ox)*n/scale;oy=my-(my-oy)*n/scale;scale=n;fitted=false;place();},{passive:false});
let drag=null;$('stage').onmousedown=(e)=>drag=[e.clientX-ox,e.clientY-oy];window.onmouseup=()=>drag=null;
window.onmousemove=(e)=>{if(drag){ox=e.clientX-drag[0];oy=e.clientY-drag[1];place();}
 const r=$('stage').getBoundingClientRect(),x=Math.floor((e.clientX-r.left-ox)/scale),y=Math.floor((e.clientY-r.top-oy)/scale);
 if(A&&x>=0&&y>=0&&x<W&&y<H){const i=(y*W+x)*4,p=A.data,q=B.data;$('status').textContent='x '+x+'  y '+y+'   A rgb('+p[i]+','+p[i+1]+','+p[i+2]+')   B rgb('+q[i]+','+q[i+1]+','+q[i+2]+')   max diff '+Math.max(Math.abs(p[i]-q[i]),Math.abs(p[i+1]-q[i+1]),Math.abs(p[i+2]-q[i+2]))+'   zoom '+scale.toFixed(2);}};
window.onkeydown=(e)=>{const n=+e.key;if(n>=1&&n<=7)set(n-1);};
let n=0;for(const i of [$('ia'),$('ib')]){if(i.complete&&i.naturalWidth)n++;else i.onload=()=>{if(++n===2)start();};}if(n===2)start();
</script>`;
fs.writeFileSync(out, html);
console.log(out);
