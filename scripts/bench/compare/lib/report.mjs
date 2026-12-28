// The results, as a table for the terminal and as one page of HTML that needs nothing else.
import { summary, images, median } from './stats.mjs'
import { LABELS } from './engines.mjs'

/** What the page's stopwatch said, test by test, out of everything an application printed. */
export function heard(printed) {
  const seen = new Set(), parts = {}
  for (const [, n, test, k, of, data] of printed.matchAll(/BENCH (\d+) (\S+) (\d+)\/(\d+) (\S*)/g)) if (!seen.has(n)) { seen.add(n); (parts[test] ??= Array(+of).fill(null))[k - 1] = data }
  return Object.fromEntries(Object.entries(parts).filter(([, p]) => p.every(x => x !== null)).map(([t, p]) => [t, JSON.parse(p.join(''))]))
}
export const unpack = text => text ? text.split('.').map(v => parseInt(v, 36) / 10) : []
export const SCENES = { idle: 'Nothing happens (the noise of the tool itself)', scroll: 'Scrolling for 30 s', burst: 'Messages arrive while one types', restyle: 'Theme and page width change', long: 'Ten minutes of light use' }
const num = (v, d = 1) => v === null || v === undefined ? '–' : v.toLocaleString('en-US', { minimumFractionDigits: d, maximumFractionDigits: d })
const cell = (s, d = 1) => s ? `${num(s.median, d)} (${num(s.min, d)}–${num(s.max, d)})` : '–'
const span = ms => ms >= 1000 ? `${num(ms / 1000)} s` : `${num(ms, 0)} ms`

