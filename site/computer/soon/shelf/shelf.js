// The game shelf: a small site that friends use to lend each other games. An ordinary page: a list, a search, a form.
// It knows nothing of who uses it, a person or a program. It says what happens with two events, "went" and "changed", and has its own way back.
const T = {
  en: {
    title: 'The game shelf', search: 'Search', hint: 'A name, a number of players', none: 'No game like that on the shelf.', back: 'Back to the shelf',
    fits: (a, b) => a === b ? `${a} players` : `${a} to ${b} players`, long: n => `${n} min`, from: who => `from ${who}`, days: ['Tuesday 29', 'Wednesday 30', 'Thursday 31'], day: 'Day', players: 'Players', book: 'Book',
    taken: who => `taken by ${who}`, few: (a, b) => `This one is for ${a} to ${b} players.`, which: 'Which day?', booked: day => `Booked for ${day}`, brings: (who, n) => `${who === 'Lily' ? 'It is already at Lily’s.' : `${who} will bring it.`} ${n} at the table.`, undo: 'Give it back', you: 'you',
  },
  fr: {
    title: 'L’étagère à jeux', search: 'Chercher', hint: 'Un nom, un nombre de joueurs', none: 'Aucun jeu comme ça sur l’étagère.', back: 'Revenir à l’étagère',
    fits: (a, b) => a === b ? `${a} joueurs` : `${a} à ${b} joueurs`, long: n => `${n} min`, from: who => /^[AEIOUÉÈ]/.test(who) ? `d’${who}` : `de ${who}`, days: ['Mardi 29', 'Mercredi 30', 'Jeudi 31'], day: 'Jour', players: 'Joueurs', book: 'Réserver',
    taken: who => `pris par ${who}`, few: (a, b) => `Celui-ci se joue de ${a} à ${b}.`, which: 'Quel jour\u00a0?', booked: day => `Réservé pour ${day.toLowerCase()}`, brings: (who, n) => `${who === 'Lily' ? 'Il est déjà chez Lily.' : `${who} l’apportera.`} ${n} à table.`, undo: 'Le rendre', you: 'vous',
  },
}
// from the top of the pile to the bottom: name, a line about it, players, minutes, who lends it, the days that are taken, the colours of the box, how wide it is, its drawing in a square of 100
const GAMES = [
  { name: ['Hush', 'Chut'], about: ['The first one to laugh does the dishes.', 'Qui rit le premier fait la vaisselle.'], fits: [2, 2], long: 10, from: 'Lily', box: ['#F78BB6', '#3B0B22'], wide: 58, art: '<path d="M20 52Q34 36 50 45Q66 36 80 52Q66 74 50 74Q34 74 20 52Z"/><path stroke-width="5" d="M20 52Q50 60 80 52"/>' },
  { name: ['Side B', 'Face B'], about: ['Name the song from its first three seconds.', 'Trouvez la chanson à ses trois premières secondes.'], fits: [2, 4], long: 20, from: 'Dew', box: ['#14235F', '#FFE59A'], wide: 71, art: '<circle cx="50" cy="50" r="34"/><circle class="cut" cx="50" cy="50" r="13"/><circle cx="50" cy="50" r="4"/>' },
  { name: ['The Last Share', 'La dernière part'], about: ['Everybody wants it. Nobody says so.', 'Tout le monde la veut. Personne ne le dit.'], fits: [3, 5], long: 30, from: 'Moss', box: ['#0F6B5F', '#9BE3B4'], wide: 80, art: '<path d="M50 90L14 26Q50 2 86 26Z"/><path class="cut" d="M49 76L30 22L35 20Z"/><path class="cut" d="M51 76L65 20L70 22Z"/><path class="cut" d="M48.4 70L47.6 17H52.4L51.6 70Z"/>' },
  { name: ['Night Train', 'Train de nuit'], about: ['Six beds, four tickets, one snorer.', 'Six couchettes, quatre billets, un ronfleur.'], fits: [3, 4], long: 45, from: 'Mint', box: ['#0E8F55', '#EFF7F2'], wide: 74, art: '<path d="M14 30H78Q88 50 88 66H14Z"/><path class="cut" d="M24 38H36V50H24ZM44 38H56V50H44ZM64 38H74L77 50H64Z"/><circle cx="30" cy="74" r="7"/><circle cx="68" cy="74" r="7"/>' },
  { name: ['Third Floor', 'Troisième étage'], about: ['The lift is taking a break. The lily pad is wide.', 'L’ascenseur fait une pause. Le nénuphar est large.'], fits: [2, 6], long: 40, from: 'Dew', taken: { 1: 'Mint' }, box: ['#FFC24D', '#43190F'], wide: 88, art: '<path d="M14 84V68H34V52H54V36H74V20H88V84Z"/>' },
  { name: ['Pocket Bakery', 'Boulangerie de poche'], about: ['Open at five, sold out at six.', 'Ouverte à cinq heures, vide à six.'], fits: [1, 2], long: 15, from: 'Moss', box: ['#D9A066', '#43190F'], wide: 66, art: '<path d="M12 62Q12 34 32 34Q50 22 68 34Q88 34 88 62Q88 72 78 72H22Q12 72 12 62Z"/><path class="cut" d="M34 42L42 60H36L28 44ZM52 38L60 58H54L46 40ZM69 42L74 58H68L62 43Z"/>' },
  { name: ['Nine Keys', 'Neuf clés'], about: ['One of them opens the door. Nobody remembers which.', 'L’une d’elles ouvre la porte. Personne ne sait plus laquelle.'], fits: [2, 5], long: 45, from: 'Mint', box: ['#2355C4', '#EFF7F2'], wide: 84, art: '<circle cx="32" cy="50" r="20"/><circle class="cut" cx="32" cy="50" r="8"/><path d="M50 45H90V68H80V56H72V64H63V56H50Z"/>' },
  { name: ['The Pineapple Affair', 'L’affaire de l’ananas'], about: ['Someone put it on the lily pad. Find out who.', 'Quelqu’un l’a mis sur le nénuphar. Trouvez qui.'], fits: [4, 8], long: 90, from: 'Moss', taken: { 0: 'Lily', 1: 'Dew' }, box: ['#5B2A86', '#FFD276'], wide: 94, art: '<path d="M50 42L30 22L43 26L50 10L57 26L70 22Z"/><ellipse cx="50" cy="66" rx="20" ry="26"/><path class="cut" stroke-width="4" d="M38 48L66 78M52 42L70 62M34 62L52 90M62 48L34 78M48 42L31 60M69 64L50 90"/>' },
  { name: ['Midnight Tomatoes', 'Tomates de minuit'], about: ['The garden is dark. The neighbour is awake.', 'Le jardin est noir. Le voisin ne dort pas.'], fits: [2, 4], long: 25, from: 'Lily', taken: { 2: 'Mint' }, box: ['#12363F', '#FF8C6B'], wide: 90, art: '<circle cx="40" cy="60" r="24"/><circle cx="68" cy="48" r="18"/><path class="cut" d="M40 38L44 46L54 44L46 51L49 60L40 54L31 60L34 51L26 44L36 46Z"/>' },
]

