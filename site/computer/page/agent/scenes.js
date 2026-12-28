// The four pages the agent looks at. Each is a true small page: what one presses in it happens, for the visitor as for the agent.
//   scene(t) → { html, mount(page, changed), goals: [{ go(a), look() → { ok, say } }], text() → the note, turn() → what is asked, approve?() }
// `a` is the agent's hand (agent.js): go, press, type, drag, sweep, ring, each.

// ---- a water lily: its leaf seen from above, its flower from the side
const PETAL = 'M0 0C-13.800-14.300-12.700-34.300 0-47.700C12.700-34.300 13.800-14.300 0 0Z', at = (turns, fill) => turns.map(a => `<path fill="${fill}" transform="rotate(${a})" d="${PETAL}"/>`).join('')
export const lily = ([back, front, heart, leaf, vein]) => `<svg viewBox="0 0 200 132" aria-hidden="true"><path fill="${leaf}" d="M100 86L128 126C62 138 8 118 8 90C8 62 50 48 100 48S192 62 192 90C192 106 174 118 150 123Z"/><path fill="none" stroke="${vein}" stroke-width="2.200" stroke-linecap="round" d="M88 84L34 66M84 89L22 92M86 95L48 116M112 84L164 66M116 88L178 88M100 78V56"/><g transform="translate(100 88) scale(1.300)">${at([-72, -44, -15, 15, 44, 72], back)}${at([-56, -28, 0, 28, 56], front)}<ellipse cy="-5" rx="11" ry="7" fill="${heart}"/></g></svg>`
const COLOURS = [['#DD5F92', '#F78BB6', '#FFD25A', '#3E9C6A', '#2A7D52'], ['#EFA21F', '#FFC93C', '#B65A12', '#2F8C74', '#1F6E5A'], ['#C9DDE8', '#FFFFFF', '#FFD25A', '#4DA35A', '#358244'], ['#3E63D8', '#7C9BFF', '#FFD25A', '#3A9A7E', '#267A62']]
const plain = s => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()

