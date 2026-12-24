// The pictures and the two small films of the page that turns (../set/), taken from the scene itself: what one sees without WebGL (../flat.js).
//   node still.mjs      Run it again after any change of the cake. Through place.sh: it needs the local server (8125) and the hidden Chrome (9333).
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { tab } from '../../night/source/tab.mjs'
const SHEET = { w: 2000, h: 1035, k: 2000 / 2260 }, ROOM = { w: 640, h: 704, k: 640 / 840 }, FINE = { w: 840, h: 924, k: 1 }, t = await tab({ width: 1366, height: 900 }), to = (name, data) => { writeFileSync(fileURLToPath(new URL('../set/' + name, import.meta.url)), Buffer.from(data, 'base64')); console.log(name, (data.length * .75 / 1024 | 0) + ' KB') }
const HELP = `const frame=${JSON.stringify({ SHEET, ROOM, FINE })},shot=(by,state,f,x,y)=>piece.shot({by,state,w:f.w,h:f.h,k:f.k,x:-x*f.k,y:-y*f.k}),copy=(s,f)=>{const c=document.createElement('canvas');c.width=f.w;c.height=f.h;c.getContext('2d',{willReadFrequently:true}).drawImage(s.canvas,0,0);return c},pack=(c,q)=>new Promise(r=>c.toBlob(b=>{const f=new FileReader();f.onload=()=>r(f.result.split(',')[1]);f.readAsDataURL(b)},'image/webp',q)),base=${56};`
let places = null
for (const lang of ['fr', 'en']) {
  await t.open(`http://localhost:8125/lilyframe/computer/turn/?lang=${lang}&level=high&at=15`, 1500); await t.run(`while(!piece.scene)await new Promise(r=>setTimeout(r,50));await new Promise(r=>setTimeout(r,900));self.YAW=piece.yaw`)
  to(`page-${lang}.webp`, await t.run(HELP + `const s=shot(0,{},frame.SHEET,-1500,-800);self.NAMES=s.names;self.TOP=s.top;return await pack(copy(s,frame.SHEET),.84)`))
  if (lang === 'fr') places = await t.run('return {yaw:YAW,names:NAMES,top:TOP}')
  for (const [name, state] of [['whole', {}], ['bare', { own: 1, rest: 1, gone: 5 }]]) to(`${name}-${lang}.mp4`, await t.run(HELP + `const {mp4}=await import('/lilyframe/computer/motion/mp4.js'),pictures=[];let setup=null;const e=new VideoEncoder({output(c,m){const d=new Uint8Array(c.byteLength);c.copyTo(d);if(m?.decoderConfig)setup=new Uint8Array(m.decoderConfig.description);pictures.push({data:d,key:c.type==='key'})},error(x){throw x}});
e.configure({codec:'avc1.42e01f',width:640,height:704,framerate:24,bitrate:${name === 'whole' ? 11e5 : 6e5},latencyMode:'quality',avc:{format:'avc'}});const c=document.createElement('canvas');c.width=640;c.height=704;const x=c.getContext('2d',{alpha:false});
for(let i=0;i<180;i++){x.drawImage(shot(i*2,${JSON.stringify(state)},frame.ROOM,-420,-600).canvas,0,0);const f=new VideoFrame(c,{timestamp:i/24*1e6,duration:1e6/24});e.encode(f,{keyFrame:i%6===0});f.close();while(e.encodeQueueSize>8)await new Promise(r=>setTimeout(r,2))}await e.flush();
return await new Promise(async r=>{const f=new FileReader();f.onload=()=>r(f.result.split(',')[1]);f.readAsDataURL(await mp4({width:640,height:704,rate:24,setup,pictures}))})`))
  const boxes = []
  for (const [s, yaw] of [110, 250].entries()) { boxes[s] = []
    await t.run(HELP + `self.ALL=[];for(let g=0;g<=5;g++)ALL.push(copy(shot(${yaw}-YAW,{own:1,gone:g},frame.FINE,-420,-600),frame.FINE))`)
    for (let i = 1; i <= 5; i++) to(`${lang}-${s}b${i}.webp`, await t.run(HELP + `return await pack(ALL[${i}],.8)`))
    for (let i = 0; i <= 4; i++) { // the layer `i`: what is another between the picture with it and the picture without it
      const { data, box } = await t.run(HELP + `const W=frame.FINE.w,H=frame.FINE.h,a=ALL[${4 - i}].getContext('2d').getImageData(0,0,W,H),b=ALL[${5 - i}].getContext('2d').getImageData(0,0,W,H).data,A=a.data,m=new Float32Array(W*H);for(let p=0;p<W*H;p++){const d=Math.max(Math.abs(A[p*4]-b[p*4]),Math.abs(A[p*4+1]-b[p*4+1]),Math.abs(A[p*4+2]-b[p*4+2]));m[p]=Math.min(1,Math.max(0,(d-3)/14))}
const box=[1e9,1e9,-1e9,-1e9];for(let y=0;y<H;y++)for(let x=0;x<W;x++){let v=0;for(let j=-1;j<2;j++)for(let i=-1;i<2;i++){const u=x+i,w=y+j;if(u>=0&&w>=0&&u<W&&w<H)v=Math.max(v,m[w*W+u])}A[(y*W+x)*4+3]=v*255;if(v>.9&&y<600-205+346){box[0]=Math.min(box[0],x-420);box[1]=Math.min(box[1],y-600);box[2]=Math.max(box[2],x-420);box[3]=Math.max(box[3],y-600)}}
const c=document.createElement('canvas');c.width=W;c.height=H;c.getContext('2d').putImageData(a,0,0);return {data:await pack(c,.8),box}`)
      to(`${lang}-${s}c${i}.webp`, data); boxes[s][i] = box }
  }
  if (lang === 'fr') places.boxes = boxes
  to(`${lang}-last.webp`, await t.run(HELP + `return await pack(copy(shot(180-YAW,{own:1,rest:1,gone:5,tell:9},frame.FINE,-420,-600),frame.FINE),.84)`))
}
const n = v => Array.isArray(v) ? `[${v.map(n).join(', ')}]` : String(+v.toFixed(1))
writeFileSync(fileURLToPath(new URL('../set/places.js', import.meta.url)), `// Written by ../source/still.mjs: where things are in the pictures. The angle of the still one, the feet of its names, the top of its page; the layers seen from each side.\nexport const yaw = ${n(places.yaw)}, names = ${n(places.names)}, top = ${n(places.top)}\nexport const boxes = ${n(places.boxes)}\n`)
await t.close()
