// The program one sells: a till on the office PC, the shelves of the same shop on the old laptop. One small grocery, invented. What goes into the
// basket leaves the shelf; a shelf that is nearly empty is ordered from the laptop.
export const WORDS = {
  en: { name: 'Basil Grocery', served: n => `${n} customers today`, basket: 'Basket', total: 'Total', pay: 'Take payment', paid: 'Paid', next: 'Next customer', out: 'Sold out', less: n => `Take out one: ${n}`, empty: 'Choose a product', shelf: 'Shelves', full: 'All in stock', low: n => n > 1 ? `${n} to order` : '1 to order', order: 'Order', ordered: n => `Order: ${n}`,
    pc: 'An office computer: a shop’s till', laptop: 'An old laptop: the shelves of the same shop', said: { paid: s => `Paid: ${s}.`, filled: n => `The shelf is full again: ${n}.`, less: (n, k) => `${n}: ${k} in the basket.` },
    goods: { bread: 'Bread', milk: 'Milk', coffee: 'Coffee', apples: 'Apples', cheese: 'Cheese', honey: 'Honey' } },
  fr: { name: 'Épicerie Basilic', served: n => `${n} clients aujourd’hui`, basket: 'Panier', total: 'Total', pay: 'Encaisser', paid: 'Payé', next: 'Client suivant', out: 'Épuisé', less: n => `En enlever un : ${n}`, empty: 'Choisissez un produit', shelf: 'Rayons', full: 'Tout est en rayon', low: n => `${n} à commander`, order: 'Commander', ordered: n => `Commander : ${n}`,
    pc: 'Un PC de bureau : la caisse d’une boutique', laptop: 'Un vieux portable : les rayons de la même boutique', said: { paid: s => `Payé : ${s}.`, filled: n => `Le rayon est de nouveau plein : ${n}.`, less: (n, k) => `${n} : ${k} dans le panier.` },
    goods: { bread: 'Pain', milk: 'Lait', coffee: 'Café', apples: 'Pommes', cheese: 'Fromage', honey: 'Miel' } },
}
const PRICE = { bread: 240, milk: 130, coffee: 590, apples: 320, cheese: 650, honey: 780 }, GOODS = Object.keys(PRICE), MOST = 4, START = { bread: 4, milk: 3, coffee: 4, apples: 2, cheese: 4, honey: 3 }
const ART = {
  bread: '<path d="M5 38c0-14 12-21 27-21s27 7 27 21c0 6-3 9-7 9H12c-4 0-7-3-7-9z" fill="#C98545"/><path d="M5 38c0 6 3 9 7 9h40c4 0 7-3 7-9 0 3-3 4-7 4H12c-4 0-7-1-7-4z" fill="#A2652E"/><path d="M18 22l6 11M29 19l6 12M40 20l6 11" stroke="#F0C48C" stroke-width="4" stroke-linecap="round"/>',
  milk: '<path d="M19 24h26v35H19z" fill="#E3EEF7"/><path d="M19 24l6-11h14l6 11z" fill="#9DBEE0"/><path d="M25 6h14v7H25z" fill="#6D97C6"/><path d="M19 36h26v13H19z" fill="#3F74B5"/><path d="M38 24h7v35h-7z" fill="#24476F" opacity=".16"/>',
  coffee: '<path d="M17 15h30l3 44H14z" fill="#6A4430"/><path d="M17 7h30v8H17z" fill="#432818"/><circle cx="32" cy="37" r="11" fill="#F0D9B0"/><ellipse cx="32" cy="37" rx="5" ry="7" fill="#6A4430" transform="rotate(28 32 37)"/><path d="M34.500 31.500c-4 3-1 7-5 11" fill="none" stroke="#F0D9B0" stroke-width="1.600"/>',
  apples: '<path d="M32 21c-5-6-21-5-21 12 0 14 10 26 16 26 2 0 3-1 5-1s3 1 5 1c6 0 16-12 16-26 0-17-16-18-21-12z" fill="#D3473F"/><path d="M19 27c-3 3-3 9-1 13" fill="none" stroke="#F19A8E" stroke-width="3.500" stroke-linecap="round"/><path d="M30.500 21c0-7 2-10 5-13l2.500 2c-3 3-4.500 6-4.500 11z" fill="#5C3B22"/><path d="M36 14c3-6 10-8 15-7-1 6-8 11-15 7z" fill="#5E9E4A"/>',
  cheese: '<path d="M5 39L43 14c9 2 16 11 16 21v4z" fill="#F6CF66"/><path d="M5 39h54v15H5z" fill="#E5AC35"/><ellipse cx="19" cy="46" rx="5" ry="3.600" fill="#C38717"/><ellipse cx="38" cy="48" rx="4" ry="3" fill="#C38717"/><ellipse cx="50" cy="44.500" rx="3" ry="2.300" fill="#C38717"/><ellipse cx="42" cy="28" rx="5" ry="3.600" fill="#E0AC3E"/>',
  honey: '<path d="M18 7h28v9H18z" fill="#7A4A21"/><path d="M17 16h30c4 4 6 8 6 13v21c0 6-4 9-9 9H20c-5 0-9-3-9-9V29c0-5 2-9 6-13z" fill="#F0A92B"/><path d="M11 31h42v16H11z" fill="#FFF3D6"/><path d="M32 33.500l5 3v5l-5 3-5-3v-5z" fill="#E0901A"/>',
}
const art = k => `<svg class="art" viewBox="0 0 64 64" aria-hidden="true">${ART[k]}</svg>`, TICK = '<svg class="tick" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.500l4.500 4.500L19 7.500"/></svg>'
// two customers, and one order in between
const STORY = [['add', 'milk'], ['add', 'milk'], ['add', 'coffee'], ['pay'], ['order', 'milk'], ['pay'], ['add', 'apples'], ['add', 'cheese'], ['add', 'bread'], ['pay']]

