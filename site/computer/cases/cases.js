// The applications that were tried: an editor one takes through four steps, a scene of OBS with its figures side by side, then what each
// family asks and what is missing. Nothing moves by itself.
import { strings } from './words.js'

const FILES = ['src', '  lily.ts', '  pond.ts', 'package.json', 'README.md']
const CODE = [
  [['k', 'import'], ['', ' { pond } '], ['k', 'from'], ['s', " './pond'"]],
  [],
  [['k', 'export function'], ['f', ' lily'], ['', '(petals'], ['k', ': number'], ['', ') {']],
  [['', '  '], ['k', 'const'], ['', ' leaf = pond.'], ['f', 'leaf'], ['', '()']],
]
const ADDED = [['', '  leaf.'], ['f', 'open'], ['', '(petals, '], ['s', "'pink'"], ['', ')']], END = [['', '}']]
const ink = l => l.map(([c, s]) => c ? `<i class="${c}">${s}</i>` : s).join('')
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
    <div class="editor" data-step="0" role="img" aria-label="${c.picture}"><div class="head"><i></i><i></i><i></i><span>lily.ts<em></em></span></div>
      <div class="files">${FILES.map((f, i) => `<p${i === 1 ? ' class="on"' : ''}>${f.replace(/^ +/, s => '&nbsp;'.repeat(s.length))}</p>`).join('')}</div>
      <div class="code">${CODE.map(l => `<p>${ink(l)}</p>`).join('')}<p class="added"><span>${ink(ADDED)}</span></p><p>${ink(END)}</p></div>
      <div class="shell"><p><b>$</b> npm test</p><p class="answer">4 passed</p></div></div>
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
