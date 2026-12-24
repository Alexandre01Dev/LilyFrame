// The still pictures of the scenes, taken from the scenes themselves: what one sees at the level 'still', and before the scene is there (../../perf/perf.js).
//   node stills.mjs [far|box|motion|memory …] : all of them when none is named. Run it again after any change of a scene.
// It needs the local server (8125) and the hidden Chrome (9333): run it through place.sh.
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import * as sets from '../sets.js'
import { memory } from '../../memory/set.js'
import { tab } from './tab.mjs'
const only = process.argv.slice(2), views = ['wide', 'tall'], langs = ['fr', 'en'], jobs = []
const JOBS = { far: { page: 'page/far/', set: sets.far }, box: { page: 'page/box/', set: sets.box }, motion: { page: 'motion/', set: sets.cinema }, memory: { page: 'memory/', set: memory } }
const add = (piece, view, lang, file, before, more = {}) => { if (!only.length || only.includes(piece)) jobs.push({ piece, view, lang, file, before, ...more }) }
for (const view of views) {
  add('far', view, 'fr', view, '')
  for (const lang of langs) {
    add('box', view, lang, `${view}-${lang}`, 's.bare=true;scene.choose(-1)')
    ;['manual', 'disk', 'card'].forEach((name, i) => add('box', view, lang, `${view}-${lang}-${name}`, `s.bare=true;scene.choose(${i})`, { crop: name }))
    add('motion', view, lang, `${view}-${lang}`, 'scene.show(149)')
    for (const kept of [0, 1, 2, 3]) for (const open of [false, true]) add('memory', view, lang, `${view}-${lang}-${kept}${open ? 'o' : ''}`, `scene.put(${kept},${open})`)
  }
}
let last = '', t = null
for (const { piece, view, lang, file, before, crop } of jobs) {
  const { page, set } = JOBS[piece], [w, h] = set.views[view].frame, key = piece + view + lang
  if (key !== last) {
    t ??= await tab({ width: 1440, height: 1000 }); last = key; await t.size(view === 'wide' ? Math.max(1100, w) : Math.min(860, w), h); await t.open(`http://localhost:8125/lilyframe/computer/${page}?lang=${lang}&level=high`, 1500)
    await t.run(`const s=scene.scene??scene;document.querySelector('.night-box').style.cssText='position:fixed;inset:0 auto auto 0;margin:0;width:${w}px;height:${h}px;max-width:none;z-index:99';for(let i=0;i<300&&!s.moving;i++)await new Promise(r=>setTimeout(r,50));if(!s.moving)throw Error('the scene is not there')`)
  }
  const data = await t.run(`const s=scene.scene??scene;${before};for(let i=0;i<${crop || before ? 50 : 20};i++){s.wake();await new Promise(r=>setTimeout(r,60))}const n=s.night,draw=n.draw;
const c=await new Promise(r=>{n.draw=o=>{n.size(${w},${h},1,[0,0]);draw.call(n,{...o,ends:[1,1]});n.draw=draw;const c=document.createElement('canvas');c.width=${w};c.height=${h};c.getContext('2d').drawImage(s.canvas(),0,0);r(c)};s.wake()});let out=c;
${crop ? `const {around}=await import('/lilyframe/computer/page/box/box.js'),[x,y,cw,ch]=around(s.view,'${crop}');out=document.createElement('canvas');out.width=cw;out.height=ch;const p=out.getContext('2d');p.drawImage(c,-x,-y);p.globalCompositeOperation='destination-in';
const fade=(x0,y0,x1,y1,l)=>{const g=p.createLinearGradient(x0,y0,x1,y1),e=130/l;for(let i=0;i<=8;i++){const k=i/8,v=k*k*(3-2*k);g.addColorStop(k*e,'rgba(0,0,0,'+v+')');g.addColorStop(1-k*e,'rgba(0,0,0,'+v+')')}p.fillStyle=g;p.fillRect(0,0,cw,ch)};fade(0,0,cw,0,cw);fade(0,0,0,ch,ch);` : ''}
return await new Promise(r=>out.toBlob(f=>{const q=new FileReader();q.onload=()=>r(q.result.split(',')[1]);q.readAsDataURL(f)},'image/webp',${piece === 'memory' ? .78 : .82}))`)
  const to = fileURLToPath(new URL(`../../${set.files}${file}.webp`, import.meta.url)); writeFileSync(to, Buffer.from(data, 'base64')); console.log(piece, file, (data.length * .75 / 1024 | 0) + ' KB')
}
await t?.close()
