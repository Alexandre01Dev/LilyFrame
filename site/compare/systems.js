// Who draws the page. Five posts, one for each system; under the little windows, a plank for each engine: LilyFrame's in one piece, the opponent's below it.
// Nothing here is weighed: these two tests have their own source (docs/browser-tests.md, native/froglight/android/MOBILE.md).
const SAME = { all: 97.8, phone: 89.8 }, BOXES = { pages: 30822, near: 97.2 }
const H = '\u00a0', part = (v, lang) => v.toLocaleString(lang, { minimumFractionDigits: 1 }) + (lang === 'fr' ? H : '') + '%', count = (v, lang) => v.toLocaleString(lang).replace(/\s/g, H)
const NAMES = ['Windows', 'macOS', 'Linux', 'Android', 'iOS']
const WORDS = {
  en: {
    title: 'Who draws your page?', lead: 'LilyFrame brings its own engine: the same code lays out your page on every system. On the web, the browser draws the page.',
    chat: ['Pizza?', 'Yes!', '8\u00a0pm'], own: 'its own engine', states: [['Works', 'x64'], ['Works', 'Apple silicon'], ['First tries'], ['Tried in an emulator'], ['Soon']], none: 'Not compared', colon: ': ',
    by: { electron: ['Electron', 'its own Chromium', 'With Electron, the page is drawn by Chromium on Windows, macOS and Linux.'], cef: ['CEF', 'its own Chromium', 'With CEF, the page is drawn by Chromium on Windows, macOS and Linux.'], tauri: ['Tauri', 'the system’s web view', 'With Tauri, the page is drawn by the system’s web view: WebView2 on Windows, WebKit on macOS and Linux.'] },
    tests: [[`A simple page has ${part(SAME.all, 'en')} identical pixels on Android and on Windows.`, `Android ran in an emulator. The text makes the difference. The version fitted to the phone gives ${part(SAME.phone, 'en')}.`],
      [`Out of ${count(BOXES.pages, 'en')} CSS test pages, ${part(BOXES.near, 'en')} are laid out as in Chromium\u00a0152.`, 'All their boxes are within half a pixel of Chromium’s. Positions only, not colours or scripts. macOS, 24\u00a0December\u00a02026.']],
  },
  fr: {
    title: 'Qui dessine votre page\u00a0?', lead: 'LilyFrame apporte son propre moteur\u00a0: c’est le même code qui place votre page sur chaque système. Sur le web, la page est dessinée par le navigateur.',
    chat: ['Pizza\u00a0?', 'Oui\u00a0!', '20\u00a0h'], own: 'son propre moteur', states: [['Fonctionne', 'x64'], ['Fonctionne', 'puce Apple'], ['Premiers essais'], ['Essayé dans un émulateur'], ['Bientôt']], none: 'Pas comparé', colon: '\u00a0: ',
    by: { electron: ['Electron', 'son Chromium', 'Avec Electron, la page est dessinée par Chromium sous Windows, macOS et Linux.'], cef: ['CEF', 'son Chromium', 'Avec CEF, la page est dessinée par Chromium sous Windows, macOS et Linux.'], tauri: ['Tauri', 'la vue web du système', 'Avec Tauri, la page est dessinée par la vue web du système\u00a0: WebView2 sous Windows, WebKit sur macOS et Linux.'] },
    tests: [[`Une page simple a ${part(SAME.all, 'fr')} de pixels identiques sur Android et sous Windows.`, `Android tournait dans un émulateur. C’est le texte qui fait la différence. La version adaptée au téléphone donne ${part(SAME.phone, 'fr')}.`],
      [`Sur ${count(BOXES.pages, 'fr')} pages de test CSS, ${part(BOXES.near, 'fr')} sont placées comme dans Chromium\u00a0152.`, 'Toutes leurs boîtes sont à moins d’un demi-pixel des siennes. Positions seulement, pas les couleurs ni les scripts. macOS, 24\u00a0décembre\u00a02026.']],
  },
}
// an engine, then the posts its plank covers: from the first one to the one before the last
const CHROMIUM = [['Chromium', 1, 4]], PLANKS = { electron: CHROMIUM, cef: CHROMIUM, tauri: [['WebView2', 1, 2], ['WebKit', 2, 4]] }

export function systems(root, { lang, calm }) {
const t = WORDS[lang], $ = s => root.querySelector(s); let shown = ''
const app = (name, i) => `<div class="systems-app" style="--at:${i + 2}"><b>${name}</b><div class="window${i > 2 ? ' systems-phone' : ''}"><div class="bar"><i></i><i></i><i></i></div><p class="systems-chat">${t.chat.map(w => `<span>${w}</span>`).join('')}</p></div></div>`
const state = ([word, more], i) => `<p style="--at:${i + 1}"><b>${word}</b>${more ? `<small>${more}</small>` : ''}</p>`
root.innerHTML = `<h2>${t.title}</h2><p class="lead">${t.lead}</p>
<div class="systems-scene" aria-hidden="true">${NAMES.map((_, i) => `<i class="systems-post" style="--at:${i + 2}"></i>`).join('')}${NAMES.map(app).join('')}
<p class="systems-who">LilyFrame<small>${t.own}</small></p><div class="systems-ours">${t.states.map(state).join('')}</div>
<p class="systems-who systems-them"></p><div class="systems-theirs"></div>${[5, 6].map(at => `<p class="systems-none" style="--at:${at}">${t.none}</p>`).join('')}</div>
<ul class="aloud"></ul><p class="systems-said"></p>
<div class="systems-tests">${t.tests.map(([a, b]) => `<p>${a} <small>${b}</small></p>`).join('')}</div>`
const theirs = $('.systems-theirs')

/** The old plank goes down and leaves, the new one comes down in its place. */
const swap = html => {
  for (const e of theirs.querySelectorAll('.gone')) e.remove()
  const old = theirs.firstElementChild, next = document.createElement('div'); next.innerHTML = html; theirs.append(next)
  if (!old) return
  if (calm) return old.remove()
  old.className = 'gone'; old.animate({ opacity: [1, 0], translate: ['0 0', '0 16px'] }, { duration: 240, easing: 'ease-in', fill: 'forwards' }).finished.then(() => old.remove(), () => {})
  next.animate({ opacity: [0, 1], translate: ['0 -14px', '0 0'] }, { duration: 420, delay: 120, easing: 'cubic-bezier(.2,.8,.3,1)', fill: 'backwards' })
}
return ({ rival }) => {
  if (rival === shown) return; shown = rival
  const [name, own, said] = t.by[rival], planks = PLANKS[rival]
  swap(planks.map(([engine, a, b]) => `<p style="--a:${a};--b:${b};--n:${b - a}"><b>${engine}</b></p>`).join(''))
  $('.systems-them').innerHTML = `${name}<small>${own}</small>`; $('.systems-said').textContent = said
  $('.aloud').innerHTML = NAMES.map((n, i) => `<li>${n}${t.colon}LilyFrame, ${[t.states[i][0].toLowerCase(), ...t.states[i].slice(1)].join(', ')}. ${name}, ${planks.find(([, a, b]) => i + 1 >= a && i + 1 < b)?.[0] ?? t.none.toLowerCase()}.</li>`).join('')
}
}
