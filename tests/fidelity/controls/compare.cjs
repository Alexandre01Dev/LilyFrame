// Run from Node. The page itself has no dependencies or test-only rendering paths.
const fs = require('node:fs')
const path = require('node:path')
const { pathToFileURL } = require('node:url')
const { spawnSync } = require('node:child_process')
const { chromium } = require('playwright-core')
const viewport = { width: 1200, height: 840 }
const out = path.resolve(process.argv[2] || 'control-results')
const threshold = 24
const png = bytes => 'data:image/png;base64,' + bytes.toString('base64')

async function collect(browser, theme) {
  const page = await browser.newPage({ viewport, colorScheme:theme, locale:process.env.CONTROL_LOCALE || 'fr-BE' })
  const errors = []
  page.on('pageerror', err => errors.push(String(err)))
  await page.goto(pathToFileURL(path.join(__dirname, 'index.html')).href)
  await page.evaluate(() => document.fonts.ready)
  const tabs = await page.locator('#categories button').evaluateAll(buttons =>
    buttons.map(button => {
      const r = button.getBoundingClientRect()
      return { title:button.textContent, x:Math.round(r.x + r.width / 2), y:Math.round(r.y + r.height / 2) }
    })
  )
  if (!tabs.length) throw Error('Empty gallery. ' + errors.join('\n'))
  const args = ['--site', __dirname, '--page', 'index.html', '--size', '1200x840', '--color-scheme', theme,
    '--frames', '45', '--steps-after', '880', '--wait', '480']
  const groups = []
  function click(x,y) {
    args.push('--click', x + ',' + y, '--wait', '360')
    return page.mouse.click(x,y)
  }
  async function capture(tab, name, filter) {
    const prefix = path.join(out, theme + '-' + name.toLowerCase())
    const cases = await page.locator('.sample').evaluateAll(nodes => nodes.map(node => {
      const box = node.querySelector('.example').getBoundingClientRect()
      // Include the outline and shadows, excluding labels and the sample's own border.
      return { label:node.querySelector('h2').textContent, x:Math.round(box.x)-10, y:Math.round(box.y)-4,
        width:Math.round(box.width)+20, height:Math.round(box.height)+14 }
    }))
    if (cases.length !== 12 || cases.some(c => c.y + c.height > viewport.height || c.x < 0 || c.x + c.width > viewport.width))
      throw Error('Missing or clipped case in ' + name)
    const reference = await page.screenshot({path:prefix + '-chromium.png'})
    args.push('--shot', prefix + '.bmp')
    groups.push({theme, title:name, tab, prefix, cases:filter ? filter.map(index => cases[index]) : cases, reference:png(reference)})
  }
  for (const [i, tab] of tabs.entries()) {
    if (i) await click(tab.x,tab.y)
    await capture(tab, tab.title)
    if (tab.title === 'Fields') {
      await click(90,225)
      await capture(tab, 'Focus', [0])
    }
    if (tab.title === 'Choices') {
      await click(51,225)
      await click(439,397)
      await click(827,397)
      await click(51,569)
      await click(447,569)
      await capture(tab, 'Toggled', [0,4,5,6,7])
    }
    if (tab.title === 'Actions') {
      await click(64,581)
      await click(460,569)
      await capture(tab, 'Expanded', [6,7])
      await click(476,742)
      await capture(tab, 'Popover', [4,10])
      args.push('--key','Escape','--wait','240')
      await page.keyboard.press('Escape')
    }
  }
  if (errors.length) throw Error(errors.join('\n'))
  args.push('--wait','100','--capture', path.join(out, theme + '-end.bmp'))
  const started = Date.now()
  const run = spawnSync(process.env.FROGLIGHT || 'froglight', args, {cwd:out,windowsHide:true, encoding:'utf8',timeout:120000})
  fs.writeFileSync(path.join(out, theme + '.log'), run.stdout + '\n' + run.stderr)
  if (run.error || run.status !== 0) throw run.error || Error(run.stderr)
  for (const g of groups) {
    const imagePath = g.prefix + '.bmp'
    if (fs.statSync(imagePath).mtimeMs < started - 1000) throw Error('Stale capture for ' + g.title)
    const bmp = 'data:image/bmp;base64,' + fs.readFileSync(imagePath).toString('base64')
    const result = await page.evaluate(async ({reference, bmp, cases, tab, threshold}) => {
      async function draw(src) {
        const image = new Image()
        image.src = src
        await image.decode()
        const canvas = document.createElement('canvas')
        if (image.width !== innerWidth || image.height !== innerHeight) throw Error('Wrong screenshot dimensions')
        canvas.width = innerWidth
        canvas.height = innerHeight
        const ctx = canvas.getContext('2d',{willReadFrequently:true})
        ctx.drawImage(image, 0, 0)
        return ctx
      }
      const a = await draw(reference)
      const b = await draw(bmp)
      // The selected tab is solid. Reject a missed click instead of comparing different pages.
      const tabPixel = c => c.getImageData(tab.x, tab.y-14, 1, 1).data
      if (tabPixel(a).some((n,i) => Math.abs(n-tabPixel(b)[i]) > threshold))
        throw Error('Wrong active group in FrogLight for ' + tab.title)
      const results = cases.map(rect => {
        const {x,y,width,height} = rect
        const left = a.getImageData(x,y,width,height).data
        const right = b.getImageData(x,y,width,height).data
        let changed = 0, absolute = 0, inkA = 0, inkB = 0
        for (let p = 0; p < left.length; p += 4) {
          let max = 0, aa = 0, bb = 0
          for (let k=0; k<3; k++) {
            const diff = Math.abs(left[p+k]-right[p+k])
            absolute += diff
            max = Math.max(max, diff)
            aa = Math.max(aa, Math.abs(left[p+k]-left[k]))
            bb = Math.max(bb, Math.abs(right[p+k]-right[k]))
          }
          if (max >= threshold) changed++
          if (aa >= threshold) inkA++
          if (bb >= threshold) inkB++
        }
        const total = width*height
        return {...rect, changed, percent:changed*100/total, mae:absolute/(3*total), inkA, inkB }
      })
      return { actual:b.canvas.toDataURL(), results }
    }, {reference:g.reference, bmp, cases:g.cases, tab:g.tab, threshold})
    fs.writeFileSync(g.prefix + '-froglight.png', Buffer.from(result.actual.split(',')[1], 'base64'))
    g.actual = result.actual
    g.cases = result.results
    delete g.prefix
    delete g.tab
    console.log(theme, g.title, g.cases.reduce((n,c) => n+c.changed,0), 'changed pixels')
  }
  // A wrong 20px checkmark can disappear in the area score of a whole cell.
  // Compare each toggle's own region before and after the click, in each engine.
  const before = groups.find(g => g.title === 'Choices')
  const after = groups.find(g => g.title === 'Toggled')
  const toggles = await page.evaluate(async ({before,after,threshold}) => {
    async function pixels(url) {
      const img = new Image()
      img.src = url
      await img.decode()
      const canvas = document.createElement('canvas')
      canvas.width = img.width
      canvas.height = img.height
      const ctx = canvas.getContext('2d',{willReadFrequently:true})
      ctx.drawImage(img,0,0)
      return ctx
    }
    const checks = []
    for (const engine of ['reference','actual']) {
      const a = await pixels(before[engine])
      const b = await pixels(after[engine])
      for (const rect of after.cases) {
        const sample = ctx => ctx.getImageData(rect.x+8,rect.y+42,44,28).data
        const v = sample(a), w = sample(b)
        let changed = 0
        for (let p=0; p<v.length; p+=4) {
          if ([0,1,2].some(k=>Math.abs(v[p+k]-w[p+k])>=threshold)) changed++
        }
        const shouldChange = rect.label !== 'Checkbox · disabled'
        checks.push({engine,label:rect.label,changed,pass:shouldChange ? changed>=30 : changed===0})
      }
    }
    return checks
  },{before,after,threshold})
  fs.writeFileSync(path.join(out,theme+'-toggles.json'),JSON.stringify(toggles,null,2))
  const failures = toggles.filter(t => !t.pass)
  if (failures.length) {
    console.error('Unexpected control changes:', failures)
    process.exitCode = 1
  }
  await page.close()
  return groups
}

