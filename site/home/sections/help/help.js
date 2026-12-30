// How to help, low on the first page and on the page of the licences: three things one can do today, then a pond where each ambassador has a
// water lily, with a name and what they made (words.js: PEOPLE). help(root, { lang, root: the way to the folder of the site })
import { PEOPLE, words } from './words.js'
const MAIL = 'mailto:ata@taillet.net?subject=', LEAF = 'M72 90L25 72C38 68 55 66 75 66C112 66 142 77 142 90S112 114 75 114 8 103 8 90C8 85 10 82 13 79z'
const SIGNS = ['<rect x="4" y="6" width="32" height="28" rx="5"/><path d="M4 14h32M12 21h8v8M26 21v.1M26 29v.1"/>', '<path d="M14 26c-4-3-6-6-6-10a12 12 0 0 1 24 0c0 4-2 7-6 10v4H14zM16 35h8"/>', '<rect x="6" y="8" width="28" height="19" rx="4"/><path d="M2 33h36M17 14l7 4-7 4z"/>']
const petal = (turn, fill, size) => `<path transform="translate(75 88) rotate(${turn}) scale(${size})" fill="${fill}" d="M0 2C-13-10-12-32 0-46 12-32 13-10 0 2z"/>`
const FLOWER = [-80, -54, -27, 0, 27, 54, 80].map((a, i) => petal(a, i % 2 ? '#F78BB6' : '#E85F98', 1.25)).join('') + [-38, -13, 13, 38].map(a => petal(a, '#FFB3D0', .9)).join('') + '<circle cx="75" cy="84" r="6" fill="#FFCF5C"/>'
const lily = taken => `<svg viewBox="0 0 150 116" aria-hidden="true"><path class="leaf" d="${LEAF}"/>${taken ? FLOWER : '<path class="plus" d="M75 79v22M59 90h32"/>'}</svg>`

export function help(root, { lang = 'en', root: way = '../' } = {}) {
  const t = words[lang] ?? words.en, [title, text, take, subject] = t.pond, mail = s => MAIL + encodeURIComponent(s)
  root.classList.add('help'); root.innerHTML = `<header><h2>${t.title}</h2><p>${t.lead}</p></header>
  <ul class="ways">${t.ways.map(([h, p, go, s], i) => `<li><svg viewBox="0 0 40 40" aria-hidden="true">${SIGNS[i]}</svg><h3>${h}</h3><p>${p}</p><a href="${mail(s)}">${go}</a></li>`).join('')}</ul>
  <div class="mere"><div><h3>${title}</h3><p>${text}</p><a class="take" href="${mail(subject)}">${take}</a></div>
  <ul class="lilies">${PEOPLE.map(p => `<li>${lily(true)}<b>${p.name}</b><span>${p[lang] ?? p.en}</span></li>`).join('')}<li class="free"><a href="${mail(subject)}">${lily(false)}<b>${t.free}</b></a></li><li class="free far" aria-hidden="true">${lily(false)}</li><li class="free far" aria-hidden="true">${lily(false)}</li></ul></div>
  <p class="note">${t.note.replace('{licence}', `${way}licence/?lang=${lang}`)}</p>`
}
