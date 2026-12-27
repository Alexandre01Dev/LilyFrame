// The two films made beforehand, with the export of the page itself (../export.js):  node films.mjs
// It needs the local server (8125) and the hidden Chrome (9333): run it through place.sh.
import { writeFileSync } from 'node:fs'
import { tab } from '../../night/source/tab.mjs'
const t = await tab({ width: 1000, height: 700 })
// (the small ones are shown on the cloth of the still picture: a picture to begin from every fifth, so that the ruler moves in them at once)
for (const [lang, name, small] of [['fr', 'nenuphar.mp4'], ['en', 'lily-pad.mp4'], ['fr', 'set/film-fr.mp4', 1], ['en', 'set/film-en.mp4', 1]]) {
  if (process.argv[2] === 'small' && !small) continue
  await t.open(`http://localhost:8125/lilyframe/computer/motion/film/?lang=${lang}&n=0`, 1500)
  const data = await t.run(`const {able,exporting}=await import('/lilyframe/computer/motion/export.js');const how=await able();${small ? "Object.assign(how,{codec:'avc1.42e01e',width:640,height:360,bitrate:5e5,keys:6});" : ''}const b=await exporting(film,how);return await new Promise(r=>{const q=new FileReader();q.onload=()=>r(q.result.split(',')[1]);q.readAsDataURL(b)})`)
  writeFileSync(new URL('../' + name, import.meta.url), Buffer.from(data, 'base64')); console.log(name, (data.length * .75 / 1e6).toFixed(1) + ' MB')
}
await t.close()
