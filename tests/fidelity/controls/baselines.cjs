// Compare the bounds of actual text ink. A shifted caption may account for
// less than one percent of a screenshot even when every letter is misplaced.
const fs = require('node:fs')
const path = require('node:path')
const { pathToFileURL } = require('node:url')
const { spawnSync } = require('node:child_process')
const { chromium } = require('playwright-core')

const out = path.resolve(process.argv[2] || 'baseline-results')
const styles = ['normal', '22px', '25px', '1.5']
const fonts = ['Segoe UI', 'Arial', 'Consolas']
const sizes = [13, 16, 20]
const modes = ['input', 'select', 'plain']
const cell = { width:128, height:50 }
const columns = styles.length * modes.length
const viewport = { width:cell.width * columns, height:cell.height * sizes.length * fonts.length * 2 }

function fixture() {
  const cases = []
  for (const font of fonts) for (const size of sizes) for (const height of [38, 43]) {
    for (const kind of modes) for (const line of styles) {
      const description = [kind, font, size, height, line].join(' ')
      const x = cases.length % columns * cell.width
      const y = Math.floor(cases.length / columns) * cell.height
      const style = 'left:' + x + 'px;top:' + y + 'px;height:' + height + 'px;font:' + size + 'px/' + line + ' &quot;' + font + '&quot;'
      const attributes = ' aria-label="' + description + '" style="' + style + '"'
      const html = kind === 'input' ? '<input value="Mix gy"' + attributes + '>' :
        '<select class="' + kind + '"' + attributes + '><option>Mix gy</option></select>'
      cases.push({x, y, kind, font, size, height, line, html})
    }
  }
  const page = '<!doctype html><html lang="en"><title>Control typography</title><style>' +
    'body{margin:0;background:white} input,select{position:absolute;box-sizing:border-box;width:120px;' +
    'margin:0;padding:4px 8px;border:1px solid silver;background:white;color:black}.plain{appearance:none}' +
    '</style><body>' + cases.map(c => c.html).join('') + '</body></html>'
  fs.mkdirSync(out, {recursive:true})
  fs.writeFileSync(path.join(out, 'index.html'), page)
  return cases.map(({html, ...rest})=>rest)
}

async function main() {
  const cases = fixture()
  const target = path.join(out, 'controls.bmp')
  const start = Date.now()
  const run = spawnSync(process.env.FROGLIGHT || 'froglight',
    ['--site', out, '--page','index.html','--size',viewport.width+'x'+viewport.height,
      '--color-scheme','light','--frames','30','--capture',target],
    {cwd:out,windowsHide:true,encoding:'utf8',timeout:120000})
  fs.writeFileSync(path.join(out, 'run.log'), run.stdout + '\n' + run.stderr)
  if (run.error || run.status !== 0) throw run.error || Error(run.stderr)
  if (fs.statSync(target).mtimeMs < start - 1000) throw Error('Stale capture')
  const browser = await chromium.launch({executablePath:process.env.CHROMIUM || chromium.executablePath()})
  try {
    const page = await browser.newPage({viewport, colorScheme:'light'})
    await page.goto(pathToFileURL(path.join(out, 'index.html')).href)
    await page.evaluate(()=>document.fonts.ready)
    const screenshot = await page.screenshot({path:path.join(out,'chromium.png')})
    const images = ['data:image/png;base64,'+screenshot.toString('base64'),
      'data:image/bmp;base64,'+fs.readFileSync(target).toString('base64')]
    const {rows, png} = await page.evaluate(async ({cases,images})=>{
      const pages = await Promise.all(images.map(async src=>{
        const im = new Image()
        im.src = src
        await im.decode()
        if (im.width !== innerWidth || im.height !== innerHeight) throw Error('Capture dimensions')
        const canvas = document.createElement('canvas')
        canvas.width = im.width
        canvas.height = im.height
        const ctx = canvas.getContext('2d',{willReadFrequently:true})
        ctx.drawImage(im,0,0)
        return ctx
      }))
      const rows = cases.map(test=>{
        const bounds = pages.map(ctx=>{
          const pixels = ctx.getImageData(test.x,test.y,96,test.height).data
          let left = 96, top = test.height, right = 0, bottom = 0
          for (let i=0; i<pixels.length; i+=4) if (pixels[i+1]<120) {
            const x = i/4 % 96, y = Math.floor(i/384)
            left = Math.min(left,x)
            top = Math.min(top,y)
            right = Math.max(right,x)
            bottom = Math.max(bottom,y)
          }
          if (left >= right || top >= bottom) throw Error('Missing caption '+JSON.stringify(test))
          return [left,top,right,bottom]
        })
        return {...test, bounds, delta:bounds[1].map((v,i)=>v-bounds[0][i])}
      })
      return {rows, png:pages[1].canvas.toDataURL()}
    }, {cases, images})
    fs.writeFileSync(path.join(out,'froglight.png'),Buffer.from(png.split(',')[1],'base64'))
    fs.writeFileSync(path.join(out,'bounds.json'),JSON.stringify(rows,null,2))
    for (const kind of modes) {
      const group = rows.filter(r=>r.kind===kind)
      const exact = group.filter(r=>r.delta.every(d=>d===0)).length
      console.log(kind, exact + '/' + group.length, 'matching caption bounds')
    }
    if (process.argv.includes('--exact') && rows.some(r=>r.delta.some(d=>d!==0))) {
      throw Error('Caption bounds differ. Inspect '+path.join(out,'bounds.json'))
    }
  } finally {
    await browser.close()
  }
}
main().catch(e=>{ console.error(e); process.exitCode = 1 })
