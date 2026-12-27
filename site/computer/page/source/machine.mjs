// The pictures of the old computer (../../set/), taken from the machine itself with its browser: what one sees until it is there (../../machine.js).
//   node machine.mjs [wide|tall]      Run it again when the machine changes, or the page on its screen (the first page of the site). Through place.sh: it needs the hidden Chrome (9333).
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { tab } from '../../night/source/tab.mjs'
// how many centimetres the picture holds: left of the middle of the glass, over it, in all; one centimetre in points; how fine
const VIEWS = { wide: { left: 58, up: 19, size: [100, 65], cm: 18, files: [['', 1], ['-large', 5 / 3]], over: 13.4297, box: [42.798, 35.6513], off: .6432 }, tall: { left: 17, up: 21, size: [34, 67], cm: 14.5, files: [['', 26 / 14.5]], over: 15.0151, box: [26.8641, 39.2907], off: .011 } }
const only = process.argv[2]; let t = null
for (const [name, v] of Object.entries(VIEWS)) for (const lang of ['fr', 'en']) for (const [end, dots] of v.files) {
  if (only && only !== name) continue
  const [w, h] = v.size.map(n => Math.round(n * v.cm)), [bw, bh] = v.box.map(n => n * v.cm); t ??= await tab({ width: w, height: h, dots }); await t.size(w, h, dots)
  await t.open(`http://localhost:8125/lilyframe/computer/page/?lang=${lang}&level=high`, 1500)
  await t.run(`document.head.append(Object.assign(document.createElement('style'),{textContent:'html,body{overflow:hidden!important}.site-bar,.rest,.site-foot,.pond .words,.pond .under,.pond::after,.glass{display:none!important}.pond{height:${h}px!important;min-height:0!important;padding:0!important}.pond .machine{left:${v.left * v.cm - bw / 2 + v.off * v.cm}px!important;right:auto!important;width:${bw}px!important;top:${(v.up - v.over) * v.cm}px!important;height:${bh}px!important;min-height:0!important}'}));
for(let i=0;i<500&&!document.querySelector('.pond.ready');i++)await new Promise(r=>setTimeout(r,100));if(!document.querySelector('.pond.ready'))throw Error('no machine')`)
  await t.run(`const up=()=>{for(const f of document.querySelector('#page').contentDocument.querySelectorAll('.pages iframe'))f.contentWindow.scrollTo(0,0)};up();await new Promise(r=>setTimeout(r,4000));up()`)
  await new Promise(r => setTimeout(r, 9000)); const { result } = await t.say('Page.captureScreenshot', { format: 'webp', quality: 82 })
  const to = fileURLToPath(new URL(`../../set/${name}-${lang}${end}.webp`, import.meta.url)); writeFileSync(to, Buffer.from(result.data, 'base64')); console.log(to.split('/').pop(), (result.data.length * .75 / 1024 | 0) + ' KB', await t.run('return JSON.stringify([machine.pc.view.scale,machine.pc.view.cx,machine.pc.view.cy])'))
}
await t.close()