/** Every table of the results: { id, title, note, head, rows }, the engines in the order they were given. */
export function tables(r) {
  const out = [], names = Object.keys(LABELS), each = (group, row) => names.filter(n => group?.[n]?.length).map(n => [LABELS[n], ...row(group[n], n)])
  const add = (id, title, note, head, rows) => { if (rows.length) out.push({ id, title, note, head: ['Engine', ...head], rows }) }
  const col = (runs, k) => summary(runs.map(x => x[k]).filter(v => typeof v === 'number'))
  const states = [['memory', 'Memory at rest', `The whole application, ${r.wait ?? 10} s after its first image, in MB of 1,048,576 bytes: median (least–greatest).`], ['used', 'Memory after use', 'The same, 10 s after the fixed script of use.']]
  for (const [key, title, note] of states) add(key, title, note, ['Runs', 'Total', 'Graphics', 'Rest', 'Processes'], each(r[key], runs => [String(runs.length), ...['total', 'graphics', 'rest'].map(k => cell(col(runs, k))), num(median(runs.map(x => x.processes)), 0)]))
  add('disk', 'Size on disk', 'What has to be shipped, the page included, in MB of 1,000,000 bytes.', ['MB', 'Files'], names.filter(n => r.disk?.[n]).map(n => [LABELS[n], num(r.disk[n].bytes / 1e6), String(r.disk[n].files)]))
  add('start', 'Opening', 'From the moment the program is started, in ms: median (least–greatest). “Window” is seen from outside, in the system’s list of windows: it can still be empty. “Page” is the page’s own second image after it has loaded.', ['Runs', 'Window', 'Page'], each(r.start, runs => [String(runs.length), cell(col(runs, 'window'), 0), cell(col(runs, 'page'), 0)]))
  for (const [key, title, note] of [['click', 'A click until the image that shows it', 'In ms.'], ['letter', 'A letter until the image that shows it', 'In ms.']]) {
    add(key, title, note, ['Gestures', 'Median', '95th', 'Least–greatest', 'Lost'], each(r.response, runs => { const s = summary(runs.flatMap(x => x[key]?.ms ?? [])); return s ? [String(s.n), num(s.median), num(s.p95), `${num(s.min)}–${num(s.max)}`, String(runs.reduce((t, x) => t + (x[key]?.lost ?? 0), 0))] : ['0', '–', '–', '–', '–'] }))
  }
  add('lag', 'Lag: 200 messages in 2 s, a letter asked every 100 ms', 'The wait of each letter from the moment it was asked, in ms. “Longest” is each run’s longest wait: median (least–greatest).', ['Letters', 'Median', '95th', 'Longest'], each(r.response, runs => { const all = summary(runs.flatMap(x => x.lag?.waits ?? [])), worst = summary(runs.map(x => x.lag?.waits?.length ? Math.max(...x.lag.waits) : null).filter(v => v !== null)); return all ? [String(all.n), num(all.median), num(all.p95), cell(worst)] : ['0', '–', '–', '–'] }))
  const sorts = [...new Set(names.flatMap(n => (r.spikes?.[n] ?? []).flatMap(x => Object.keys(x.cold?.sorts ?? {}))))], coldRows = []
  for (const s of sorts) for (const n of names) { const runs = (r.spikes?.[n] ?? []).map(x => x.cold?.sorts?.[s]).filter(Boolean); if (runs.length) coldRows.push([LABELS[n], s, cell(summary(runs.map(x => x.cold))), cell(summary(runs.flatMap(x => x.warm))), num(Math.max(...runs.map(x => x.image))), num(Math.max(...runs.flatMap(x => x.images)))]) }
  add('cold', 'The first time, and the times after', 'Each sort of gesture just after the opening, then eleven times more. In ms: median (least–greatest), then the longest image around it.', ['Gesture', 'First', 'After', 'Longest image, first', 'Longest image, after'], coldRows)
  for (const [key, title] of Object.entries(SCENES)) {
    const rows = names.flatMap(n => { const s = scene(r, n, key); return s ? [[LABELS[n], String(s.n), num(s.median), num(s.p95), num(s.p99), num(s.p999), num(s.max), num(s.slowest1), num(s.missed, 0), num(s.over50, 0), num(s.over100, 0), span(s.frozen), s.when]] : [] })
    add(`spikes-${key}`, `Images: ${title.charAt(0).toLowerCase()}${title.slice(1)}`, `Every image’s duration, in ms, all runs together. The screen shows one every ${num(1000 / r.machine.screen.hz)} ms at its fastest.`, ['Images', 'Median', '95th', '99th', '99.9th', 'Longest', 'Slowest 1 %', 'Missed', 'Over 50', 'Over 100', 'Time frozen', 'When'], rows)
  }
  const long = names.flatMap(n => { const m = r.spikes?.[n]?.map(x => x.long?.memory).find(x => x?.length > 1); return m ? [[LABELS[n], num(m[0].total), num(m.at(-1).total), num(m.at(-1).total - m[0].total), String(m.length)]] : [] })
  add('growth', 'Memory during the ten minutes', 'The whole application, in MB of 1,048,576 bytes.', ['At the start', 'At the end', 'Change', 'Samples'], long)
  return out
}
/** One engine's images in one scenario, its runs together. */
export function scene(r, name, key) {
  const hz = r.machine.screen.hz, runs = (r.spikes?.[name] ?? []).map(x => x[key]).filter(x => x && !x.none && !x.error && (x.durations || x.counts))
  if (!runs.length) return null
  if (key === 'long') {
    const all = runs.flatMap(x => x.counts.flatMap(([v, c]) => Array(c).fill(v / 10))), s = images(all, hz), slow = runs.flatMap(x => x.slow).filter(x => x[1] > 50)
    return { ...s, frozen: slow.reduce((t, x) => t + x[1] - 1000 / hz, 0), when: moments(slow.map(([at, ms]) => ({ at, ms })), null) }
  }
  const each = runs.map(x => images(unpack(x.durations), hz, x.marks ?? [])), all = images(runs.flatMap(x => unpack(x.durations)), hz), rhythms = each.map(e => e.every).filter(Boolean)
  return { ...all, when: moments(each.flatMap(e => e.spikes), rhythms.length ? median(rhythms) : null) }
}
function moments(spikes, every) {
  if (!spikes.length) return 'none over 50 ms'
  if (every) return `regular, every ${span(every)}`
  const first = spikes.filter(s => s.first).length, said = spikes.slice(0, 4).map(s => span(s.at)).join(', ')
  return `at ${said}${spikes.length > 4 ? '…' : ''}${first ? ` (${first} at a first use)` : ''}`
}
export function conditions(r) {
  const m = r.machine, s = m.screen
  return [`${r.taken.slice(0, 16).replace('T', ' ')} UTC`, `${m.model}, ${m.chip}, ${m.cores} cores, ${m.memoryGB} GB`, m.system, `screen ${s.hz} Hz${s.varies ? `, varies down to ${s.slowest}` : ''}, scale ${s.scale}`, `on ${m.power}`, r.load ? `load ${num(r.load.min)} to ${num(r.load.max)}` : null, `page “${r.page}”, ${r.size} points, window ${r.hidden ? 'hidden' : 'shown'}`].filter(Boolean)
}
export function text(r) {
  const out = [conditions(r).join(' · '), ...Object.entries(r.engines).map(([n, e]) => `  ${LABELS[n]}: ${e.version || 'version not said'}`)]
  for (const t of tables(r)) {
    const all = [t.head, ...t.rows], wide = t.head.map((_, i) => Math.max(...all.map(x => String(x[i]).length)))
    out.push('', t.title.toUpperCase(), t.note, ...all.map((x, k) => x.map((v, i) => i === 0 ? String(v).padEnd(wide[i]) : String(v).padStart(wide[i])).join('   ') + (k ? '' : '\n' + wide.map(w => '-'.repeat(w)).join('   '))))
  }
  if (r.missing?.length) out.push('', 'NOT MEASURED', ...r.missing.map(m => `${LABELS[m.engine]}: ${m.why}. ${m.how ?? ''}`))
  if (r.notes?.length) out.push('', 'NOTES', ...r.notes.map(n => `- ${n}`))
  return out.join('\n')
}

