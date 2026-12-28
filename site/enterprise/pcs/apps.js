// What the two computers of the top of the Enterprise page show: the orders of the day on the office PC, tomorrow's round on the old laptop. One small
// furniture shop, invented. An order is ready when its articles are ticked; the stop of that customer then turns green on the other machine.
export const WORDS = {
  en: { orders: 'Orders', of: n => `${n} of 5 ready`, items: n => `${n} items`, ready: 'Ready', todo: 'To prepare', done: 'Mark as ready', more: 'Next order', again: 'Start over', round: 'Tomorrow’s round', stops: n => n === 1 ? '1 stop ready' : `${n} stops ready`, full: 'The van can leave', pc: 'An office computer: the orders of the day', laptop: 'An old laptop: tomorrow’s round', power: 'The computer’s power button', tick: (n, a) => `${n} ${a}`,
    said: { ready: c => `The order of ${c} is ready.`, on: 'The computer is on.', off: 'The computer is off.' },
    who: ['Café Lumière', 'Park Hotel', 'Linden School', 'Morel & Co', 'Page Nine'], what: { chair: 'Oak chair', table: 'Round table', lamp: 'Reading lamp', shelf: 'Bookshelf', stool: 'High stool', sofa: 'Two-seat sofa' } },
  fr: { orders: 'Commandes', of: n => `${n} sur 5 prête${n > 1 ? 's' : ''}`, items: n => `${n} articles`, ready: 'Prête', todo: 'À préparer', done: 'Marquer prête', more: 'Commande suivante', again: 'Recommencer', round: 'Tournée de demain', stops: n => n > 1 ? `${n} arrêts prêts` : `${n} arrêt prêt`, full: 'Le camion peut partir', pc: 'Un PC de bureau : les commandes du jour', laptop: 'Un vieux portable : la tournée de demain', power: 'Le bouton de marche du PC', tick: (n, a) => `${n} ${a}`,
    said: { ready: c => `La commande ${c} est prête.`, on: 'Le PC est allumé.', off: 'Le PC est éteint.' },
    who: ['Café Lumière', 'Hôtel du Parc', 'École des Tilleuls', 'Cabinet Morel', 'Librairie Page 9'], what: { chair: 'Chaise en chêne', table: 'Table ronde', lamp: 'Lampe de lecture', shelf: 'Bibliothèque', stool: 'Tabouret haut', sofa: 'Canapé deux places' } },
}
// for each order: its articles and how many
const ORDERS = [[['chair', 8], ['table', 4]], [['lamp', 12], ['sofa', 2], ['stool', 3]], [['shelf', 5], ['chair', 24], ['lamp', 4]], [['table', 1], ['chair', 6], ['shelf', 2]], [['shelf', 9], ['stool', 2], ['lamp', 6]]]
const WOOD = '#C98F55', DARK = '#8A5A2E', CLOTH = '#2F7F86', IRON = '#33454C'
const ART = {
  chair: `<path d="M19 8h26l-2 26H21z" fill="${WOOD}"/><path d="M24 13h16l-1 15H25z" fill="#F3EEE4"/><path d="M15 34h34v6H15z" fill="${DARK}"/><path d="M18 40h4l-2 18h-4zM42 40h4l2 18h-4z" fill="${WOOD}"/>`,
  table: `<ellipse cx="32" cy="20" rx="27" ry="7.500" fill="${WOOD}"/><path d="M5 20a27 7.500 0 0 0 54 0v3a27 7.500 0 0 1-54 0z" fill="${DARK}"/><path d="M29.500 30h5v18h-5z" fill="${IRON}"/><path d="M17 56c3-6 9-9 15-9s12 3 15 9z" fill="${IRON}"/>`,
  lamp: `<path d="M22 8h20l9 21H13z" fill="#F0B64A"/><path d="M30.500 29h3v23h-3z" fill="${IRON}"/><path d="M20 57c0-4 5-6 12-6s12 2 12 6z" fill="${IRON}"/>`,
  shelf: `<path d="M12 6h40v52H12z" fill="${DARK}"/><path d="M16 10h32v12H16zM16 26h32v12H16zM16 42h32v12H16z" fill="#F3EEE4"/><path d="M19 13h4v9h-4zM24 11.500h3v10.500h-3zM28 14h5v8h-5zM36 29h4v9h-4zM41 27.500h3.500v10.500H41zM19 45h9v9h-9z" fill="${CLOTH}"/><path d="M19 33h10v5H19z" fill="#F0B64A"/>`,
  stool: `<ellipse cx="32" cy="13" rx="17" ry="5" fill="${WOOD}"/><path d="M15 13a17 5 0 0 0 34 0v3a17 5 0 0 1-34 0z" fill="${DARK}"/><path d="M20 19h4l-5 39h-4zM40 19h4l5 39h-4z" fill="${IRON}"/><path d="M18 40h28v3.500H18z" fill="${IRON}"/>`,
  sofa: `<path d="M12 18a6 6 0 0 1 6-6h28a6 6 0 0 1 6 6v18H12z" fill="${CLOTH}"/><path d="M31 14h2v20h-2z" fill="#20626A"/><path d="M5 30a5 5 0 0 1 10 0v7h34v-7a5 5 0 0 1 10 0v18H5z" fill="#3C97A0"/><path d="M10 48h4v7h-4zM50 48h4v7h-4z" fill="${DARK}"/>`,
}
const TICK = '<svg class="tick" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.500l4.500 4.500L19 7.500"/></svg>', thing = k => `<svg class="art" viewBox="0 0 64 64" aria-hidden="true">${ART[k]}</svg>`
// the round: the streets, the way, and where each customer is, on a plan of 640 by 400 (the name is placed beside the stop: dx, dy, and which end of it, if not its middle)
const STREETS = 'M-10 126H650M-10 236H650M-10 330H650M86 60V410M236 60V410M356 60V410M498 60V410M-10 380L236 236 356 126 520 40M498 236L650 150', WAY = 'M40 330H86V236H236V126H356V236H498V330H610', STOPS = [[86, 236], [236, 126], [356, 126], [498, 236], [498, 330]], SIDE = [[22, 50], [-26, 11, 'end'], [8, -27], [0, -28], [-8, 48]]