const lang = document.documentElement.lang === 'fr' ? 'fr' : 'en', t = T[lang], own = lang === 'fr' ? 1 : 0, page = document.querySelector('main')
const $ = s => page.querySelector(s), plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase(), tell = what => document.dispatchEvent(new CustomEvent(what))
for (const g of GAMES) g.id = plain(g.name[own]).replace(/\W+/g, '-') // its address
const booked = {}, before = [] // game: { day, players }; how to give the names back
const way = [''], art = g => `<svg viewBox="0 0 100 100" aria-hidden="true">${g.art}</svg>`, colours = g => `--box:${g.box[0]};--mark:${g.box[1]}`
let here = 0, asked = ''

/** What is asked fits a game when each number is one it can be played with, and each word is somewhere on its box. */
const fits = (g, words) => plain(words).split(/\s+/).filter(Boolean).every(w => /^\d+$/.test(w) ? +w >= g.fits[0] && +w <= g.fits[1] : plain([g.name[own], t.fits(...g.fits), t.long(g.long), g.from].join(' ')).includes(w))

function shelf() {
  page.className = 'shelf'
  page.innerHTML = `<header><h1>${t.title}</h1><p><label for="search">${t.search}</label><input type="text" id="search" placeholder="${t.hint}" autocomplete="off"></p></header>
<ul>${GAMES.map(g => `<li style="${colours(g)};--wide:${g.wide}%"><a href="#${g.id}">${art(g)}<b>${g.name[own]}</b> <span>${t.fits(...g.fits)}</span> <span>${t.long(g.long)}</span> <span>${booked[g.id] ? t.booked(t.days[booked[g.id].day]) : t.from(g.from)}</span></a></li>`).join('')}</ul><p class="none" hidden>${t.none}</p>`
  const input = $('input'), sift = () => {
    asked = input.value
    const out = GAMES.map(g => !fits(g, asked)); page.querySelectorAll('li').forEach((li, i) => { li.classList.toggle('out', out[i]); li.inert = out[i] })
    $('.none').hidden = out.includes(false); tell('changed')
  }
  input.value = asked; input.oninput = sift; sift()
}