function shop(t) {
  let user = false, query = '', own = false, bag = [0, 0, 0, 0], open = false, form = false, page, $
  const found = () => t.list.map(([n], i) => i).filter(i => plain(t.list[i][0]).includes(plain(query.trim()))), count = () => bag.reduce((a, b) => a + b, 0), due = () => bag.reduce((a, n, i) => a + n * t.list[i][1], 0)
  function draw() {
    const now = found(); page.dataset.found = now.length; page.classList.toggle('cart-open', open)
    page.querySelectorAll('.shop-pond>li').forEach((l, i) => { const on = now.includes(i); l.classList.toggle('away', !on); l.inert = !on }); $('.shop-none').hidden = !!now.length
    $('.shop-in').textContent = user ? t.hello : t.sign; $('.shop-in').setAttribute('aria-expanded', form); $('.shop-in').title = user ? t.out : ''; $('.shop-sign').hidden = !form
    $('.shop-bag b').textContent = count(); $('.shop-bag').setAttribute('aria-label', t.items(count())); $('.shop-bag').setAttribute('aria-expanded', open); $('.shop-cart').hidden = !open
    page.querySelectorAll('.shop-cart li').forEach((l, i) => { l.hidden = !bag[i]; l.querySelector('output').textContent = bag[i] })
  }
  const enter = () => { user = true; form = false; draw() }
  return {
    html: `<div class="shop"><div class="shop-top"><b>${t.name}</b><label class="shop-find"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.300 15.300 20 20"/></svg><input type="text" placeholder="${t.find}" aria-label="${t.find}" autocomplete="off" spellcheck="false"></label><button type="button" class="shop-in"></button><button type="button" class="shop-bag"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 8h14l-1 12H6zM9 8V7a3 3 0 0 1 6 0v1"/></svg><b></b></button></div>
      <ul class="shop-pond">${t.list.map(([n, v], i) => `<li>${lily(COLOURS[i])}<p>${n}</p><p><b>${t.price(v)}</b><button type="button" data-i="${i}" aria-label="${t.add}, ${n}">${t.add}</button></p></li>`).join('')}</ul><p class="shop-none" hidden>${t.none}</p>
      <div class="shop-sign" hidden><label>${t.mail}<input type="text" inputmode="email" autocomplete="off" spellcheck="false" data-1p-ignore></label><button type="button">${t.enter}</button></div>
      <div class="shop-cart" hidden><b>${t.cart}</b><ul>${t.list.map(([n, v], i) => `<li hidden>${lily(COLOURS[i])}<span>${n}<small>${t.price(v)}</small></span><span class="shop-many"><button type="button" data-less="${i}" aria-label="${t.less}">−</button><output></output><button type="button" data-more="${i}" aria-label="${t.more}">+</button></span></li>`).join('')}</ul><p class="shop-total">${t.total}<b>${t.price(0)}</b></p></div></div>`,
    mount(host) {
      page = host.querySelector('.shop'); $ = s => page.querySelector(s)
      page.addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; const { i, less, more } = b.dataset
        if (i) { bag[i]++; open = true } else if (more) bag[more]++; else if (less) { bag[less]--; open = count() > 0 }
        else if (b.matches('.shop-in')) { if (user) user = false; else form = !form } else if (b.matches('.shop-bag')) open = !open && count() > 0; else if (b.closest('.shop-sign')) return enter()
        draw() })
      $('.shop-find input').addEventListener('input', e => { query = e.target.value; own = e.isTrusted && !!query.trim(); draw() }); $('.shop-sign input').addEventListener('keydown', e => { if (e.key === 'Enter') enter() }); draw()
    },
    goals: [
      { async go(a) { if (user) return a.go($('.shop-in')); if (!form) await a.press($('.shop-in')); await a.type($('.shop-sign input'), t.test); await a.press($('.shop-sign button')) }, look: () => ({ ok: user, say: t.signed }) },
      { async go(a) { const f = $('.shop-find input'); if (own || plain(query.trim()) === plain(t.word)) return a.go(f, .4); // (a word of the visitor's stays)
         await a.type(f, t.word); await a.each(420) }, look: () => ({ ok: own || found().length > 0, say: t.found(found().length, own ? query.trim() : t.word) }) },
      { async go(a) { if (!count() && !found().length) { const f = $('.shop-find input'); await a.go(f, .4); f.value = ''; f.dispatchEvent(new Event('input', { bubbles: true })); await a.each(420) } if (!count()) await a.press($(`[data-i="${found()[0] ?? 1}"]`)); else if (!open) await a.press($('.shop-bag')); await a.each(380); await a.go($('.shop-total'), .4, .72); a.ring($('.shop-total')) }, look: () => ({ ok: false, say: t.wrong(count(), due()) }) },
    ],
    turn: () => t.turn, text: () => t.text(count(), due()),
  }
}

function stock(t) {
  const ALL = 48; let n = 36, page, $, boxes
  const draw = () => { boxes.forEach((b, i) => { b.className = i < n ? 'in' : '' }); $('output').textContent = n; $('.depot-shelf').setAttribute('aria-label', t.shelf(n, ALL)); $('input').style.setProperty('--full', n / ALL) }
  return {
    html: `<div class="depot"><p class="depot-order"><b>${ALL}</b><span>${t.what}<br>${t.asked}</span></p><div class="depot-shelf" role="img">${'<i></i>'.repeat(ALL)}</div><label class="depot-in"><span>${t.label}</span><input type="range" min="0" max="${ALL}" value="${n}"><output></output></label></div>`,
    mount(host) { page = host.querySelector('.depot'); $ = s => page.querySelector(s); boxes = [...page.querySelectorAll('.depot-shelf i')]; $('input').addEventListener('input', e => { n = +e.target.value; draw() }); draw() },
    goals: [
      { go: a => a.go($('.depot-order b'), .5, .86), look: () => ({ ok: true, say: t.first }) },
      { async go(a) { draw(); if (n) await a.sweep(boxes.slice(0, n), b => b.classList.add('counted')) }, look: () => ({ ok: true, say: t.count(n) }) },
      { async go(a) { if (n < ALL) { await a.go(boxes[Math.round((n + ALL - 1) / 2)]); boxes.slice(n).forEach(b => b.classList.add('gone')) } }, look: () => ({ ok: n >= ALL, say: t.gap(ALL - n) }) },
    ],
    turn: () => t.turn(ALL - n), text: () => t.text(n, ALL),
  }
}