export function apps(lang, { tell }) {
  const w = WORDS[lang] ?? WORDS.en, list = ORDERS.map(l => ({ items: l.map(([k, n]) => ({ k, n, on: false })), ready: false })); let sel = 0
  const pc = document.createElement('section'), laptop = document.createElement('section'); pc.className = 'shop orders'; laptop.className = 'shop round'; pc.setAttribute('aria-label', w.pc); laptop.setAttribute('aria-label', w.laptop)
  pc.innerHTML = `<header><h4>${w.orders}</h4><p class="sum"></p></header><div class="list">${list.map((o, i) => `<button type="button" data-i="${i}"><b>${w.who[i]}</b><span>${w.items(o.items.reduce((a, x) => a + x.n, 0))}</span>${TICK}</button>`).join('')}</div><div class="one"></div><i class="dark" aria-hidden="true"></i>`
  laptop.innerHTML = `<header><h4>${w.round}</h4><p class="sum"></p></header><svg viewBox="0 0 640 400" aria-hidden="true"><path class="streets" d="${STREETS}"/><path class="way" d="${WAY}"/><path class="gone" d="${WAY}" pathLength="100"/>${STOPS.map(([x, y], i) => `<g class="stop" transform="translate(${x} ${y})"><circle r="15"/><path d="M-6.500 .5l4.500 4.500 8.500-9.500"/><text x="${SIDE[i][0]}" y="${SIDE[i][1]}" text-anchor="${SIDE[i][2] ?? 'middle'}">${w.who[i]}</text></g>`).join('')}</svg><i class="dark" aria-hidden="true"></i>`
  const one = pc.querySelector('.one'), rows = [...pc.querySelectorAll('.list button')], stops = [...laptop.querySelectorAll('.stop')], sums = [pc, laptop].map(e => e.querySelector('.sum')), count = () => list.filter(o => o.ready).length
  const mark = () => {
    const n = count(), o = list[sel]; sums[0].textContent = w.of(n); sums[1].textContent = n === 5 ? w.full : w.stops(n); laptop.classList.toggle('full', n === 5)
    rows.forEach((b, i) => { b.setAttribute('aria-current', i === sel); b.classList.toggle('ready', list[i].ready) }); stops.forEach((g, i) => g.classList.toggle('ready', list[i].ready))
    one.querySelectorAll('.item').forEach((b, i) => b.setAttribute('aria-pressed', o.items[i].on)); one.classList.toggle('ready', o.ready); one.querySelector('.state').textContent = o.ready ? w.ready : w.todo; one.querySelector('.go').textContent = !o.ready ? w.done : n < 5 ? w.more : w.again
  }
  /** Another order on the right. */
  const open = i => { sel = i; one.innerHTML = `<h5>${w.who[i]}</h5><p class="state"></p><ul>${list[i].items.map((x, j) => `<li><button type="button" class="item" data-j="${j}" aria-pressed="false">${thing(x.k)}<span><b>${w.what[x.k]}</b><small>× ${x.n}</small></span>${TICK}</button></li>`).join('')}</ul><button type="button" class="go"></button>`; mark() }
  const tick = (j, on = !list[sel].items[j].on) => { const o = list[sel]; o.items[j].on = on; if (!on) o.ready = false; mark() }
  /** The large button: the order is ready; then the next one; after the last, the day begins again. Whoever is on the keyboard stays there. */
  const go = () => {
    const o = list[sel], mine = one.contains(document.activeElement); if (!o.ready) { o.ready = true; for (const x of o.items) x.on = true; mark(); return tell(w.who[sel]) }
    const i = list.findIndex(x => !x.ready); if (i < 0) reset(0); else open(i); if (mine) one.querySelector('.item').focus({ preventScroll: true })
  }
  const reset = ready => { list.forEach((o, i) => { o.ready = i < ready; for (const x of o.items) x.on = o.ready }); open(Math.min(ready, 4)) }
  pc.addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; if (b.dataset.i) open(+b.dataset.i); else if (b.dataset.j) tick(+b.dataset.j); else go() })
  const press = b => { if (!b) return; b.classList.add('pressed'); setTimeout(() => b.classList.remove('pressed'), 240) }
  return {
    w, els: [pc, laptop], count,
    /** The shop as the story begins: the first two orders are already prepared. */
    reset,
    /** The next thing somebody would do here; how long until the one after, in seconds. */
    next() {
      const o = list[sel]; if (o.ready && count() === 5) return 0; if (o.ready) { go(); press(rows[sel]); return 1.1 }
      const j = o.items.findIndex(x => !x.on); if (j >= 0) { press(one.querySelectorAll('.item')[j]); tick(j, true); return j === o.items.length - 1 ? .9 : .62 }
      press(one.querySelector('.go')); go(); return 1.5
    },
  }
}
