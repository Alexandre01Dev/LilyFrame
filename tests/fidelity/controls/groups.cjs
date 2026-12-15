// Compare the legend, frame and contents as a group. The cell dimensions stay
// fixed so a misplaced legend cannot move the rest of the measurements.
const fs = require('node:fs')
const path = require('node:path')
const { spawnSync } = require('node:child_process')
const { pathToFileURL } = require('node:url')
const { chromium } = require('playwright-core')

const out = path.resolve(process.argv[2] || 'group-results')
const widths = [232, 300, 372]
const choice = (text, checked = true) => '<label class="choice"><input type="checkbox"' +
  (checked ? ' checked' : '') + '>' + text + '</label>'
const rows = [
  ['Basic', '<fieldset><legend>Access</legend>' + choice('Join the lobby') + '</fieldset>'],
  ['Disabled', '<fieldset disabled><legend>Network</legend>' + choice('Accept players') + '</fieldset>'],
  ['Flex', '<fieldset class="flex"><legend>Roles</legend>' + choice('Host') + choice('Guest', false) + '</fieldset>'],
  ['Grid', '<fieldset class="grid"><legend>Messages</legend>' + choice('Chat') + choice('Logs') + '</fieldset>'],
  ['Wrapped', '<fieldset class="wrap"><legend>Players who can open the shared world</legend>' + choice('Team members') + '</fieldset>'],
  ['Hidden', '<fieldset class="end"><legend hidden>Hidden</legend><legend>Actions</legend>' + choice('Start servers') + '</fieldset>'],
  ['Columns', '<div class="columns">West<br>North<br>South<br>East</div>']
]
const rowHeight = 126
const viewport = {width:widths.reduce((sum,w)=>sum+w+32,0),height:rowHeight*rows.length}

function fixture() {
  const cells = []
  let x = 0
  for (const width of widths) {
    rows.forEach(([label,html],i)=>cells.push({label,html,width,x:x+16,y:i*rowHeight}))
    x += width + 32
  }
  const page = `<!doctype html><html lang="en"><title>Grouped controls</title><style>
    ${fs.readFileSync(path.join(__dirname,'controls.css'),'utf8')}
    section {position:absolute;height:${rowHeight}px;display:flex;flex-direction:column;justify-content:center}
    fieldset {border-color:var(--edge);background:var(--lf-surface);min-width:0}
    .flex {display:flex;gap:14px;border:2px solid var(--mint);border-radius:12px}
    fieldset.grid {display:grid;grid-template-columns:1fr 1fr;gap:8px}
    fieldset.grid legend {margin-inline:auto;padding-inline:6px}
    fieldset.wrap {width:auto;padding-top:4px}
    fieldset.wrap legend {font-size:18px;line-height:23px}
    fieldset.end legend {margin-left:auto}
  </style><body>${cells.map(c=>`<section style="left:${c.x}px;top:${c.y}px;width:${c.width}px">${c.html}</section>`).join('')}</body></html>`
  fs.mkdirSync(out,{recursive:true})
  fs.writeFileSync(path.join(out,'index.html'),page)
  return cells.map(({html,...rest})=>rest)
}

async function compare(browser,theme,cells) {
  const file = path.join(out,theme+'.bmp')
  const start = Date.now()
  const run = spawnSync(process.env.FROGLIGHT || 'froglight',
    ['--site',out,'--page','index.html','--size',viewport.width+'x'+viewport.height,
      '--color-scheme',theme,'--frames','30','--capture',file],
    {cwd:out,windowsHide:true,encoding:'utf8',timeout:120000})
  fs.writeFileSync(path.join(out,theme+'.log'),run.stdout+'\n'+run.stderr)
  if (run.error || run.status!==0) throw run.error || Error(run.stderr)
  if (fs.statSync(file).mtimeMs < start-1000) throw Error('Stale capture')
  const page = await browser.newPage({viewport,colorScheme:theme})
  await page.goto(pathToFileURL(path.join(out,'index.html')).href)
  await page.evaluate(()=>document.fonts.ready)
  const shot = await page.screenshot({path:path.join(out,theme+'-chromium.png')})
  const images = ['data:image/png;base64,'+shot.toString('base64'),
    'data:image/bmp;base64,'+fs.readFileSync(file).toString('base64')]
  const {metrics,png} = await page.evaluate(async ({images,cells,rowHeight})=>{
    const renders = await Promise.all(images.map(async src=>{
      const im = new Image()
      im.src = src
      await im.decode()
      if(im.width!==innerWidth || im.height!==innerHeight) throw Error('Unexpected image size')
      const canvas = document.createElement('canvas')
      canvas.width = im.width
      canvas.height = im.height
      const ctx = canvas.getContext('2d',{willReadFrequently:true})
      ctx.drawImage(im,0,0)
      return ctx
    }))
    const metrics = cells.map(cell=>{
      const [a,b] = renders.map(ctx=>ctx.getImageData(cell.x-8,cell.y,cell.width+16,rowHeight).data)
      let changed = 0
      for (let i=0;i<a.length;i+=4) {
        if(Math.max(Math.abs(a[i]-b[i]),Math.abs(a[i+1]-b[i+1]),Math.abs(a[i+2]-b[i+2]))>=24) changed++
      }
      return {...cell,changed,percent:400*changed/a.length}
    })
    return {metrics,png:renders[1].canvas.toDataURL()}
  },{images,cells,rowHeight})
  fs.writeFileSync(path.join(out,theme+'-froglight.png'),Buffer.from(png.split(',')[1],'base64'))
  await page.close()
  console.log(theme,metrics.map(c=>c.label+' '+c.width+' '+c.changed).join(' | '))
  return metrics
}

async function main() {
  const cells = fixture()
  const browser = await chromium.launch({executablePath:process.env.CHROMIUM || chromium.executablePath()})
  try {
    const results = {}
    for (const theme of ['light','dark']) results[theme]=await compare(browser,theme,cells)
    fs.writeFileSync(path.join(out,'groups.json'),JSON.stringify(results,null,2))
    if(process.argv.includes('--check') && Object.values(results).flat().some(c=>c.percent>=1)) {
      throw Error('At least one group differs by 1% or more. Inspect '+path.join(out,'groups.json'))
    }
  } finally { await browser.close() }
}
main().catch(e=>{ console.error(e);process.exitCode=1 })
