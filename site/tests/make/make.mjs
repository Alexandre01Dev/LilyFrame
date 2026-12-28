// node make.mjs: has LilyFrame test the shop of shop.js and photograph it, with no window, then keeps its answers in ../results.js and its pictures
// in ../pictures. Nothing is typed by hand: a time, a message or a share of changed pixels on the page is one that the engine gave.
// WORK: a folder for the runs. FROGLIGHT: the engine's program. It needs ffmpeg and cwebp for the pictures.
import { execFile } from 'node:child_process'
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { css, DARK, euros, flower, html, LANGS, options, PRICES, start, test, WORDS } from '../shop.js'
const here = dirname(fileURLToPath(import.meta.url)), site = resolve(here, '../..'), WORK = resolve(process.env.WORK), F = resolve(process.env.FROGLIGHT), only = process.argv.slice(2), sh = promisify(execFile)
const env = { ...process.env, HOME: join(WORK, 'home'), LILYFRAME_CACHE: join(WORK, 'cache'), FROG_TRACE: '0', FROG_JSBRIDGE: join(dirname(F), 'v8/lilyframe_jsbridge.dylib') }
export const SIZES = { laptop: '760x475', tablet: '480x640', phone: '300x627' }
const SITE = ['fr', 'en']
const head = (l, title, style) => `<!doctype html>\n<html lang="${l}">\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width">\n<title>${title}</title>\n<style>\n@font-face{font-family:Fira;src:url(regular.woff2);font-weight:400}\n@font-face{font-family:Fira;src:url(medium.woff2);font-weight:500}\nhtml,body{margin:0;height:100%}\n${style}\n</style>\n`
const page = (l, { bug = false, more = '', prices = PRICES } = {}) => `${head(l, WORDS[l].shop, css('@media ', `@media (prefers-color-scheme:dark){.shop{${DARK}}}`) + more)}<body class="shop">${html(l, '', prices)}\n<script>(${start})(document.body, ${JSON.stringify(options(l, bug, prices))})</script>\n</body>\n</html>\n`
const SKY = [['#FFE3EE', '#F58FB6'], ['#FFF3CC', '#FFC94A'], ['#DDEFF0', '#7FB9BE'], ['#DCE7FF', '#7FA2F2']]
const poster = (l, i) => `${head(l, WORDS[l].names[i], `body{height:100%;background:linear-gradient(${SKY[i][0]},${SKY[i][1]});color:#12303A;font:400 22px/1.3 Fira;position:relative;overflow:hidden}h1{position:absolute;left:30px;right:20px;top:30px;margin:0;font-size:58px;line-height:1;font-weight:500;letter-spacing:-2px}svg{position:absolute;left:-46px;top:196px;width:500px;height:325px}p{position:absolute;left:30px;bottom:24px;margin:0}b{position:absolute;right:30px;bottom:16px;font-size:40px;font-weight:500}`)}<body><h1>${WORDS[l].names[i]}</h1>${flower(i)}<p>${WORDS[l].shop}</p><b>${euros(PRICES[i], l)}</b></body>\n</html>\n`
const put = (name, text) => { const d = join(WORK, name, 'shop'); mkdirSync(d, { recursive: true }); writeFileSync(join(d, 'index.html'), text); for (const [a, b] of [['regular', 'Regular'], ['medium', 'Medium']]) copyFileSync(join(site, `home/fonts/FiraSans-${b}.woff2`), join(d, a + '.woff2')); return join(WORK, name) }
const run = async (cwd, ...args) => { const from = Date.now(); let out, code = 0; try { const r = await sh(F, args, { cwd, env, timeout: 60000, maxBuffer: 1 << 24 }); out = r.stdout + r.stderr } catch (e) { out = (e.stdout ?? '') + (e.stderr ?? ''); code = e.code } return { code, out, took: Date.now() - from } }
const tried = async (dir, size, file, ...more) => { const r = await run(dir, '--site', 'shop', '--size', size, '--color-scheme', 'light', '--test', file, ...more), ms = +(/^\s*(?:ok|FAIL|ÉCHEC|X).*\((\d+) ms\)/m.exec(r.out)?.[1] ?? 0); if (!/ passed, \d+ failed/.test(r.out)) throw Error(r.out.slice(-900)); return { ...r, ms } }
const middle = l => l.sort((a, b) => a - b)[l.length >> 1]
const webp = async (bmp, name, exact, crop) => { const png = join(WORK, 'x-' + name + '.png'); mkdirSync(join(here, '../pictures'), { recursive: true }); await sh('ffmpeg', ['-nostdin', '-v', 'error', '-y', '-i', bmp, ...(crop ? ['-vf', `crop=600:484:${crop}`] : []), '-frames:v', '1', png]); await sh('cwebp', ['-quiet', ...(exact ? ['-lossless', '-m', '6'] : ['-q', '82', '-m', '6', '-sharp_yuv']), png, '-o', join(here, `../pictures/${name}.webp`)]) }
/** The test's lines with a picture after some of them. */
const steps = (l, name, shots) => { const lines = test(l, 'flet'); return [lines[0], ...lines.slice(1, -1).flatMap((x, i) => shots.includes(i) ? [`  page.screenshot({ path: "${name}${i}.bmp" });`, x] : [x]), ...(shots.includes(4) ? [`  page.screenshot({ path: "${name}4.bmp" });`] : []), '}'].join('\n') }
const all = async (jobs, n = 3) => { const l = jobs.filter(f => !process.env.JOB || String(f).includes(process.env.JOB)); await Promise.all(Array.from({ length: n }, async () => { while (l.length) await l.shift()() })) }

const file = join(here, '../results.js'), old = await import('../results.js').then(m => m.RESULTS, () => ({})), R = { ...old }, on = n => !only.length || only.includes(n)
if (on('test')) for (const l of SITE) {
  const good = put(l + '-good', page(l)), bad = put(l + '-bad', page(l, { bug: true })); for (const d of [good, bad]) { writeFileSync(join(d, 'shop.test.flet'), test(l, 'flet').join('\n') + '\n'); writeFileSync(join(d, 'shop.spec.ts'), test(l, 'ts').join('\n') + '\n') }
  R[l] = { ...R[l], flet: {}, ts: {} }
  for (const kind of ['flet', 'ts']) for (const [n, size] of Object.entries(SIZES)) { const ms = []; for (let i = 0; i < 5; i++) { const r = await tried(good, size, kind === 'ts' ? 'shop.spec.ts' : 'shop.test.flet'); if (r.code) throw Error(r.out.slice(-900)); ms.push(r.ms) } R[l][kind][n] = middle(ms) }
  let r; for (const size of Object.values(SIZES)) { r = await tried(bad, size, 'shop.test.flet'); if (!r.code || !/14/.test(r.out)) throw Error('the bug was not seen') } R[l].failure = r.out.split('\n').filter(x => /ÉCHEC|FAIL|expect/.test(x)).map(x => x.trim()); console.log(l, R[l])
}
if (on('pictures')) await all(SITE.flatMap(l => [
  ...Object.entries(SIZES).flatMap(([n, size]) => ['light', 'dark'].map(c => async () => { const d = put(`${l}-${n}-${c}`, page(l)); await run(d, '--site', 'shop', '--size', size, '--color-scheme', c, '--capture', 'a.bmp'); await webp(join(d, 'a.bmp'), `${l}-${n}-${c}`) })),
  async () => { const d = put(l + '-steps', page(l, { bug: true })); writeFileSync(join(d, 's.test.flet'), steps(l, 's', [0, 1, 2, 3])); await tried(d, SIZES.laptop, 's.test.flet'); for (const i of [0, 1, 2, 3]) await webp(join(d, `s${i}.bmp`), `${l}-step-${i}`); await webp(join(d, 's1.bmp'), l + '-guide-1', false, '920:0'); await webp(join(d, 's2.bmp'), l + '-guide-2', false, '0:100') },
  async () => { const d = put(l + '-done', page(l)); writeFileSync(join(d, 'g.test.flet'), steps(l, 'g', [4])); await tried(d, SIZES.laptop, 'g.test.flet'); await webp(join(d, 'g4.bmp'), l + '-guide-3', false, '920:466') },
  async () => { const w = WORDS[l], d = put(l + '-form', page(l)), q = JSON.stringify, shot = n => `  page.screenshot({ path: "m${n}.bmp" });`; writeFileSync(join(d, 'm.test.flet'), ['test("mail") {', `  page.getByRole("button", { name: ${q(w.add)} }).first().click();`, `  page.getByRole("button", { name: ${q(w.order)} }).click();`, shot(0), `  page.getByLabel(${q(w.mail)}).fill("lily@pond");`, shot(1), `  page.getByRole("button", { name: ${q(w.send)} }).click();`, `  expect(page.locator("#wrong")).toHaveText(${q(w.wrong)});`, shot(2), '}'].join('\n')); const r = await tried(d, SIZES.phone, 'm.test.flet'); if (r.code) throw Error(r.out.slice(-900)); for (const i of [0, 1, 2]) await webp(join(d, `m${i}.bmp`), `${l}-form-${i}`) },
  ...[0, 1, 2, 3].map(i => async () => { const d = put(`${l}-poster-${i}`, poster(l, i)); await run(d, '--site', 'shop', '--size', '400x560', '--capture', 'a.bmp'); await webp(join(d, 'a.bmp'), `${l}-poster-${i}`) }),
]).concat(LANGS.map(l => async () => { const d = put(l + '-lang', page(l)); writeFileSync(join(d, 'l.test.flet'), steps(l, 'l', [4])); await tried(d, SIZES.phone, 'l.test.flet'); await webp(join(d, 'l4.bmp'), `lang-${l}`) })))
// what changed: a price that was typed the wrong way round, a colour that is a little off, a margin that moved everything below it
if (on('changes')) for (const l of SITE) {
  const kinds = { price: { prices: [14, 21, 9, 18] }, colour: { more: '.shop .order{background:#F083AE}' }, space: { more: '.shop .pic{height:78px}' } }, shot = async (n, o) => { const d = put(`${l}-${n}`, page(l, o)); await run(d, '--site', 'shop', '--size', SIZES.laptop, '--color-scheme', 'light', '--capture', 'a.bmp'); return join(d, 'a.bmp') }, before = await shot('before', {})
  await webp(before, l + '-before', true); R[l] = { ...R[l], changed: {} }
  for (const [n, o] of Object.entries(kinds)) { const after = await shot(n, o), r = await run(WORK, '--diff', before, after); await webp(after, `${l}-${n}`, true); const same = +/identical ([\d.]+) %/.exec(r.out)[1]; R[l].changed[n] = +(100 - same).toFixed(2) } console.log(l, R[l].changed)
}
R.when = new Date().toISOString().slice(0, 10); writeFileSync(file, `// Written by make/make.mjs: LilyFrame's own answers, in milliseconds and in hundredths of the picture.\nexport const RESULTS = ${JSON.stringify(R, null, 1)}\n`)