function web(t, lang) {
  let page, $, said = ''
  const draw = () => { const f = $('figure'); f.classList.toggle('told', !!said); $('svg.view').setAttribute('aria-label', said || t.bare); $('figcaption').innerHTML = ''; if (said) $('figcaption').append(Object.assign(document.createElement('b'), { textContent: t.written }), ' ' + said) }
  return {
    html: `<div class="note-page" lang="${lang}"><div class="note-words"><p class="note-site">${t.site}</p><p class="note-title" role="heading" aria-level="3">${t.title}</p>${t.parts.map(([a, b]) => `<p class="note-part" role="heading" aria-level="4">${a}</p><p>${b}</p>`).join('')}</div>
      <figure><svg class="view" role="img" viewBox="0 0 360 340" preserveAspectRatio="xMidYMax slice"><path fill="#FFB199" d="M0 0H360V340H0z"/><circle cx="262" cy="128" r="58" fill="#FFE08A"/><path fill="#1F7F86" d="M0 170H360V340H0z"/><path fill="none" stroke="#FFE08A" stroke-width="6" stroke-linecap="round" d="M222 190H304M236 208H290M250 226H276"/><path fill="#17636B" d="M0 170C70 146 130 158 190 170Z"/><g transform="translate(18 176) scale(1.250)">${lily(COLOURS[0]).replace(/<\/?svg[^>]*>/g, '')}</g></svg><figcaption></figcaption></figure></div>`,
    mount(host) { page = host.querySelector('.note-page'); $ = s => page.querySelector(s); draw() },
    goals: [
      { go: a => a.go($('.note-site'), .9, .9), look: () => ({ ok: page.lang === lang, say: t.language }) },
      { async go(a) { await a.go($('.note-title'), .6, .8); for (const p of page.querySelectorAll('.note-part')) await a.go(p, .22, .8) }, look: () => ({ ok: true, say: t.heads(1, page.querySelectorAll('[aria-level="4"]').length) }) },
      { async go(a) { await a.go($('figure'), .58, .52); if (!said) a.ring($('figure')) }, look: () => ({ ok: !!said, say: said ? t.has : t.miss }) },
    ],
    turn: () => t.turn, text: () => t.text(), approve(words) { said = words; draw() },
  }
}

// what each one is about, seen at once: an album that stays grey, a button too narrow for its words
const ART = [() => `<span class="desk-album" aria-hidden="true">${'<i></i>'.repeat(8)}</span>`, t => `<span class="desk-phone" aria-hidden="true"><i>${t.cut}</i></span>`]
function support(t) {
  const RIGHT = [0, 1], where = [-1, -1], mine = [true, true]; let page, $
  const slip = i => page.querySelector(`[data-slip="${i}"]`), place = i => page.querySelector(`[data-place="${i}"]`)
  const draw = () => t.list.forEach(([who, what], i) => { const s = slip(i), to = place(where[i]); if (s.parentElement !== to) to.append(s); s.setAttribute('aria-label', t.move(`${who}. ${what}`, where[i] < 0 ? t.inbox : t.teams[where[i]])) })
  return {
    html: `<div class="desk"><div class="desk-in" data-place="-1"><b>${t.inbox}</b>${t.list.map(([who, what], i) => `<button type="button" class="desk-slip s${i}" data-slip="${i}"><b>${who}</b>${what}${ART[i](t)}</button>`).join('')}</div>${t.teams.map((n, i) => `<div class="desk-team t${i}" data-place="${i}"><b>${n}</b></div>`).join('')}</div>`,
    mount(host) { page = host.querySelector('.desk'); $ = s => page.querySelector(s); page.addEventListener('click', e => { const b = e.target.closest('[data-slip]'); if (!b) return; const i = +b.dataset.slip, had = document.activeElement === b; where[i] = (where[i] + 1) % 2; mine[i] = false; draw(); if (had) b.focus() }); draw() },
    goals: t.list.map((_, i) => ({ async go(a) { if (where[i] >= 0) return a.go(slip(i), .5, .7); await a.drag(slip(i), place(RIGHT[i]), () => { where[i] = RIGHT[i]; mine[i] = true; draw() }) }, look: () => ({ ok: true, say: t.sorted(t.teams[where[i]], mine[i]) }) })),
    turn: () => t.turn, text: () => t.text(t.teams[Math.max(0, where[0])]),
  }
}
export const SCENES = { shop, stock, web, support }
