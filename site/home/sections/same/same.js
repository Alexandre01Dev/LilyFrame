// The same small window on three systems. With the browser of each system its controls change; then LilyFrame draws all three, and they are one and the same.
// It plays by itself, once each time one comes to it: nothing to use. The controls are drawn here as each engine draws them when a page gives them no style.
const T = {
  en: { title: 'Zero surprises.', under: ['Same', 'everywhere.'], free: 'Break free from <i>Chrome</i>.', keep: 'Keep <b data-strong>the same interface</b>.', why: ['Tauri borrows the browser of each system, so your interface changes.', 'LilyFrame draws everything <b data-strong=leaf>itself</b>.'],
    about: 'The same settings window on Windows, macOS and Linux. With the browser of each system, the list, the check box, the slider and the bar are different on each. With LilyFrame, they are the same.',
    name: 'Settings', rows: ['Language', 'Notifications', 'Volume', 'Update'], choice: 'English', save: 'Save' },
  fr: { title: 'Zéro surprise.', under: ['Partout', 'pareil.'], free: 'Libérez-vous de <i>Chrome</i>.', keep: 'Gardez <b data-strong>la même interface</b>.', why: ['Tauri emprunte le navigateur de chaque système : votre interface change.', 'LilyFrame dessine tout <b data-strong=leaf>lui-même</b>.'],
    about: 'La même fenêtre de réglages sous Windows, macOS et Linux. Avec le navigateur de chaque système, la liste, la case, le curseur et la barre sont différents sur chacun. Avec LilyFrame, ils sont identiques.',
    name: 'Réglages', rows: ['Langue', 'Notifications', 'Volume', 'Mise à jour'], choice: 'Français', save: 'Enregistrer' }
}
// (the controls were redrawn on 30 December 2026 from Chromium 159, the engine of WebView2; WebKit on macOS 27; the source code of WebKitGTK; and LilyFrame)
const SYSTEMS = [['windows', 'Windows', 'WebView2'], ['macos', 'macOS', 'WebKit'], ['linux', 'Linux', 'WebKitGTK']]
const line = (d, w) => `<path d="${d}" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`
// what a list and a check box show: Chromium and LilyFrame, then WebKit, then WebKitGTK
const ARROWS = `<svg class="a1" viewBox="0 0 16 16">${line('M4.4 6.2 8 9.8l3.6-3.6', 1.9)}</svg><svg class="a2" viewBox="0 0 16 16">${line('M4.6 5.6 8 2.2l3.4 3.4M4.6 10.4 8 13.8l3.4-3.4', 1.5)}</svg><svg class="a3" viewBox="0 0 16 16"><path d="M3 6h10l-5 5z" fill="currentColor"/></svg>`
const CHECKS = `<svg class="a1" viewBox="0 0 13 13"><path d="M2.6 6.7 5.2 9.3 10.4 3.4" fill="none" stroke="#fff" stroke-width="2"/></svg><svg class="a2" viewBox="0 0 12 12"><path d="M3.3 6.4 5.2 8.6 8.8 3.6" fill="none" stroke="#fff" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/></svg><svg class="a3" viewBox="0 0 14 14"><path d="M2.43 6.57 7.5 11.63 14 5V1L7.5 7.38 4.56 4.44Z" fill="#fff"/></svg>`
const BAR = { windows: '<span></span><i class="min"></i><i class="max"></i><i class="shut"></i>', macos: '<i></i><i></i><i></i><span></span>', linux: '<span></span><i class="shut"></i>' }
const win = t => ([id, name, engine]) => `<div class="win" data-on="${id}"><div class="frame"><div class="top">${BAR[id].replace('<span>', `<span>${t.name}`)}</div><div class="sheet"><b>${t.name}</b><div class="row">${t.rows[0]}<i class="list"><em>${t.choice}</em>${ARROWS}</i></div><div class="row">${t.rows[1]}<i class="check">${CHECKS}</i></div><div class="row">${t.rows[2]}<i class="range"><u></u><s></s></i></div><div class="row last">${t.rows[3]}<i class="bar"><u></u></i></div><div class="save">${t.save}</div></div></div><p><b>${name}</b><span class="who"><i>${engine}</i><i>LilyFrame</i></span></p></div>`

export function same(root, { lang = 'en' } = {}) {
  const t = T[lang] ?? T.en, calm = matchMedia('(prefers-reduced-motion:reduce)').matches || document.documentElement.dataset.level === 'still'
  root.classList.add('same')
  root.innerHTML = `<header><h2>${t.title}<small>${t.under.map(w => `<span>${w}</span>`).join(' ')}</small></h2><p class="say"><span>${t.free}</span> <span>${t.keep}</span></p></header><div class="three" role="img" aria-label="${t.about}"><div class="wins" aria-hidden="true">${SYSTEMS.map(win(t)).join('')}</div></div><p class="why"><span>${t.why[0]}</span> <span>${t.why[1]}</span></p>`
  const wins = [...root.querySelectorAll('.win')]; let waits = []
  if (calm) { for (const e of [root, ...wins]) e.classList.add('here', 'alike', 'seen'); return {} }
  // each window comes when one gets to it, then LilyFrame draws it; all of it begins again once the three have gone from the screen
  const come = new IntersectionObserver(all => { for (const { target: e, isIntersecting: here } of all) if (here && !e.classList.contains('here')) { e.classList.add('here'); waits.push(setTimeout(() => { e.classList.add('alike'); root.classList.add('alike') }, 3000)) } }, { threshold: .3 })
  for (const e of wins) come.observe(e)
  new IntersectionObserver(([e], eye) => { if (e.isIntersecting) { eye.disconnect(); root.classList.add('seen') } }, { rootMargin: '0px 0px -16% 0px' }).observe(root.querySelector('.say'))
  new IntersectionObserver(([e]) => { if (e.isIntersecting) return; waits.forEach(clearTimeout); waits = []; for (const x of [root, ...wins]) x.classList.remove('here', 'alike') }).observe(root.querySelector('.three'))
  return {}
}
