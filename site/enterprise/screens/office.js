// The invisible browser in a company: somebody plans the week of a workshop, and behind the laptop the windows nobody looks at read four suppliers,
// then four portals. The scene is that of the page "Invisible browser" (invisible/desk.js); the sites and the figures are invented.
import { desk } from '../../invisible/desk.js'
import { board } from '../../invisible/plan.js'
const { min, sin, PI } = Math
const WORDS = {
  en: { plug: 'Your AI', soon: 'Soon', laptop: 'A laptop: the week of a workshop', name: 'Workshop', week: 'This week', days: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri'], rows: ['Lathe', 'Milling', 'Welding', 'Paint', 'Assembly'], jobs: ['Shaft', 'Flange', 'Frame', 'Tank', 'Cover', 'Pump unit', 'Bracket'] },
  fr: { plug: 'Votre IA', soon: 'Bientôt', laptop: 'Un ordinateur : la semaine d’un atelier', name: 'Atelier', week: 'Cette semaine', days: ['Lun', 'Mar', 'Mer', 'Jeu', 'Ven'], rows: ['Tour', 'Fraisage', 'Soudure', 'Peinture', 'Montage'], jobs: ['Arbre', 'Bride', 'Châssis', 'Cuve', 'Capot', 'Groupe', 'Équerre'] },
}
const line = (...l) => l.map(([a, b, cls = '']) => `<li class="${cls ? 'R' : ''}"><span>${a}</span><b class="${cls}">${b}</b></li>`).join(''), rows = (...l) => `<ul class="rows plain">${line(...l)}</ul>`, late = ['do', p => p.classList.add('more')]
const REQUESTS = lang => { const L = (fr, en) => lang === 'fr' ? fr : en, days = n => L(`${n} jours`, `${n} days`), ok = L('Reçu', 'Received'); return [
  { title: L('Pompe 12 bar, 40 pièces', '12 bar pump, 40 units'), end: L('Le plus rapide : <b>Hydro Nord</b>', 'The fastest: <b>Hydro North</b>'), best: 1, sites: [
    { name: L('Vanne & Cie', 'Valve & Co'), value: days(9), site: L('vanne.example', 'valve-co.example'), tint: '#C77A33', html: rows([L('Pompe 6 bar', '6 bar pump'), days(4)], [L('Pompe 12 bar', '12 bar pump'), days(9), 'T'], [L('Raccord', 'Fitting'), days(2)]), steps: [['find', '.R'], ['read', '.T', 0]] },
    { name: L('Hydro Nord', 'Hydro North'), value: days(3), site: L('hydro-nord.example', 'hydro-north.example'), tint: '#2F8FA3', html: `<p class="field"><span class="Q"></span></p><div class="later">${rows([L('Pompe 12 bar', '12 bar pump'), days(3), 'T'])}</div>`, steps: [['type', '.Q', L('pompe 12 bar', '12 bar pump')], late, ['wait', 480], ['read', '.T', 1]] },
    { name: L('Atelier Roux', 'Roux Works'), value: L('En rupture', 'Out of stock'), gone: true, site: 'roux.example', tint: '#A6709F', html: `<div class="text"><h4>${L('Pompe 12 bar', '12 bar pump')}</h4><p><span class="T">${L('En rupture', 'Out of stock')}</span></p><i class="ln" style="width:92%"></i><i class="ln" style="width:64%"></i></div>`, steps: [['find', 'h4'], ['read', '.T', 2]] },
    { name: L('Pompes Martin', 'Martin Pumps'), value: days(5), site: 'martin.example', tint: '#2E8B62', html: `<div class="text"><h4>${L('Quantité', 'Quantity')}</h4><p class="field"><span class="N"></span></p><p class="later">${L('Livré en', 'Delivered in')} <span class="T">${days(5)}</span></p></div>`, steps: [['type', '.N', '40'], late, ['wait', 480], ['read', '.T', 3]] }] },
  { title: L('Dossiers d’export', 'Export papers'), end: L('À compléter : <b>Transport</b>', 'To complete: <b>Transport</b>'), sites: [
    { name: L('Douane', 'Customs'), value: ok, site: L('douane.example', 'customs.example'), tint: '#3C7CC4', html: rows([L('Dossier 2041', 'File 2041'), ok, 'T'], [L('Dossier 2038', 'File 2038'), ok]), steps: [['find', '.R'], ['read', '.T', 0]] },
    { name: L('Assurance', 'Insurance'), value: ok, site: L('assurance.example', 'insurance.example'), tint: '#5B9B4C', html: `<p class="field"><span class="Q"></span></p><div class="later">${rows([L('Contrat 2041', 'Policy 2041'), ok, 'T'])}</div>`, steps: [['type', '.Q', '2041'], late, ['wait', 480], ['read', '.T', 1]] },
    { name: L('Transport', 'Transport'), value: L('Pièce manquante', 'Paper missing'), gone: true, site: 'transport.example', tint: '#C2577E', html: `<div class="text"><h4>${L('Envoi 2041', 'Shipment 2041')}</h4><p><span class="T">${L('Pièce manquante', 'Paper missing')}</span></p><i class="ln" style="width:88%"></i><i class="ln" style="width:52%"></i></div>`, steps: [['find', 'h4'], ['read', '.T', 2]] },
    { name: L('Qualité', 'Quality'), value: ok, site: L('qualite.example', 'quality.example'), tint: '#C08A2E', html: rows([L('Contrôle final', 'Final check'), ok, 'T'], [L('Essai à 12 bar', 'Test at 12 bar'), ok]), steps: [['find', '.R'], ['read', '.T', 3]] }] },
] }
// where each piece of work is: [row, day, how long, colour], and where the pointer takes some of them (never under the list, on the right)
const JOBS = [[0, 0, 2, 0], [0, 2.4, 1.4, 1], [1, .6, 1.8, 2], [2, 1.2, 2.2, 0], [3, 0, 1, 3], [4, 2.6, 2.2, 1], [3, 2.2, 1.6, 2]], MOVES = [[4, 4, .5], [2, 3, .2], [0, 1, .4], [4, 0, 1.1], [3, 2, .3], [2, 4, .6], [4, 3, 0], [3, 2, 1.2], [0, 0, 0], [2, 1, .6]], X = 128, DAY = 124, Y = 100, ROW = 72
/** The week of a workshop, on which somebody goes on moving the work. */
function week(w) {
  const el = document.createElement('section'); el.className = 'week'; el.setAttribute('aria-label', w.laptop)
  el.innerHTML = `<header><b>${w.name}</b><span>${w.week}</span></header><div class="grid" aria-hidden="true">${w.days.map((d, i) => `<span class="day" style="left:${X + i * DAY}px">${d}</span>`).join('')}${w.rows.map((r, i) => `<span class="row" style="top:${Y + i * ROW}px">${r}</span>`).join('')}${JOBS.map(([, , long, c], i) => `<i class="job k${c}" style="width:${long * DAY - 8}px">${w.jobs[i]}</i>`).join('')}</div>
  <svg class="theirs" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 2l15 11.500-6.800.900 4 7.300-3.200 1.700-3.900-7.300L4 21z"/></svg>`
  const hand = el.querySelector('.theirs'), jobs = [...el.querySelectorAll('.job')], spot = (r, d) => [X + d * DAY + 4, Y + r * ROW + 10], at = JOBS.map(([r, d]) => spot(r, d)), ease = k => k < .5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2
  const put = i => { jobs[i].style.transform = `translate(${at[i][0].toFixed(1)}px,${at[i][1].toFixed(1)}px)` }, show = ([x, y]) => { hand.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)` }; at.forEach((_, i) => put(i))
  let n = 0, t = 0, rest = .6, held = false, from = [300, 300]; show(from)
  return { el, ...board(el), tick(h) {
    if (rest > 0) { rest -= h; return } const [i, r, d] = MOVES[n % MOVES.length], to = held ? spot(r, d) : at[i]; t = min(1, t + h / (held ? 1.5 : 1)); const k = ease(t), start = held ? from : [from[0] - 40, from[1] - 28], x = start[0] + (to[0] - start[0]) * k, y = start[1] + (to[1] - start[1]) * k - (held ? sin(PI * k) * 8 : 0); show([x + 40, y + 28])
    if (held) { at[i] = [x, y]; put(i) } if (t < 1) return; t = 0; if (held) { held = false; n++; jobs[i].classList.remove('held'); from = [x + 40, y + 28]; rest = .8 } else { held = true; jobs[i].classList.add('held'); from = [x, y]; rest = .2 }
  } }
}
const WIDE = [[-548, 416, -40, 20, 336, 226], [-668, 176, 40, 24, 336, 226], [548, 416, -40, -20, 336, 226], [668, 176, 40, -24, 336, 226]]
export function office(_, { lang, calm }) {
  const w = WORDS[lang], el = document.createElement('div'), list = REQUESTS(lang); el.className = 'office'; el.innerHTML = '<div></div>'
  const d = desk(el.firstChild, { lang, calm, words: w, requests: list, work: week(w), wide: WIDE, at: (W, H) => ({ x: W / 2, foot: H - 34, c: min(W / 1700, (H - 40) / 535, 1) }) }); let i = 0, on = false, over = false
  const play = async () => { over = false; await d.play(i); over = true; if (calm) return; await d.time.wait(4200); i = (i + 1) % list.length; play() }
  return { things: [{ flat: true, el, at: () => ({}) }], get fine() { return over }, resume() { d.resume(); if (!on) { on = true; play() } }, pause() { d.pause() } }
}
