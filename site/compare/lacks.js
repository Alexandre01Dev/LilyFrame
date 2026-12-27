// Where we lose: a washing line. Each sheet of paper says one thing that is lost with us; the last one follows the opponent.
import { CHAT, NAMES, VSCODE, known, megabytes } from './data.js'
const WORDS = {
  en: {
    title: 'Where we lose', lead: 'What LilyFrame does less well, or not yet. Worth knowing before you pick it.', unbound: 'with Unbound', electron: 'with Electron',
    memory: ['The VS\u00a0Code editor takes more memory with Unbound', 'Mac, night of 29 to 30\u00a0November\u00a02026, Unbound with an ordinary Node.'],
    click: (a, b) => [`A click in VS\u00a0Code: ${a}\u00a0ms with Unbound, ${b}\u00a0with Electron`, 'Windows, 9 and 10\u00a0December\u00a02026, measured with two different tools.'],
    reader: ['No screen reader receives the interface yet', 'These tools read the screen aloud to blind people. Here, they have nothing to read.'],
    pages: ['Pages are not isolated by the system', 'The Content-Security-Policy, which limits what a page may load, is not applied either.'],
    version: ['No installer', 'Version\u00a00.1.0, experimental.'],
    rival: { electron: ['Some Electron features are accepted but do nothing', 'Notification area, notifications, global shortcuts, automatic updates.'], tauri: ['A Tauri app has to be compiled again', 'Only one example has worked.'], cef: ['Being measured', 'No CEF app has been compared yet.'], one: ['Replacing CEF is still done by hand', 'On Windows, tried with very few programs.'], small: (name, n) => `${name} is ${n} times smaller on disk`, both: (theirs, ours) => `The small chat: ${theirs} against ${ours}. A Tauri app must also be compiled again: only one example has worked.` },
    soon: 'On the disk: being measured.', disk: (name, theirs, ours) => `On the disk, the small chat: ${theirs} with ${name}, ${ours} with us.`,
  },
  fr: {
    title: 'Là où nous perdons', lead: 'Ce que LilyFrame fait moins bien, ou pas encore. À savoir avant de le choisir.', unbound: 'avec Unbound', electron: 'avec Electron',
    memory: ['L’éditeur VS\u00a0Code prend plus de mémoire avec Unbound', 'Mac, nuit du 29 au 30\u00a0novembre\u00a02026, Unbound avec un Node ordinaire.'],
    click: (a, b) => [`Un clic dans VS\u00a0Code\u00a0: ${a}\u00a0ms avec Unbound, ${b}\u00a0avec Electron`, 'Windows, 9 et 10\u00a0décembre\u00a02026, mesuré avec deux outils différents.'],
    reader: ['Aucun lecteur d’écran ne reçoit encore l’interface', 'Ces outils lisent l’écran à voix haute aux personnes aveugles. Ici, ils n’ont rien à lire.'],
    pages: ['Les pages ne sont pas isolées par le système', 'La Content-Security-Policy, qui limite ce qu’une page peut charger, n’est pas appliquée non plus.'],
    version: ['Pas d’installeur', 'Version\u00a00.1.0, expérimentale.'],
    rival: { electron: ['Des fonctions d’Electron sont acceptées mais ne font rien', 'Zone de notification, notifications, raccourcis globaux, mise à jour automatique.'], tauri: ['Une app Tauri doit être recompilée', 'Un seul exemple a fonctionné.'], cef: ['Mesure en cours', 'Aucune app CEF n’a encore été comparée.'], one: ['Remplacer CEF se fait encore à la main', 'Sous Windows, essayé avec très peu de programmes.'], small: (name, n) => `${name} est ${n} fois plus petit sur le disque`, both: (theirs, ours) => `Le petit chat\u00a0: ${theirs} contre ${ours}. Et une app Tauri doit être recompilée\u00a0: un seul exemple a fonctionné.` },
    soon: 'Sur le disque\u00a0: mesure en cours.', disk: (name, theirs, ours) => `Sur le disque, le petit chat\u00a0: ${theirs} avec ${name}, ${ours} avec nous.`,
  },
}
// colour of the pegs, how many, how crooked the sheet hangs (degrees), whether its corner curls
const SHEETS = [['memory', 'coral', 2, -.5, true], ['click', 'sun', 2, .7, true], ['reader', 'blue', 2, -.6, false], ['pages', 'blue', 2, .8, false], ['version', 'coral', 1, 2.6, false], ['rival', 'sun', 2, -.7, true]]
const PEG = '<svg viewBox="0 0 18 42" aria-hidden="true"><path d="M.8 2.600Q.6.8 2.400.8H4.600Q5.900.8 6.200 2.200L8.700 15V40Q8.700 41.200 7.500 41.200H5Q3.800 41.200 3.700 40L3.200 17Z"/><path d="M17.200 2.600Q17.400.8 15.600.8H13.400Q12.100.8 11.800 2.200L9.300 15V40Q9.300 41.200 10.500 41.200H13Q14.200 41.200 14.300 40L14.800 17Z"/><path d="M3 16.500H15"/></svg>'
const text = ([title, line], more = '') => `<h3>${title}</h3>${more}<p>${line}</p>`