export function till(lang, { tell }) {
  const w = WORDS[lang] ?? WORDS.en, money = new Intl.NumberFormat(lang === 'fr' ? 'fr-FR' : 'en-IE', { style: 'currency', currency: 'EUR' }), price = n => money.format(n / 100); let left = {}, bag = {}, paid = false, served = 14, step = 0
  const pc = document.createElement('section'), laptop = document.createElement('section'); pc.className = 'shop till'; laptop.className = 'shop shelves'; pc.setAttribute('aria-label', w.pc); laptop.setAttribute('aria-label', w.laptop)
  pc.innerHTML = `<header><h4>${w.name}</h4><p class="sum"></p></header><div class="goods">${GOODS.map(k => `<button type="button" data-k="${k}">${art(k)}<b>${w.goods[k]}</b><span></span><i></i></button>`).join('')}</div>
<div class="basket"><h5>${w.basket}</h5><p class="none">${w.empty}</p><ul>${GOODS.map(k => `<li data-l="${k}"><button type="button" aria-label="${w.less(w.goods[k])}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 12h12"/></svg></button><b>${w.goods[k]}</b><i></i><span></span></li>`).join('')}</ul><p class="total"><span>${w.total}</span><b></b></p><p class="paid">${TICK}<span>${w.paid}</span></p><button type="button" class="go"></button></div>`
  laptop.innerHTML = `<header><h4>${w.shelf}</h4><p class="sum"></p></header><div class="racks">${GOODS.map(k => `<button type="button" data-o="${k}"><span class="row">${art(k).repeat(MOST)}</span><span class="named"></span></button>`).join('')}</div>`
  const tiles = [...pc.querySelectorAll('[data-k]')], lines = [...pc.querySelectorAll('[data-l]')], racks = [...laptop.querySelectorAll('[data-o]')], sums = [pc, laptop].map(e => e.querySelector('.sum')), go = pc.querySelector('.go'), box = pc.querySelector('.basket')
  const total = () => GOODS.reduce((a, k) => a + (bag[k] ?? 0) * PRICE[k], 0)
  const mark = () => {
    const sum = total(), low = GOODS.filter(k => left[k] <= 1).length; sums[0].textContent = w.served(served); sums[1].textContent = low ? w.low(low) : w.full; laptop.classList.toggle('low', low > 0); box.classList.toggle('done', paid); box.classList.toggle('bare', !sum)
    tiles.forEach((b, i) => { const k = GOODS[i], n = bag[k] ?? 0; b.querySelector('span').textContent = left[k] ? price(PRICE[k]) : w.out; b.querySelector('i').textContent = n || ''; b.classList.toggle('some', n > 0); b.setAttribute('aria-disabled', !left[k]) })
    lines.forEach((l, i) => { const k = GOODS[i], n = bag[k] ?? 0; l.hidden = !n; if (n) { l.querySelector('i').textContent = n > 1 ? `× ${n}` : ''; l.querySelector('span').textContent = price(n * PRICE[k]) } l.querySelector('button').disabled = paid })
    racks.forEach((b, i) => { const k = GOODS[i], few = left[k] <= 1; b.classList.toggle('few', few); b.classList.toggle('empty', !left[k]); b.disabled = !few; b.setAttribute('aria-label', few ? w.ordered(w.goods[k]) : w.goods[k]); b.querySelector('.named').textContent = few ? w.order : w.goods[k]; b.querySelectorAll('.art').forEach((a, j) => a.classList.toggle('off', j >= left[k])) })
    pc.querySelector('.total b').textContent = price(sum); go.textContent = paid ? w.next : w.pay; go.disabled = !sum
  }
  const clear = () => { bag = {}; paid = false; for (const k of GOODS) if (!left[k]) left[k] = MOST }
  const add = k => { if (paid) clear(); if (!left[k]) return; left[k]--; bag[k] = (bag[k] ?? 0) + 1; mark() }
  const less = k => { if (paid || !bag[k]) return; left[k] = Math.min(MOST, left[k] + 1); bag[k]--; mark(); if (!bag[k]) tiles[GOODS.indexOf(k)].focus({ preventScroll: true }); tell(w.said.less(w.goods[k], bag[k])) }
  /** The large button: the customer pays, then the next one comes. */
  const pay = () => { if (paid) { const on = go === document.activeElement; clear(); mark(); if (on) tiles[0].focus({ preventScroll: true }); return } if (!total()) return; paid = true; served++; mark(); tell(w.said.paid(price(total()))) }
  const order = k => { const b = racks[GOODS.indexOf(k)], on = b === document.activeElement; left[k] = MOST; mark(); if (on) (racks.find(x => !x.disabled) ?? (go.disabled ? tiles[0] : go)).focus({ preventScroll: true }); tell(w.said.filled(w.goods[k])) }
  pc.addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; if (b.dataset.k) add(b.dataset.k); else if (b === go) pay(); else less(b.parentNode.dataset.l) })
  laptop.addEventListener('click', e => { const b = e.target.closest('button'); if (b) order(b.dataset.o) })
  const press = b => { b.classList.add('pressed'); setTimeout(() => b.classList.remove('pressed'), 240) }
  return {
    els: [pc, laptop], glow: ['#EFD9AE', '#E3C592'],
    /** The till as the story begins: the first thing is in the basket. */
    reset() { left = { ...START, bread: 3 }; bag = { bread: 1 }; paid = false; served = 14; step = 0; mark() },
    next() {
      const [what, k] = STORY[step++] ?? []; if (!what) return 0
      if (what === 'add') { press(tiles[GOODS.indexOf(k)]); add(k); return .8 }
      if (what === 'order') { press(racks[GOODS.indexOf(k)]); order(k); return 1.3 }
      press(go); if (paid) { clear(); mark(); return .9 } pay(); return 1.4
    },
  }
}
