// Exercise the More controls with different content and sizes, outside the gallery.
const fs = require('node:fs')
const path = require('node:path')
const { spawnSync } = require('node:child_process')
const { pathToFileURL } = require('node:url')
const { chromium } = require('playwright-core')
const assert = require('node:assert/strict')
const out = path.resolve(process.argv[2] || 'control-variants')
const viewport = {width:780,height:420}
const themes = ['light','dark']
const lines = 'First line<br>Second line<br>Third line'
const examples = [
  ...[82,90,150].map(w=>['clamp-'+w,'<div style="width:'+w+'px">'+lines+'</div>']),
  ['two-lines','<div>First line<br>Second line</div>'],
  ['trailing-break','<div>First line<br>Second line<br>   </div>'],
  ['inline','<div>First line<br>Second <b>line</b><br>Third line</div>'],
  ['hidden','<img alt="Mountain unavailable" style="visibility:hidden">'],
  ['decorative','<img alt="">'],
  ['title','<img title="No photograph">'],
  ...[14,16,18].map(s=>['root-'+s,'<math style="font-size:'+s+'px"><msqrt><mi>x</mi><mo>+</mo><mn>9</mn></msqrt><mo>=</mo><mn>4</mn></math>'])
]
fs.mkdirSync(out,{recursive:true})
const file = path.join(out,'index.html')
fs.writeFileSync(file,`<!doctype html><meta charset="UTF-8"><title>Control edge cases</title>
<style>
body{margin:0;font:16px/24px "Segoe UI";color:#161826;background:white}
@media(prefers-color-scheme:dark){body{color:#f3f5ff;background:#202333}}
section{position:absolute;display:flex;align-items:center;width:224px;height:104px}
div{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
</style><body>${examples.map(([,html],i)=>'<section style="top:'+Math.floor(i/3)*105+'px;left:'+(i%3*260+16)+'px">'+html+'</section>').join('')}</body>`)
;(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROMIUM || chromium.executablePath()})
  let different=0
  try{
    for (const theme of themes) {
      const page = await browser.newPage({viewport,colorScheme:theme})
      await page.goto(pathToFileURL(file).href)
      await page.evaluate(()=>document.fonts.ready)
      const prefix=path.join(out,theme)
      const ref=await page.screenshot({path:prefix+'-chromium.png'})
      const start=Date.now()
      const r=spawnSync(process.env.FROGLIGHT || 'froglight',['--site',out,'--page','index.html','--size','780x420','--frames','30','--color-scheme',theme,'--capture',prefix+'.bmp'],{windowsHide:true,cwd:out,timeout:120000})
      if(r.error) throw r.error
      assert.equal(r.status,0,String(r.stderr))
      assert.ok(fs.statSync(prefix+'.bmp').mtimeMs>=start-1000,'Stale capture')
      const images=['data:image/png;base64,'+ref.toString('base64'),'data:image/bmp;base64,'+fs.readFileSync(prefix+'.bmp').toString('base64')]
      const {results,png}=await page.evaluate(async ({images,labels})=>{
        const renders=await Promise.all(images.map(async src=>{
          const im=new Image()
          im.src=src
          await im.decode()
          if(im.width!==innerWidth||im.height!==innerHeight)throw Error('Viewport mismatch')
          const canvas=document.createElement('canvas')
          canvas.width=im.width
          canvas.height=im.height
          const ctx=canvas.getContext('2d',{willReadFrequently:true})
          ctx.drawImage(im,0,0)
          return ctx
        }))
        const results=labels.map((label,i)=>{
          const bounds=renders.map(ctx=>{
            const {data}=ctx.getImageData(i%3*260,Math.floor(i/3)*105,260,105)
            const xs=[],ys=[]
            for(let j=0;j<data.length;j+=4){
              if([0,1,2].some(k=>Math.abs(data[j+k]-data[k])>48)){
                xs.push((j/4)%260)
                ys.push(Math.floor(j/1040))
              }
            }
            return xs.length?[Math.min(...xs),Math.min(...ys),Math.max(...xs),Math.max(...ys)]:[]
          })
          return {label,reference:bounds[0],actual:bounds[1]}
        })
        return {results,png:renders[1].canvas.toDataURL()}
      },{images,labels:examples.map(([label])=>label)})
      fs.writeFileSync(prefix+'-froglight.png',Buffer.from(png.split(',')[1],'base64'))
      fs.writeFileSync(prefix+'.json',JSON.stringify(results,null,2))
      for (const r of results) {
        const expected=['hidden','decorative'].includes(r.label) ? 0 : 4
        assert.equal(r.reference.length,expected,'Unexpected reference for '+r.label)
        assert.equal(r.actual.length,expected,'Unexpected visibility for '+r.label)
        if (r.reference.some((coordinate,i)=>coordinate!==r.actual[i])) {
          different++
          console.log(theme,r.label,r.reference,r.actual)
        }
      }
      await page.close()
    }
    const count=examples.length*themes.length
    console.log((count-different)+'/'+count+' matching ink bounds')
    if(process.argv.includes('--exact')) assert.equal(different,0,'Ink bounds differ')
  }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1})