function game(g) {
  const mine = booked[g.id], [a, b] = g.fits
  page.className = 'game'; page.style = colours(g)
  page.innerHTML = `<p class="back"><a href="#">${t.back}</a></p><div class="lid">${art(g)}<b>${g.name[own]}</b></div><div class="about"><h1>${g.name[own]}</h1><p>${g.about[own]}</p><p class="facts">${t.fits(a, b)}, ${t.long(g.long)}, ${t.from(g.from)}</p>${mine
    ? `<div class="done"><h2>${t.booked(t.days[mine.day])}</h2><p>${t.brings(g.from, mine.players)}</p><button type="button">${t.undo}</button></div>`
    : `<form novalidate><fieldset><legend>${t.day}</legend>${t.days.map((day, i) => { const who = g.taken?.[i]; return `<p><input type="radio" name="day" id="day${i}" value="${i}" ${who ? 'disabled' : ''}><label for="day${i}">${day}${who ? ` <small>${t.taken(who)}</small>` : ''}</label></p>` }).join('')}</fieldset>
<p class="count"><label for="players">${t.players}</label><input type="text" inputmode="numeric" id="players" placeholder="${a}" autocomplete="off"></p><p class="wrong" role="alert"></p><button>${t.book}</button></form>`}</div>`
  if (mine) $('button').onclick = () => { delete booked[g.id]; show() }
  else {
    $('form').oninput = () => { $('.wrong').textContent = ''; tell('changed') }
    $('form').onsubmit = e => {
      e.preventDefault(); const day = $('input:checked')?.value, players = +$('#players').value, wrong = day === undefined ? t.which : !(players >= a && players <= b) ? t.few(a, b) : ''
      if (wrong) { $('.wrong').textContent = wrong; return tell('changed') }
      booked[g.id] = { day, players }; show()
    }
  }
}

function show() { const g = GAMES.find(g => g.id === way[here]); page.style = ''; g ? game(g) : shelf(); scrollTo(0, 0); tell('went') }
function go(id) { if (id !== way[here]) { way.length = ++here; way.push(id) } show() }

page.addEventListener('click', e => { const a = e.target.closest('a'); if (a) { e.preventDefault(); go(a.getAttribute('href').slice(1)) } })
/** What the buttons of a browser do with it. */
globalThis.shelf = { go, get path() { return way[here] }, get back() { return here > 0 }, get forward() { return here < way.length - 1 }, move(by) { if (way[here + by] !== undefined) { here += by; show() } }, reload() { asked = ''; show() },
  /** The site changes one of its names, everywhere it is written. */
  rename(from, to) { for (const names of [t, t.days, ...GAMES.map(g => g.name)]) for (const k in names) if (names[k] === from) { names[k] = to; before.push(() => { names[k] = from }) } },
   reset() { for (const undo of before.splice(0).reverse()) undo(); for (const k in booked) delete booked[k]; asked = ''; way.length = 1; here = 0; way[0] = ''; show() } }
document.title = t.title
show()
