// Who draws the page. Five posts, one for each system; under the little windows, a plank for each engine: LilyFrame's in one piece, the opponent's below it.
// Nothing here is weighed: these two tests have their own source (docs/browser-tests.md, native/froglight/android/MOBILE.md).
const SAME = 97.8, BOXES = { pages: 30822, near: 97.2 }
const H = '\u00a0', part = (v, lang) => v.toLocaleString(lang, { minimumFractionDigits: 1 }) + (lang === 'fr' ? H : '') + '%', count = (v, lang) => v.toLocaleString(lang).replace(/\s/g, H)
const NAMES = ['Windows', 'macOS', 'Linux', 'Android', 'iOS']
const WORDS = {
  en: {
    title: 'One engine, on every system.', lead: 'LilyFrame brings its own: the same code lays out your page on Windows, macOS, Linux, Android and iOS.',
    chat: ['Ready?', 'Yes!', '8\u00a0pm'], own: 'its own engine', plank: 'LilyFrame’s engine', colon: ': ',
    by: { electron: ['Electron', 'its own Chromium', 'With Electron, the page is drawn by Chromium on Windows, macOS and Linux.'], cef: ['CEF\u00a0127', 'its own Chromium', 'With CEF\u00a0127, the page is drawn by Chromium on Windows, macOS and Linux.'], tauri: ['Tauri', 'the web view of the system', 'By default, Tauri uses the web view of each system: WebView2, WebKit, or Android’s WebView.'] },
    tests: [[`A simple page has ${part(SAME, 'en')} identical pixels on Android and on Windows.`, `Android emulator, 1\u00a0December\u00a02026.`],
      [`Out of ${count(BOXES.pages, 'en')} CSS test pages, ${part(BOXES.near, 'en')} are laid out as in Chromium\u00a0152.`, 'Every box within half a pixel. Our own measure of positions, macOS, 24\u00a0December\u00a02026.']],
  },
  fr: {
    title: 'Un seul moteur, sur chaque système.', lead: 'LilyFrame apporte le sien\u00a0: c’est le même code qui place votre page sous Windows, macOS, Linux, Android et iOS.',
    chat: ['Prêt\u00a0?', 'Oui\u00a0!', '20\u00a0h'], own: 'son propre moteur', plank: 'Le moteur de LilyFrame', colon: '\u00a0: ',
    by: { electron: ['Electron', 'son Chromium', 'Avec Electron, la page est dessinée par Chromium sous Windows, macOS et Linux.'], cef: ['CEF\u00a0127', 'son Chromium', 'Avec CEF\u00a0127, la page est dessinée par Chromium sous Windows, macOS et Linux.'], tauri: ['Tauri', 'la vue web du système', 'Par défaut, Tauri se sert de la vue web de chaque système\u00a0: WebView2, WebKit, ou la WebView d’Android.'] },
    tests: [[`Une page simple a ${part(SAME, 'fr')} de pixels identiques sur Android et sous Windows.`, `Émulateur Android, 1ᵉʳ\u00a0décembre\u00a02026.`],
      [`Sur ${count(BOXES.pages, 'fr')} pages de test CSS, ${part(BOXES.near, 'fr')} sont placées comme dans Chromium\u00a0152.`, 'Toutes les boîtes à moins d’un demi-pixel. Notre mesure des positions, macOS, 24\u00a0décembre\u00a02026.']],
  },
}
// an engine, then the posts its plank covers: from the first one to the one before the last
const CHROMIUM = [['Chromium', 1, 4]], PLANKS = { electron: CHROMIUM, cef: CHROMIUM, tauri: [['WebView2', 1, 2], ['WebKit', 2, 4], ['Android WebView', 4, 5], ['WebKit', 5, 6]] } // Tauri: v2.tauri.app/reference/webview-versions, and wry's list of platforms

export function systems(root, { lang, calm }) {
const t = WORDS[lang], $ = s => root.querySelector(s); let shown = ''
const app = (name, i) => `<div class="systems-app" style="--at:${i + 2}"><b>${name}</b><div class="window${i > 2 ? ' systems-phone' : ''}"><div class="bar"><i></i><i></i><i></i></div><p class="systems-chat">${t.chat.map(w => `<span>${w}</span>`).join('')}</p></div></div>`
root.innerHTML = `<h2>${t.title}</h2><p class="lead">${t.lead}</p>
<div class="systems-scene" aria-hidden="true">${NAMES.map((_, i) => `<i class="systems-post" style="--at:${i + 2}"></i>`).join('')}${NAMES.map(app).join('')}
<p class="systems-who">LilyFrame<small>${t.own}</small></p><div class="systems-ours"><p style="--n:5"><b>${t.plank}</b></p></div>
<p class="systems-who systems-them"></p><div class="systems-theirs"></div></div>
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
  const engine = i => planks.find(([, a, b]) => i + 1 >= a && i + 1 < b)?.[0]
  swap(planks.map(([engine, a, b]) => `<p style="--a:${a};--b:${b};--n:${b - a}"><b>${engine}</b></p>`).join(''))
  $('.systems-them').innerHTML = `${name}<small>${own}</small>`; $('.systems-said').textContent = said
  $('.aloud').innerHTML = NAMES.map((n, i) => `<li>${n}${t.colon}LilyFrame, ${t.own}. ${engine(i) ? `${name}, ${engine(i)}.` : ''}</li>`).join('')
}
}
