// A proposal, judged piece by piece on the page it changes. Prepared for this page: nothing is asked of any model.
import { paint } from '../paint.js'
const lang = document.documentElement.lang, t = {
  en: { page: 'The page of the soup', ask: 'Make the button easier to see, put the names in two columns, and write the count larger.', titles: ['The button takes the colour of the soup', 'The names stand in two columns', 'The count is larger'], keep: 'Keep', refuse: 'Refuse', view: 'What the page shows', before: 'Before', after: 'After', all: 'Keep all', nothing: 'Refuse all', note: 'Prepared example. No model is called.', none: 'Nothing is written.', piece: n => `Piece ${n}` },
  fr: { page: 'La page de la soupe', ask: 'Rends le bouton plus visible, mets les noms sur deux colonnes, et écris plus gros ce qu’il reste.', titles: ['Le bouton prend la couleur de la soupe', 'Les noms sont sur deux colonnes', 'Le compte est plus gros'], keep: 'Garder', refuse: 'Refuser', view: 'Ce que montre la page', before: 'Avant', after: 'Après', all: 'Tout garder', nothing: 'Tout refuser', note: 'Exemple préparé. Aucun modèle n’est appelé.', none: 'Rien n’est écrit.', piece: n => `Morceau ${n}` },
}[lang]
// each piece: what it touches (side, words: where its number goes), the rule that shows it on the page, the lines of the file before and after
const pieces = [
  { on: 'button', rule: 'button { background: #B3264F }', out: '           background: #1D2B53; color: #FFF8DF; font: inherit;', in: ['           background: #B3264F; color: #FFF8DF; font: inherit;'] },
  { on: 'ul', side: 'left', rule: 'ul { display: grid; grid-template-columns: 1fr 1fr; column-gap: 28px }', out: '  ul { margin: 18px 0 0; padding: 0; list-style: none; }', in: ['  ul { margin: 18px 0 0; padding: 0; list-style: none; display: grid;', '       grid-template-columns: 1fr 1fr; column-gap: 28px; }'] },
  { on: '#left', words: true, rule: '#left { font-size: 30px }', out: '  #left { margin: 16px 0; font-size: 22px; font-weight: 600; }', in: ['  #left { margin: 16px 0; font-size: 30px; font-weight: 600; }'] },
].map(p => ({ ...p, kept: true }))
const root = document.querySelector('.pieces'), radios = (name, label, values, chosen) => `<div class="choice" role="radiogroup" aria-label="${label}">${values.map(([v, word]) => `<label><input type="radio" name="${name}" value="${v}"${v === chosen ? ' checked' : ''}><span>${word}</span></label>`).join('')}</div>`
root.innerHTML = `<div class="bench"><div class="live-page"><iframe title="${t.page}" src="${root.dataset.page}"></iframe><div class="pins">${pieces.map((p, i) => `<button type="button" class="pin" data-piece="${i}">${i + 1}</button>`).join('')}</div></div>
<div class="proposal"><p class="said">${t.ask}</p><ol class="list">${pieces.map((p, i) => `<li><span class="pin">${i + 1}</span><p>${t.titles[i]}</p>${radios('piece' + i, t.titles[i], [['keep', t.keep], ['refuse', t.refuse]], 'keep')}</li>`).join('')}</ol>
<div class="whole"><button type="button" data-all="keep">${t.all}</button><button type="button" data-all="refuse">${t.nothing}</button>${radios('view', t.view, [['before', t.before], ['after', t.after]], 'after')}</div><p class="aside">${t.note}</p></div></div>
<figure class="block"><figcaption class="head"><span>soup/index.html</span></figcaption><pre class="body numbered" tabindex="0" aria-live="polite"><code></code></pre></figure>`
const frame = root.querySelector('iframe'), pins = [...root.querySelectorAll('.pins .pin')], code = root.querySelector('.body code'), after = () => root.querySelector('[name=view]:checked').value === 'after'
let style = null
const draw = () => {
  const doc = frame.contentDocument, main = doc?.querySelector('main'); if (!main) return
  if (style?.ownerDocument !== doc) { style = doc.createElement('style'); doc.head.append(style) }
  style.textContent = after() ? pieces.filter(p => p.kept).map(p => p.rule).join('\n') : ''
  // the page is laid out 700 pixels wide at least, and shown smaller if there is less room; on a phone it has the width of the phone
  const room = frame.parentElement.clientWidth, wide = room < 560 ? room : Math.max(700, room), scale = room / wide; frame.style.width = wide + 'px'
  const high = Math.max(390, Math.ceil(main.getBoundingClientRect().height) + 64); Object.assign(frame.style, { height: high + 'px', transform: scale < 1 ? `scale(${scale})` : '', marginBottom: high * (scale - 1) + 'px' })
  pieces.forEach((p, i) => { const what = doc.createRange(), of = doc.querySelector(p.on); p.words ? what.selectNodeContents(of) : what.selectNode(of); const b = what.getBoundingClientRect(), box = root.querySelectorAll('.list li')[i]; Object.assign(pins[i].style, { left: (p.side === 'left' ? b.left - 6 : b.right + (p.words ? 16 : 0)) * scale + 'px', top: b.top * scale + 'px' }); pins[i].setAttribute('aria-pressed', p.kept); pins[i].setAttribute('aria-label', `${t.piece(i + 1)}: ${t.titles[i]}`); box.classList.toggle('refused', !p.kept); box.querySelector(`[value=${p.kept ? 'keep' : 'refuse'}]`).checked = true })
  const lines = pieces.filter(p => p.kept).sort((a, b) => file.indexOf(a.out) - file.indexOf(b.out)).flatMap(p => [['-', p.out], ...p.in.map(l => ['+', l])])
  code.innerHTML = lines.length ? lines.map(([sign, l]) => `<span class="l ${sign === '+' ? 'in' : 'out'}" data-n="${sign}">${paint(l, 'css')}\n</span>`).join('') : `<span class="l">${t.none}</span>`
}
const file = await (await fetch(root.dataset.page)).text()
root.addEventListener('change', e => { const n = e.target.name.match(/^piece(\d)$/)?.[1]; if (n) pieces[n].kept = e.target.value === 'keep'; draw() })
root.addEventListener('click', e => { const { piece, all } = e.target.dataset; if (piece) pieces[piece].kept = !pieces[piece].kept; else if (all) pieces.forEach(p => p.kept = all === 'keep'); else return; draw() })
frame.addEventListener('load', draw); new ResizeObserver(draw).observe(root); draw()