async function main() {
  fs.mkdirSync(out,{recursive:true})
  const browser = await chromium.launch({args:['--lang=' + (process.env.CONTROL_LOCALE || 'fr-BE')],executablePath:process.env.CHROMIUM || chromium.executablePath()})
  try {
    const groups = []
    for (const theme of ['light','dark']) groups.push(...await collect(browser,theme))
    const meta = {locale:process.env.CONTROL_LOCALE || 'fr-BE',chromium:browser.version(),viewport,threshold}
    fs.writeFileSync(path.join(out, 'metrics.json'), JSON.stringify({...meta,groups:groups.map(({theme,title,cases})=>({theme,title,cases}))},null,2))
    fs.writeFileSync(path.join(out,'report.html'), report(groups,meta))
  } finally {
    await browser.close()
  }
}
main().catch(e => { console.error(e); process.exitCode = 1 })

function report(groups, meta) {
  // Optional baseline from a previous build. Refuse to compare different galleries.
  const baseline = process.argv[3]
  if (baseline) {
    const prior = JSON.parse(fs.readFileSync(path.join(baseline, 'metrics.json'), 'utf8'))
    if (prior.chromium !== meta.chromium || prior.locale !== meta.locale || prior.threshold !== meta.threshold ||
        prior.groups.length !== groups.length) throw Error('Incompatible baseline')
    for (const [index, group] of groups.entries()) {
      const earlier = prior.groups[index]
      const prefix = path.join(baseline, group.theme + '-' + group.title.toLowerCase())
      if (group.title !== earlier.title || group.theme !== earlier.theme ||
          earlier.cases.length !== group.cases.length ||
          earlier.cases.some((c,i) => ['label','x','y','width','height'].some(k => c[k] !== group.cases[i][k])))
        throw Error('Baseline has a different gallery')
      group.before = png(fs.readFileSync(prefix + '-froglight.png'))
      group.previous = earlier.cases
    }
  }
  const template = fs.readFileSync(path.join(__dirname,'report.html'),'utf8')
  return template.replace('/*DATA*/null', () => JSON.stringify({groups,meta}).replaceAll('<','\\u003c'))
}