const safe = s => String(s).replace(/[&<>"]/g, c => `&#${c.charCodeAt()};`)
const table = t => `<div class="scroll"><table><thead><tr>${t.head.map(h => `<th>${safe(h)}</th>`).join('')}</tr></thead><tbody>${t.rows.map(x => `<tr>${x.map((v, i) => i ? `<td>${safe(v)}</td>` : `<th scope="row">${safe(v)}</th>`).join('')}</tr>`).join('')}</tbody></table></div>`
function bars(rows, parts, unit) {
  const most = Math.max(...rows.map(x => x.values.reduce((s, v) => s + v, 0)))
  return `${parts.length > 1 ? `<p class="legend">${parts.map((p, i) => `<span><i class="s${i + 1}"></i>${p}</span>`).join('')}</p>` : ''}<div class="bars">${rows.map(x => { const sum = x.values.reduce((s, v) => s + v, 0); return `<div class="row"><span class="name">${safe(x.name)}</span><span class="track"><span class="bar" style="width:${(sum / most * 100).toFixed(2)}%" tabindex="0" data-tip="${safe(`${x.name}: ${x.values.map((v, i) => `${parts[i].toLowerCase()} ${num(v)}`).join(', ')} ${unit}`)}">${x.values.map((v, i) => `<i class="s${i + 1}" style="flex:${v}"></i>`).join('')}</span><b>${num(x.said ?? sum)}</b></span></div>` }).join('')}</div>`
}
/** One small curve an engine, all at one scale that starts at zero: the longest image of each slice of time. */
function curves(r, key) {
  const hz = r.machine.screen.hz, W = 620, H = 74, N = 310, list = Object.keys(LABELS).flatMap(n => {
    const runs = (r.spikes?.[n] ?? []).map(x => x[key]).filter(x => x?.durations).map(x => unpack(x.durations)); if (!runs.length) return []
    const worst = runs.reduce((a, b) => Math.max(...b) > Math.max(...a) ? b : a), total = worst.reduce((s, d) => s + d, 0), slices = Array(N).fill(0); let at = 0
    for (const d of worst) { const from = Math.min(N - 1, Math.floor(at / total * N)); at += d; const to = Math.min(N - 1, Math.floor(at / total * N)); for (let k = from; k <= to; k++) slices[k] = Math.max(slices[k], d) }
    return [{ name: LABELS[n], slices, total }]
  })
  if (!list.length) return ''
  const top = Math.max(...list.flatMap(c => c.slices), 2000 / hz) * 1.08, y = v => (H - v / top * H).toFixed(1), rule = 1000 / hz
  return `<div class="curves">${list.map(c => `<figure><figcaption>${safe(c.name)}<small>longest ${num(Math.max(...c.slices))} ms</small></figcaption><svg viewBox="0 0 ${W} ${H + 4}" preserveAspectRatio="none" data-total="${Math.round(c.total)}" data-values="${c.slices.map(v => v.toFixed(1)).join(' ')}"><path class="zero" d="M0 ${H}H${W}"/><path class="curve" d="M${c.slices.map((v, k) => `${(k * W / (N - 1)).toFixed(1)} ${y(v)}`).join('L')}"/><path class="screen" d="M0 ${y(rule)}H${W}"/></svg></figure>`).join('')}<p class="scale">Same scale everywhere, from 0 to ${num(top, 0)} ms, over ${span(list[0].total)}. Dashed: the screen, one image every ${num(rule)} ms. Each curve is the run that had the longest image.</p></div>`
}
export function html(r) {
  const all = tables(r), names = Object.keys(LABELS), weigh = key => names.filter(n => r[key]?.[n]?.length).map(n => ({ name: LABELS[n], values: ['rest', 'graphics'].map(k => median(r[key][n].map(x => x[k]))), said: median(r[key][n].map(x => x.total)) }))
  const picture = { memory: () => bars(weigh('memory'), ['Rest', 'Graphics'], 'MB'), used: () => bars(weigh('used'), ['Rest', 'Graphics'], 'MB'), disk: () => bars(names.filter(n => r.disk?.[n]).map(n => ({ name: LABELS[n], values: [r.disk[n].bytes / 1e6] })), ['Size'], 'MB') }
  const section = t => `<section id="${t.id}"><h2>${safe(t.title)}</h2><p>${safe(t.note)}</p>${picture[t.id]?.() ?? (t.id.startsWith('spikes-') ? curves(r, t.id.slice(7)) : '')}${table(t)}</section>`
  return `<!DOCTYPE html>
<html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width"><title>LilyFrame bench, ${r.taken.slice(0, 10)}</title>
<style>:root{color-scheme:light dark;--page:#fff;--ink:#191919;--soft:#666;--line:#e3e3e3;--s1:#257de0;--s2:#f47230}@media(prefers-color-scheme:dark){:root{--page:#191919;--ink:#efefef;--soft:#9c9c9c;--line:#3a3a3a;--s1:#338ced;--s2:#e76624}}
*{box-sizing:border-box}body{margin:0 auto;max-width:940px;padding:44px 24px 80px;background:var(--page);color:var(--ink);font:16px/1.55 system-ui,sans-serif}h1{margin:0;font-size:30px;line-height:1.2;font-weight:600}h2{margin:0 0 4px;font-size:20px;line-height:1.3;font-weight:600}p{margin:0;max-width:70ch}section{margin-top:52px}section>p,.facts,.scale{color:var(--soft);font-size:15px}.facts{margin:14px 0 0;padding:0;list-style:none}
.scroll{overflow-x:auto;margin-top:18px}table{border-collapse:collapse;min-width:100%;font-size:14px;font-variant-numeric:tabular-nums}th,td{padding:8px 0 8px 20px;border-bottom:1px solid var(--line);text-align:right;white-space:nowrap;font-weight:400}th:first-child{padding-left:0;text-align:left}thead th{color:var(--soft);font-size:13px}[id^=spikes] :is(th,td){padding-left:13px;font-size:13px}[id^=spikes] th:first-child{padding-left:0}[id^=spikes] :is(th,td):last-child{min-width:150px;white-space:normal}
.legend{display:flex;gap:18px;margin-top:16px;font-size:14px}.legend i{display:inline-block;width:11px;height:11px;margin-right:7px;border-radius:3px}.s1{background:var(--s1)}.s2{background:var(--s2)}.bars{margin-top:14px}.row{display:grid;grid-template-columns:200px minmax(0,1fr);align-items:center;min-height:34px}.name{font-size:14.5px}.track{display:flex;align-items:center;gap:9px;padding-right:62px}.bar{display:flex;gap:2px;height:16px}.bar i{display:block;min-width:1px}.bar i:last-child{border-radius:0 4px 4px 0}.track b{font-size:14px;font-weight:600;font-variant-numeric:tabular-nums}
.curves{margin-top:16px}figure{display:grid;grid-template-columns:200px minmax(0,1fr);align-items:center;margin:0;padding:7px 0}figcaption{font-size:14.5px}figcaption small{display:block;color:var(--soft);font-size:13px}figure svg{width:100%;height:78px;overflow:visible}path{fill:none;vector-effect:non-scaling-stroke}.zero{stroke:var(--line)}.curve{stroke:var(--s1);stroke-width:1.5}.screen{stroke:var(--soft);stroke-width:1.5;stroke-dasharray:6 4}
#tip{position:fixed;z-index:2;display:none;max-width:320px;padding:6px 10px;border-radius:7px;background:var(--ink);color:var(--page);font-size:13px;line-height:1.4;pointer-events:none}:focus-visible{outline:2px solid var(--s1);outline-offset:3px}ul.plain{margin:10px 0 0;padding-left:20px;font-size:15px}@media(max-width:620px){.row,figure{grid-template-columns:1fr;padding:6px 0}}</style></head>
<body><h1>LilyFrame bench</h1><ul class="facts">${conditions(r).map(c => `<li>${safe(c)}</li>`).join('')}</ul>
<ul class="plain">${Object.entries(r.engines).map(([n, e]) => `<li>${safe(LABELS[n])}: ${safe(e.version || 'version not said')}</li>`).join('')}</ul>
${all.map(section).join('\n')}
${r.missing?.length ? `<section><h2>Not measured</h2><ul class="plain">${r.missing.map(m => `<li><b>${safe(LABELS[m.engine])}</b>: ${safe(m.why)}. ${safe(m.how ?? '')}</li>`).join('')}</ul></section>` : ''}
${r.notes?.length ? `<section><h2>Notes</h2><ul class="plain">${r.notes.map(n => `<li>${safe(n)}</li>`).join('')}</ul></section>` : ''}
<div id="tip" role="status"></div><script>
const tip=document.getElementById('tip'),show=(t,x,y)=>{tip.textContent=t;tip.style.display='block';tip.style.left=Math.min(x+14,innerWidth-tip.offsetWidth-8)+'px';tip.style.top=Math.max(8,y-tip.offsetHeight-12)+'px'},hide=()=>{tip.style.display='none'}
for(const b of document.querySelectorAll('[data-tip]')){b.onpointermove=e=>show(b.dataset.tip,e.clientX,e.clientY);b.onpointerleave=b.onblur=hide;b.onfocus=()=>{const r=b.getBoundingClientRect();show(b.dataset.tip,r.left,r.top)}}
for(const s of document.querySelectorAll('svg[data-values]')){const v=s.dataset.values.split(' ');s.onpointermove=e=>{const r=s.getBoundingClientRect(),k=Math.max(0,Math.min(v.length-1,Math.floor((e.clientX-r.left)/r.width*v.length)));show(v[k]+' ms, at '+(k/v.length*s.dataset.total/1000).toFixed(1)+' s',e.clientX,e.clientY)};s.onpointerleave=hide}
</script></body></html>
`
}
