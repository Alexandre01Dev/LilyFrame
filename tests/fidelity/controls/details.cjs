// Check small landmarks in compare.cjs captures independently of the area score.
// The regions are specific to the More fixture at 1200 x 840, Windows, Segoe UI.
const fs = require('node:fs')
const path = require('node:path')
const { chromium } = require('playwright-core')
const out = path.resolve(process.argv[2] || 'control-results')

function shot(theme, engine) {
  const file = path.join(out, theme+'-more-'+engine+'.png')
  return 'data:image/png;base64,' + fs.readFileSync(file).toString('base64')
}

async function landmarks(src) {
  const image = new Image()
  image.src = src
  await image.decode()
  const canvas = document.createElement('canvas')
  const ctx = canvas.getContext('2d',{willReadFrequently:true})
  if (image.width !== 1200 || image.height !== 840) throw Error('Unexpected More viewport')
  canvas.width = image.width
  canvas.height = image.height
  ctx.drawImage(image,0,0)
  // Sample the background outside each text run, including the fallback icon.
  function ink(x,y,width,height) {
    const bg = ctx.getImageData(x-3,y,1,1).data
    const {data} = ctx.getImageData(x,y,width,height)
    const xs = new Set(), ys = new Map()
    let pixels = 0, green = 0
    for (let i=0;i<width*height;i++) {
      const offset = i*4
      const d = k => Math.abs(data[offset+k]-bg[k])
      if (Math.max(d(0),d(1),d(2)) < 48) continue
      if (data[offset+1] > Math.max(data[offset],data[offset+2])+32) green++
      const row = y+Math.floor(i/width)
      xs.add(x+i%width)
      ys.set(row,(ys.get(row)||0)+1)
      pixels++
    }
    if (!pixels) return null
    const bar = [...ys].find(([,count])=>count>=30)
    return {left:Math.min(...xs),right:Math.max(...xs),top:Math.min(...ys.keys()),bottom:Math.max(...ys.keys()),
      runs:[...xs].filter(x=>!xs.has(x-1)).length,pixels,green,bar:bar?.[0]}
  }
  return {
    formula:ink(812,375,94,55),
    result:ink(885,378,18,42),
    icon:ink(41,540,16,36),
    alt:ink(57,540,200,40),
    dots:ink(105,743,35,25),
    thirdLine:ink(41,769,150,25)
  }
}

function checks(a,b) {
  const match = (key,props,limit=0)=>Boolean(a[key] && b[key] &&
    props.every(p=>Math.abs(a[key][p]-b[key][p])<=limit))
  const vertical = ['top','bottom']
  return {
    radical:match('formula',['bar',...vertical]) && match('formula',['left','right'],1)
      && match('result',vertical),
    fallback:match('icon',['left','right',...vertical]) && b.icon.green>8
      && b.icon.pixels>=a.icon.pixels*0.75 && match('alt',['left','right',...vertical],1),
    ellipsis:match('dots',['left','right',...vertical],1) && b.dots.runs===3 && !b.thirdLine
  }
}

async function main() {
  const browser = await chromium.launch({executablePath:process.env.CHROMIUM || chromium.executablePath()})
  try {
    const page = await browser.newPage()
    const results = {}
    for (const theme of ['light','dark']) {
      const reference = await page.evaluate(landmarks,shot(theme,'chromium'))
      const actual = await page.evaluate(landmarks,shot(theme,'froglight'))
      if (!Object.values(checks(reference,reference)).every(Boolean)) throw Error('Unexpected reference in '+theme)
      const pass = checks(reference,actual)
      results[theme] = {reference,actual,pass}
      console.log(theme,pass)
    }
    fs.writeFileSync(path.join(out,'details.json'),JSON.stringify(results,null,2))
    if (process.argv.includes('--check') && Object.values(results).some(r=>Object.values(r.pass).includes(false))) {
      throw Error('Inspect '+path.join(out,'details.json'))
    }
  } finally { await browser.close() }
}
main().catch(e=>{ console.error(e);process.exitCode=1 })
