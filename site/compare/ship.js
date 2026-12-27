// What you ship: each app is a parcel on the same floor, and the face of a parcel is as large as its weight on disk.
import { CHAT, NAMES, known, megabytes } from './data.js'
const WORDS = {
  en: { title: 'What you ship', lead: 'The same small chat, packed to one scale: twice the cardboard is twice the megabytes on disk.', inside: { froglet: 'In the LilyFrame parcel', unbound: 'In the LilyFrame parcel', electron: 'In the Electron parcel', tauri: 'In the Tauri parcel', cef: 'In the CEF\u00a0127 parcel' },
    app: 'your app', engine: 'its own engine', v8: 'V8, for JavaScript', soon: 'Being measured', colon: ': ',
    why: { electron: 'Chromium is a whole browser. It leaves with every app.', cef: 'Chromium is a whole browser. It leaves with every app.', tauri: 'Tauri uses the web engine of the system. It is already on the machine, so you don’t ship it.' }, small: { soon: 'The parcel will be small.', now: 'That is why the parcel is small.' },
    note: 'The same small chat on macOS, 27\u00a0December\u00a02026: the folder you ship, on disk. One MB is a million bytes.', least: (name, size) => ` The smallest parcel is ${name}’s: ${size}.` },
  fr: { title: 'Ce que vous livrez', lead: 'Le même petit chat, emballé à la même échelle\u00a0: deux fois plus de carton, c’est deux fois plus de Mo sur le disque.', inside: { froglet: 'Dans le\u00a0colis de\u00a0LilyFrame', unbound: 'Dans le\u00a0colis de\u00a0LilyFrame', electron: 'Dans le\u00a0colis d’Electron', tauri: 'Dans le\u00a0colis de\u00a0Tauri', cef: 'Dans le\u00a0colis de\u00a0CEF\u00a0127' },
    app: 'votre app', engine: 'son propre moteur', v8: 'V8, pour le JavaScript', soon: 'Mesure en cours', colon: '\u00a0: ',
    why: { electron: 'Chromium est un navigateur entier. Il part avec chaque app.', cef: 'Chromium est un navigateur entier. Il part avec chaque app.', tauri: 'Tauri se sert du moteur web du système. Il est déjà sur la machine, vous ne le livrez pas.' }, small: { soon: 'Le colis sera petit.', now: 'C’est pour cela que le colis est petit.' },
    note: 'Le même petit chat sur macOS, le 27\u00a0décembre\u00a02026\u00a0: le dossier à livrer, sur le disque. Un Mo vaut un million d’octets.', least: (name, size) => ` Le plus petit colis est celui de ${name}\u00a0: ${size}.` },
}
const SIDES = { ours: ['froglet', 'unbound'], rival: ['electron', 'tauri', 'cef'] }, LARGEST = 400, ROOMY = 240

/** The lightest of all, said under the picture whichever two are shown, unless it is ours. */
const smallest = (t, lang) => { const [name, app] = Object.entries(CHAT).filter(([, a]) => known(a.disk)).sort(([, a], [, b]) => a.disk - b.disk)[0]; return ['electron', 'tauri', 'cef'].includes(name) ? t.least(NAMES[name], megabytes(app.disk, lang)) : '' }

export function ship(root, { lang }) {
const t = WORDS[lang], $ = s => root.querySelector(s); let chosen = {}
const inside = { froglet: [t.app, t.engine], unbound: [t.app, t.engine, t.v8], electron: [t.app, 'Chromium', 'Node'], tauri: [t.app], cef: [t.app, 'Chromium'] }
root.innerHTML = `<h2>${t.title}</h2><p class="lead">${t.lead}</p><div class="ship-sides">${Object.entries(SIDES).map(([side, names]) => `<div class="ship-side ship-${side}">
  <div class="ship-said">${names.map(n => `<div class="ship-in" data-v="${n}"><h3>${t.inside[n]}</h3><ul>${inside[n].map(w => `<li>${w}</li>`).join('')}</ul>${t.why[n] ? `<p>${t.why[n]} <span></span></p>` : ''}</div>`).join('')}</div>
  <div class="ship-spot"><div class="ship-box"><i class="ship-tape"></i><svg class="ship-up" viewBox="0 0 52 48" aria-hidden="true"><path d="M13 36V6M4 15l9-9 9 9M39 36V6M30 15l9-9 9 9M3 45H49"/></svg><b class="ship-paper"></b></div><p class="ship-soon">${t.soon}<svg viewBox="0 0 190 28" preserveAspectRatio="none" aria-hidden="true"><path d="M20 1H170L189 27H1Z"/></svg></p></div></div>`).join('')}</div><p class="measured">${t.note}${smallest(t, lang)}</p><p class="aloud" aria-live="polite"></p>`
const sides = Object.keys(SIDES).map(k => { const e = $('.ship-' + k); return { k, e, box: e.querySelector('.ship-box'), paper: e.querySelector('.ship-paper'), soon: e.querySelector('.ship-soon'), said: [...e.querySelectorAll('.ship-in')] } })
const weight = n => CHAT[n].disk, widest = names => Math.sqrt(Math.max(0, ...names.map(weight).filter(known)))

/** Pixels for the square root of one MB: the same for every parcel, whatever is chosen. Only the window changes it. */
const scale = () => {
  const [a, b] = [widest(SIDES.ours), widest(SIDES.rival)], wide = innerWidth > 860, room = $('.ship-sides').clientWidth - (wide ? sides[1].e.querySelector('.ship-said').offsetWidth + 250 : 24)
  return Math.min(Math.min(LARGEST, Math.max(280, innerHeight - 320)) / Math.max(a, b), room / (a + b))
}
const put = s => {
  const v = weight(chosen[s.k]), on = known(v), side = on ? Math.sqrt(v) * unit : 0
  s.box.classList.toggle('ship-away', !on); s.soon.classList.toggle('ship-away', on); s.said.forEach(e => e.classList.toggle('ship-away', e.dataset.v !== chosen[s.k]))
  if (!on) return
  s.paper.textContent = megabytes(v, lang); s.e.style.setProperty('--side', side.toFixed(2) + 'px')
  s.e.classList.toggle('ship-out', side < Math.max(s.paper.offsetWidth + 12, s.paper.offsetHeight * 1.6)); s.e.classList.toggle('ship-roomy', side > ROOMY * (innerWidth > 860 ? 1 : .7))
}
let unit = 1
const fit = () => { unit = scale(); root.style.setProperty('--big', (Math.max(widest(SIDES.ours), widest(SIDES.rival)) * unit).toFixed(2) + 'px') }
// a window that changes size does not make the parcels slide
const measure = () => { fit(); for (const s of sides) { s.e.classList.remove('ship-go'); if (chosen.ours) put(s) } }
new ResizeObserver(measure).observe(root); addEventListener('resize', measure)
const say = n => NAMES[n] + t.colon + (known(weight(n)) ? megabytes(weight(n), lang) : t.soon.toLowerCase())
return next => {
  const before = chosen; chosen = next; fit()
  if (!before.ours) sides.forEach(put)
  else for (const s of sides) if (before[s.k] !== next[s.k]) { s.e.classList.toggle('ship-go', known(weight(before[s.k]))); put(s) }
  // said only when the figures say it, or while they are on their way
  const v = weight('tauri'); $('[data-v=tauri] span').textContent = !known(v) ? t.small.soon : v < weight(next.ours) ? t.small.now : ''
  if (before.ours) $('.aloud').textContent = `${say(next.ours)}. ${say(next.rival)}.`
}
}
