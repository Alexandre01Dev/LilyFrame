// The applications that were tried: an editor one takes through four steps, what each kind of app needs, what is missing, then a scene of
// OBS with its figures side by side. Nothing moves by itself.
import { strings } from './words.js'

const FILES = ['garden', '  src', '    lily.ts', '    pond.ts', '    table.ts', '  package.json', '  README.md']
const CODE = [
  "k:import| { pond } |k:from| |s:'./pond'", '',
  'c:// One water lily for each guest.', 'k:export function| |f:lily|(petals: |t:number|) {', '  |k:const| leaf = pond.|f:leaf|()',
  "+  leaf.|f:open|(petals, |s:'pink'|)", '  |k:return| leaf', '}', '',
  "k:const| guests = [|s:'Lily'|, |s:'Mint'|, |s:'Moss'|]", '',
  'k:export const| table = guests.|f:map|(', '  (name, i) |k:=>| ({ name, seat: |f:lily|(|n:8| + i) })', ')',
]
const ink = l => l.split('|').map(p => /^[kfstcn]:/.test(p) ? `<i class="${p[0]}">${p.slice(2)}</i>` : p).join('')
const ICONS = ['M5 3h9l5 5v13H5zM14 3v5h5', 'M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.300 15.300 21 21', 'M7 5v14M7 12c0-3 10-1 10-6', 'M4 4h7v7H4zM4 13h7v7H4zM13 13h7v7h-7zM14 3h7v7h-7z']
const sum = (v, lang) => v.toLocaleString(lang)

export function cases(root, { lang = 'en' } = {}) {
  const t = strings[lang] ?? strings.en, c = t.code, o = t.stream
  const most = Math.max(...o.rows.filter(r => r[3]).flatMap(r => [r[1], r[2]]))
  const side = (v, unit, i) => unit
    ? `<td class="s${i}"><i class="bar" style="--long:${v / most}"></i><b>${sum(v, lang)} ${unit}</b></td>`
    : `<td class="s${i}"><span class="many">${'<i></i>'.repeat(v)}</span><b>${v}</b></td>`
  root.classList.add('cases')
  root.innerHTML = `<h2>${t.title}</h2>
  <div class="case">
    <div class="editor" data-step="0" role="img" aria-label="${c.picture}"><div class="head"><i></i><i></i><i></i><span>garden</span></div>
      <div class="icons">${ICONS.map((d, i) => `<svg viewBox="0 0 24 24"${i ? '' : ' class="on"'}><path d="${d}"/></svg>`).join('')}</div>
      <div class="files">${FILES.map(f => `<p${f.trim() === 'lily.ts' ? ' class="on"' : ''}>${f.replace(/^ +/, s => '&nbsp;'.repeat(s.length))}</p>`).join('')}</div>
      <div class="page"><div class="tabs"><span class="on">lily.ts<em></em></span><span>pond.ts</span></div>
        <div class="code">${CODE.map(l => l[0] === '+' ? `<p class="added"><span>${ink(l.slice(1))}</span></p>` : `<p>${ink(l)}</p>`).join('')}</div>
        <div class="shell"><span>Terminal</span><p><b>garden %</b> echo ${c.hello}</p><p>${c.hello}</p><p><b>garden %</b> <u></u></p></div></div>
      <div class="foot"><span>main</span><span>TypeScript</span><span>UTF-8</span></div></div>
    <div class="about"><h3>${c.name}</h3><p>${c.say}</p><div class="steps" role="group" aria-label="${c.name}">${c.steps.map((s, i) => `<button type="button" aria-pressed="${!i}">${s}</button>`).join('')}</div><p class="done" role="status">${c.done[0]}</p><p class="small">${c.note}</p></div>
  </div>
  <div class="terms"><div><h3>${t.asks.title}</h3><dl>${t.asks.rows.map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join('')}</dl></div>
    <div id="limits" tabindex="-1"><h3>${t.limits.title}</h3><ul>${t.limits.rows.map(r => `<li>${r}</li>`).join('')}</ul></div></div>
  <div class="case turned">
    <div class="about"><h3>${o.name}</h3><p>${o.say}</p><p class="small">${o.note}</p></div>
    <table><thead><tr><td></td>${o.sides.map((s, i) => `<th scope="col" class="s${i}">${s}</th>`).join('')}</tr></thead><tbody>${o.rows.map(([name, a, b, unit]) => `<tr><th scope="row">${name}</th>${side(a, unit, 0)}${side(b, unit, 1)}</tr>`).join('')}</tbody></table>
  </div>`
  const editor = root.querySelector('.editor'), steps = [...root.querySelectorAll('.steps button')], done = root.querySelector('.done')
  steps.forEach((b, i) => b.addEventListener('click', () => { editor.dataset.step = i; steps.forEach((s, k) => s.setAttribute('aria-pressed', String(k === i))); done.textContent = c.done[i] }))
  return {}
}
