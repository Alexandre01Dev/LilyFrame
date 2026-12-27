// What the page about AI says an assistant is told, asked of LilyFrame itself: node site/design/ai/check/check.mjs   (after zsh site/ai/build.sh)
// The example is opened off screen by FrogLight, with its inspector; scripts/inspector-mcp.py asks, as an assistant does. The answers go to answers.json,
// and each value written in see.fletx and point.fletx is compared with them. The programs are those Unbound installed on this Mac.
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
const here = new URL('.', import.meta.url).pathname, kit = join(homedir(), '.local/share/unbound-web/runtime'), nap = ms => new Promise(r => setTimeout(r, ms))

/** Opens the example and asks: [tool, arguments] one after the other */
async function ask(page, size, calls) {
  const cache = mkdtempSync(join(tmpdir(), 'lily-ai-')), info = join(cache, 'inspector/agent.json')
  const app = spawn(join(kit, 'froglight'), ['--site', join(here, '../../built/ai-page'), '--page', page, '--size', size, '--inspect-port', '0', '--capture', join(cache, 'shot.bmp'), '--frames', '9000'], { env: { ...process.env, LILYFRAME_CACHE: cache, FROG_JSBRIDGE: join(kit, 'v8/lilyframe_jsbridge.dylib') }, stdio: 'ignore' })
  for (let i = 0; i < 100 && !existsSync(info); i++) await nap(100); await nap(1200)
  const mcp = spawn('python3', [join(here, '../../../../scripts/inspector-mcp.py'), '--info', info], { stdio: ['pipe', 'pipe', 'ignore'] }), wait = {}; let kept = '', n = 0
  mcp.stdout.on('data', d => { kept += d; const l = kept.split('\n'); kept = l.pop(); for (const x of l) { const m = JSON.parse(x); wait[m.id]?.(m.result) } })
  const say = (method, params) => new Promise(r => { wait[++n] = r; mcp.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n') })
  await say('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'check', version: '1' } })
  const out = []; for (const [name, args] of calls) { const t = (await say('tools/call', { name, arguments: args })).content.map(c => c.text).join(''); try { out.push(JSON.parse(t)) } catch { out.push(t) } }
  mcp.kill(); app.kill(); return out
}
const css = (o, k) => o.computed?.[k]?.value, seen = id => ({ selector: `main [data-seen=${id}]` }) // (the inspector also looks inside <template>)
const short = o => ({ element: o.label?.split('.')[0], rect: o.box?.rect, color: css(o, 'color'), background: css(o, 'background'), font: css(o, 'font'), size: css(o, 'font-size'), weight: css(o, 'font-weight'), height: css(o, 'height') })

const IDS = ['name', 'clock', 'follow-3', ...['3', '12', '7', '4'].flatMap(t => ['hour', 'town', 'state', 'track'].map(k => `${k}-${t}`))]
// [what, property, value, for all of its kind]: a rule changes every platform; the late train alone is changed by its own style
const FIX = [['track-12', 'font-size', '44px', true], ['track-12', 'font-weight', '650', true], ['state-12', 'color', '#C2340A'], ['state-12', 'font-weight', '650'], ['follow-3', 'height', '52px', true], ['follow-3', 'font-size', '18px', true]]
const [wide, narrow] = await Promise.all([
  ask('index.html?lang=fr', '1240x400', IDS.map(id => ['inspect_describe', seen(id)])),
  ask('index.html?lang=fr&phone', '354x600', [...IDS.map(id => ['inspect_describe', seen(id)]), ...FIX.map(([id]) => ['inspect_describe', seen(id)]), ...FIX.map(([id, property, value, all]) => ['inspect_set_style', { ...seen(id), property, value, ...all && { where: 'rule' } }]), ...IDS.map(id => ['inspect_describe', seen(id)]), ['inspect_changes', {}], ['inspect_undo', {}], ['inspect_changes', {}]]),
])
const small = narrow.slice(0, IDS.length), phone = narrow.slice(IDS.length), n = FIX.length, before = phone.slice(0, n).map(short), then = phone.slice(2 * n, 2 * n + IDS.length), [changes, , left] = phone.slice(2 * n + IDS.length)
const answers = { taken: new Date().toISOString().slice(0, 10), wide: Object.fromEntries(IDS.map((id, i) => [id, short(wide[i])])), small: Object.fromEntries(IDS.map((id, i) => [id, short(small[i])])), phone: FIX.map(([id, property, value], i) => ({ id, property, value, before: before[i] })), then: Object.fromEntries(IDS.map((id, i) => [id, short(then[i])])), changes: changes.changes.map(c => c.replace(/( in |span|button|b)?\.lf-[\w.-]+$/, (m, w) => w && w !== ' in ' ? w : '')), afterUndo: left.changes.length }
writeFileSync(join(here, 'answers.json'), JSON.stringify(answers, null, 1) + '\n')

// ---- what the page says
const src = f => readFileSync(join(here, '../froglet', f), 'utf8'), bad = [], same = (what, a, b) => { if (String(a).toLowerCase() !== String(b).toLowerCase()) bad.push(`${what}: the page says ${a}, LilyFrame ${b}`) }
const looks = [...src('see.fletx').matchAll(/Look\(ink: (.+?), ground: "(.*?)", face: (.+)\);/g)], pick = (e, next) => { const m = e.match(/if \(next\) "(.+?)" else "(.+?)"/); return m ? m[next ? 1 : 2] : e.match(/"(.+?)"/)[1] }
const row = (id, kind) => looks[(kind === 'small' ? 6 : 0) + (id === 'name' ? 0 : id === 'clock' ? 1 : id.startsWith('follow') ? 2 : id.startsWith('track') ? 3 : id.startsWith('state') ? 4 : 5)]
if (looks.length !== 12) bad.push(`${looks.length} looks in see.fletx, 12 expected`)
for (const kind of ['wide', 'small']) for (const id of IDS) {
  const o = answers[kind][id], [, ink, ground, face] = row(id, kind), next = id.endsWith('-3'), [, weight, size] = pick(face, next).match(/Inter (\d+), (\d+px)/), font = (o.font ?? '').match(/^(\d+) (\d+px)/)
  same(kind + ' ' + id + ' colour', pick(ink, next), o.color ?? '(inherited)'); if (ground) same(kind + ' ' + id + ' ground', ground, o.background)
  same(kind + ' ' + id + ' size', size, o.size ?? font?.[2] ?? '(inherited)'); same(kind + ' ' + id + ' weight', weight, o.weight ?? font?.[1] ?? '(inherited)')
}
const said = [...src('point.fletx').matchAll(/at: "([\w-]+)".*?set: \[(.+?)\]\)/g)].flatMap(([, id, l]) => [...l.matchAll(/\["(.+?)", "(.+?)", "(.+?)"\]/g)].map(m => [id, ...m.slice(1)]))
const read = (o, p) => ({ 'font-size': o.size, 'font-weight': o.weight ?? (o.font ?? '').match(/^(\d+)/)?.[1], color: o.color, height: o.height })[p]
answers.phone.forEach((a, i) => { same(`${a.id} ${a.property} before`, said[i]?.[2], read(a.before, a.property) ?? '(inherited)'); same(`${a.id} ${a.property} after`, said[i]?.[3], a.value) })
// what the six changes did to every element, and to no other: as the page shows it (its height, still moving, is in the list of changes)
for (const id of IDS) for (const k of ['color', 'size', 'weight']) {
  const by = FIX.filter(([at, p, , all]) => p === { color: 'color', size: 'font-size', weight: 'font-weight' }[k] && (at === id || (all && at.split('-')[0] === id.split('-')[0]))).at(-1)
  same(`then ${id} ${k}`, by ? by[2] : answers.small[id][k], answers.then[id][k])
}
for (const [i, [, p, v, all]] of FIX.entries()) same(`change ${i}`, all ? `Set ${p}: ${v}` : 'Edited the style attribute on span', answers.changes[i])
same('changes', 6, answers.changes.length); same('after one undo', 5, answers.afterUndo)
console.log(bad.length ? bad.join('\n') : `the same: ${IDS.length} elements in two widths, ${FIX.length} corrections, one undo`); process.exitCode = bad.length ? 1 : 0
