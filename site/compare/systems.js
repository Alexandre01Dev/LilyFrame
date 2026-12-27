// One engine on every system. The same page in five windows; under them one green band, LilyFrame's, and below it the engines the opponent goes through.
const NAMES = ['Windows', 'macOS', 'Linux', 'Android', 'iOS']
const WORDS = {
  en: {
    title: 'One engine, on every system.', lead: 'The same code lays out your page everywhere. You check it once.', ours: 'LilyFrame, the same engine everywhere', soon: 'Coming soon', km: '5.2 km', act: 'Pause', colon: ': ',
    said: { electron: 'Electron ships the whole of Chromium, for desktop computers.', cef: 'CEF ships the whole of Chromium, for desktop computers.', tauri: 'Tauri borrows the web engine of each system: the same page can change from one to the other.' },
    test: 'On 30,822 CSS test pages, 97.2% are laid out as in Chromium\u00a0152, every box within half a pixel. Our own measure of positions, macOS, 24\u00a0December\u00a02026.',
  },
  fr: {
    title: 'Un seul moteur, sur chaque système.', lead: 'Le même code place votre page partout. Vous la vérifiez une fois.', ours: 'LilyFrame, le même moteur partout', soon: 'Bientôt', km: '5,2 km', act: 'Pause', colon: '\u00a0: ',
    said: { electron: 'Electron embarque Chromium en entier, pour les ordinateurs.', cef: 'CEF embarque Chromium en entier, pour les ordinateurs.', tauri: 'Tauri emprunte le moteur web de chaque système\u00a0: une même page peut changer de l’un à l’autre.' },
    test: 'Sur 30\u00a0822 pages de test CSS, 97,2\u00a0% sont placées comme dans Chromium\u00a0152, chaque boîte à moins d’un demi-pixel. Notre mesure des positions, macOS, 24\u00a0décembre\u00a02026.',
  },
}
// an engine, then the systems it draws on: from the first one to the one before the last. Tauri: v2.tauri.app/reference/webview-versions, and wry's platforms
const CHROMIUM = [['Chromium', 1, 4]], ENGINES = { electron: ['Electron', CHROMIUM], cef: ['CEF\u00a0127', CHROMIUM], tauri: ['Tauri', [['WebView2', 1, 2], ['WebKit', 2, 3], ['WebKitGTK', 3, 4], ['Android WebView', 4, 5], ['WebKit', 5, 6]]] }
// the running app of the home page's layers: the same page in every window
const HILLS = '<svg viewBox="0 0 540 460" preserveAspectRatio="xMidYMax slice" aria-hidden="true"><circle cx="392" cy="196" r="62" fill="#FFD27A"/><path fill="#4A6BE8" d="M0 332C70 268 128 250 196 286S330 372 396 330 498 250 540 262V460H0z"/><path fill="#2B4BC9" d="M0 392C88 338 170 330 250 366S420 414 540 336V460H0z"/><path fill="none" stroke="#FFE9C4" stroke-width="4" d="M0 392C88 338 170 330 250 366S420 414 540 336"/><circle cx="206" cy="348" r="9" fill="#fff"/></svg>'

export function systems(root, { lang, calm }) {
  const t = WORDS[lang], $ = s => root.querySelector(s); let shown = ''
  const page = `<div class="systems-page">${HILLS}<b>${t.km}</b><span>${t.act}</span></div>`
  root.innerHTML = `<h2>${t.title}</h2><p class="lead">${t.lead}</p>
<div class="systems-scene" aria-hidden="true">${NAMES.map((n, i) => `<div class="systems-one${i > 2 ? ' systems-phone' : ''}"><div class="systems-frame systems-${n.toLowerCase()}">${i > 2 ? '' : '<p><i></i><i></i><i></i></p>'}${page}</div><b>${n}</b>${n === 'Linux' ? `<small>${t.soon}</small>` : ''}</div>`).join('')}
<p class="systems-ours">${t.ours}</p><div class="systems-theirs"></div></div>
<ul class="aloud"></ul><p class="systems-said"></p><p class="measured">${t.test}</p>`
  return ({ rival }) => {
    if (rival === shown) return; shown = rival
    const [name, engines] = ENGINES[rival], at = i => engines.find(([, a, b]) => i + 1 >= a && i + 1 < b)?.[0], theirs = $('.systems-theirs')
    theirs.innerHTML = engines.map(([engine, a, b], i) => `<p style="grid-column:${a}/${b};--n:${i}">${i ? '' : `${name}, `}${engine}</p>`).join(''); $('.systems-said').textContent = t.said[rival]
    if (!calm) for (const [i, e] of [...theirs.children].entries()) e.animate({ opacity: [0, 1] }, { duration: 260, delay: i * 70, easing: 'ease-out', fill: 'backwards' })
    $('.aloud').innerHTML = NAMES.map((n, i) => `<li>${n}${t.colon}LilyFrame${n === 'Linux' ? ` (${t.soon.toLowerCase()})` : ''}.${at(i) ? ` ${name}, ${at(i)}.` : ''}</li>`).join('')
  }
}