export function lacks(root, { lang, calm }) {
const t = WORDS[lang], { memory, click } = VSCODE, most = Math.max(memory.unbound, memory.electron); let against, said
const bars = ['unbound', 'electron'].map(k => `<p class="lacks-bar ${k}"><span>${t[k]}</span> <b>${megabytes(memory[k], lang, true).replace('\u202f', '\u00a0')}</b><i style="width:${(memory[k] / most * 100).toFixed(1)}%"></i></p>`).join('')
const fill = { memory: text(t.memory, bars), click: text(t.click(click.unbound, click.electron)), reader: text(t.reader), pages: text(t.pages), version: text(t.version), rival: '' }
root.innerHTML = `<h2>${t.title}</h2><p class="lead">${t.lead}</p><div class="lacks-line"><ul role="list">${SHEETS.map(([k, colour, n]) => `<li class="lacks-${k}"><div class="lacks-sheet"><svg aria-hidden="true"><path/><path/></svg><div>${fill[k]}</div></div>${`<span class="lacks-peg ${colour}">${PEG}</span>`.repeat(n)}</li>`).join('')}</ul></div>`
const list = root.querySelector('.lacks-line'), narrow = matchMedia('(max-width:860px)')
const sheets = [...list.querySelectorAll('li')].map((li, i) => ({ li, paper: li.firstChild, words: li.firstChild.lastChild, edge: li.querySelectorAll('.lacks-sheet path'), pegs: [...li.querySelectorAll('.lacks-peg')], lean: SHEETS[i][3], curls: SHEETS[i][4] })), last = sheets.at(-1), ropes = []

/** The opponent's sheet. Its weight on the disk is there while it is being measured, then only if it is smaller than ours. */
const rival = ({ ours, rival: name }) => {
  const a = CHAT[ours].disk, b = CHAT[name].disk, disk = known(a) && known(b) && b < a ? t.disk(NAMES[name], megabytes(b, lang), megabytes(a, lang)) : ''
  if (name === 'electron') return text(t.rival.electron)
  // their best figure comes first
  if (name === 'tauri' && disk) return text([t.rival.small('Tauri', Math.round(a / b)), t.rival.both(megabytes(b, lang), megabytes(a, lang))])
  if (name === 'tauri') return text(t.rival.tauri) + (disk || !known(b) ? `<p>${disk || t.soon}</p>` : '')
  return Object.values(CHAT.cef).some(known) ? text(t.rival.one) : text(t.rival.cef)
}

/** A sheet, never quite straight; the foot of some curls and shows its back. */
const cut = ({ paper, edge, curls }) => {
  const w = paper.offsetWidth, h = paper.offsetHeight, c = Math.min(32, w * .12), at = (...p) => p.map((v, i) => (i % 2 ? h - v : w - v).toFixed(1)).join(' '), turn = `Q${at(c * .45, c * .42)} ${at(c, 1)}`
  edge[0].setAttribute('d', `M0 0H${w}Q${at(2.5, h * .5)} ${curls ? at(0, c * .7) + turn : at(.5, 3)}Q${at(w * .55, -2)} 0 ${h}Q2.5 ${h * .55} 0 0Z`)
  edge[1].setAttribute('d', curls ? `M${at(0, c * .7)}${turn}Q${at(c * .82, c * .55)} ${at(c * .74, c * .86)}Q${at(c * .4, c * .68)} ${at(0, c * .7)}Z` : '')
}
/** The sheets that start at the same height share a rope; its slope tilts them, and the pegs hold where it passes. */
const draw = () => {
  if (!list.clientWidth) return
  const rows = [...new Set(sheets.map(s => s.paper.offsetTop))].sort((a, b) => a - b), small = narrow.matches, from = small ? -list.offsetLeft : 18, W = small ? root.clientWidth : list.clientWidth - 36, sag = small ? 9 : 19
  while (ropes.length < rows.length) { const e = document.createElement('div'); e.innerHTML = '<svg class="rope lacks-rope" aria-hidden="true"><path/><path/><path/></svg>'; ropes.push(e.firstChild) }
  list.querySelectorAll('.lacks-rope').forEach(e => e.remove())
  rows.forEach((y0, n) => {
    const at = x => { const s = (x - from) / W; return s < 0 || s > 1 ? y0 : y0 + sag * 4 * s * (1 - s) }, end = from + W, z = (rows.length - n) * 3
    let d = `M${from - 14} ${y0}`; for (let i = 0; i <= 40; i++) { const x = from + W * i / 40; d += `L${x.toFixed(1)} ${at(x).toFixed(1)}` } d += `L${end + 14} ${y0}`
    if (!small) for (const p of [from - 17, end + 1]) for (const o of [-8, 8]) d += `M${p} ${y0 + o - 2}L${p + 16} ${y0 + o + 2}`
    let s = ''; for (let x = from - 11; x < end + 12; x += 6.5) s += `M${(x - 2.2).toFixed(1)} ${(at(x) + 2.9).toFixed(1)}l4.4 -5.8`
    ropes[n].querySelectorAll('path').forEach((l, i) => l.setAttribute('d', i === 2 ? s : d)); ropes[n].style.zIndex = z + 1; list.append(ropes[n])
    for (const { li, paper, pegs, lean } of sheets.filter(s => s.paper.offsetTop === y0)) {
      const w = paper.offsetWidth, x = paper.offsetLeft + w / 2, slope = X => Math.atan((at(X + 9) - at(X - 9)) / 18) * 180 / Math.PI
      li.style.setProperty('--z', z); paper.style.setProperty('--y', (at(x) - y0).toFixed(1) + 'px'); paper.style.setProperty('--lean', Math.max(-3, Math.min(3, slope(x) + lean)).toFixed(2) + 'deg')
      pegs.forEach((p, i) => { const X = pegs.length === 1 ? x : x + (i ? 1 : -1) * (w / 2 - 27); p.style.setProperty('--x', X.toFixed(1) + 'px'); p.style.setProperty('--y', at(X).toFixed(1) + 'px'); p.style.setProperty('--lean', slope(X).toFixed(2) + 'deg') })
    }
  })
  sheets.forEach(cut)
}
const move = (paper, how) => { if (calm) return; paper.classList.remove('sways', 'lands'); void paper.offsetWidth; paper.classList.add(how) }
const sizes = new ResizeObserver(draw); sizes.observe(list); sheets.forEach(s => sizes.observe(s.paper))
// two sheets sway once, the first time the line is in sight
new IntersectionObserver((l, o) => { if (l.some(e => e.isIntersecting)) { o.disconnect(); move(sheets[0].paper, 'sways'); move(sheets[4].paper, 'sways') } }, { threshold: narrow.matches ? .1 : .5 }).observe(list)
return next => {
  const now = rival(next); if (now === said) return
  last.words.innerHTML = now; draw(); if (against && against !== next.rival) move(last.paper, 'lands'); said = now; against = next.rival
}
}
