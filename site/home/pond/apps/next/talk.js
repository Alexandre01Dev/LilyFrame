// The chat, on the telephone (talk.NOTES.md)
import { $, $$, sin, cos, min, max, round, atan2, clamp, line, face, flower, hand, glide } from '../tools.js'

// the drawings
const S = .925, SIX = [0, 1, 2, 3, 4, 5]
const at = (a, r) => [cos(a) * r, sin(a) * r], way = i => (i > 3 ? i - 6 : i) * S - .6, rest = (i, out) => at(way(i), i ? 2 : out), seat = (i, x, y) => `translate(${x} ${y}) rotate(${way(i) * 57.3})`
const pad = out => SIX.map(i => `<g class="slice" transform="${seat(i, ...rest(i, out))}"><path fill="#138A7A" transform="scale(1 ${i === 4 ? -1 : 1})" d="M0 0L67-33Q70-35 71-32A78 78 0 0 1 ${i > 2 && i < 5 ? '77 10Q70 35 46 23' : '71 32Q70 35 67 33'}Z"/><path class="veins" d="M12 0H66M12-4L62-20M12 4L62 20"/>${i ? `<circle cx="${54 - i}" cy="${i % 2 * 21 - 9}" r="5" fill="#CFF1F5"/>` : `<g transform="translate(34 0)">${flower}</g>`}${hand(i)}</g>`).join('')
const ART = {
  pad: `<g transform="translate(50 50) scale(.4)"><circle r="88" fill="#D5F1EC"/>${pad(2)}</g>`,
  flower: `<g transform="translate(50 50) scale(1.5)">${flower}</g>`,
  fly: '<path fill="#33305C" d="M26 35l3-3l21 21l21-21l3 3l-24 24zM40 36a10 10 0 0 1 20 0v30a10 10 0 0 1-20 0z"/><path fill="#D9F3FF" d="M40 52Q16 52 17 72Q36 82 40 66zM60 52Q84 52 83 72Q64 82 60 66z"/><path fill="#EF4A31" d="M38 33a5 5 0 0 1 10 0a5 6 0 0 1-10 0zM52 33a5 5 0 0 1 10 0a5 6 0 0 1-10 0z"/>',
  drop: '<path fill="#6CC5E8" d="M50 14Q77 50 77 64A27 27 0 0 1 23 64Q23 50 50 14Z"/><path fill="#fff" d="M33 62Q35 79 51 82Q36 85 31 74Q29 67 33 62Z"/>',
  heart: '<path fill="#EF4A31" d="M50 82L19 51A19 19 0 0 1 46 25L50 29L54 25A19 19 0 0 1 81 51Z"/>',
}, GIFTS = Object.keys(ART).slice(0, 4), INKS = ['#0A6A3E', '#2355C4', '#5B49E6', '#C8351F']
const SHOTS = { pad: `<g transform="translate(140 112) scale(1.32)"><circle class="ring" r="92"/><circle class="ring" r="108"/><g>${pad(17)}<path class="dew"/><path class="dew"/></g></g>`, fly: `<g transform="translate(58 -2) scale(1.84)">${ART.fly}</g>` }

// the evening
const STORY = { lily: '18:56 lily,18:57 you,19:08 lily pad,19:09 you', moss: '18:41 moss,18:44 you,18:45 moss', mint: '18:50 you,18:58 mint,18:59 mint fly', pad: '17:58 lily,18:02 mint,18:03 dew' }
const KNOW = ['fly|flie|bug|mouche', 'dessert|flower|fleur', 'missing|manque', 'dew|drop|drink|rosée|goutte|soif', 'moss|cushion|seat|mousse|coussin|place', 'pad|slice|hungry|nénuphar|part|faim', 'where|où', 'when|time|quand|heure', 'thank|merci', 'hello|hi|hey|bonsoir|bonjour|salut|coucou'].map(k => RegExp(`(?<!\\p{L})(${k})s?(?!\\p{L})`, 'iu'))

const safe = s => s.replace(/[&<"]/g, c => `&#${c.charCodeAt()};`).replace(/ (?=[?!:;])/g, '\u00a0'), plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').replace(/\s/g, ' ').toLowerCase()
const art = k => ART[k] ? `<svg class="face" viewBox="0 0 100 100" aria-hidden="true">${ART[k]}</svg>` : face(k), friend = who => `<i>${art(who)}</i>`, shot = (k, box) => `<svg class="shot ${k}" viewBox="${box}">${SHOTS[k]}</svg>`
const press = (does, inside, name = '', more = '') => `<button type="button" class="${does.split(' ')[0]}" data-do="${does}" aria-label="${name}" ${more}>${inside}</button>`, CROSS = line('<path d="M6 6L18 18M18 6L6 18"/>')

export default {
  id: 'talk', device: 'phone', near: 1, small: [252, 252], glow: '#17B26A', name: { en: 'Messages', fr: 'Messages' },
  words: {
    en: {
      write: 'Write to ', send: 'Send', list: 'Conversations', find: 'Search', none: 'Nobody said that.', date: 'Today', you: 'You', draw: 'Drawings', look: 'See the picture', answer: 'Answer', shut: 'Close', play: 'Play', night: 'Night', ink: ['My bubbles', 'Green', 'Blue', 'Violet', 'Red'],
      pad: 'Lily pad', drop: 'Drop', fly: 'Fly', flower: 'Flower', heart: 'Heart', take: ['Another one is on its way', 'The last one?', 'Take a slice'],
      people: [
        ['Lily', 'by the water', ['Lily pad ordered.', 'How many slices?', 'It’s here!', 'There’s a slice missing.'], ['See you in a bit, then.', '~Third reed on the left. Don’t ring. Jump.', 'Ha! Of course.']],
        ['Moss', 'on the bus', ['~Save me the slice with the flower. I’m almost there.', 'It’s taken.', 'Who by?'], ['You took it.', 'Fine. Two slices, then.']],
        ['Mint', 'three hops away', ['What are you bringing?', 'Guess.', 'Fresh this morning.'], ['Lily doesn’t know yet.', 'See you in a bit!']],
        ['Everyone', 'five frogs', ['Shall we order a lily pad?', 'A big one.', 'I’m hopping over.'], ['One slice each.', 'Who took the flower?'], 'Write to everyone']],
      know: ['No bugs on my slice.', 'The flower is taken.', 'They all come like that.', 'Dew is on it.', 'Moss is sitting there.', 'Help yourself.', 'Third reed on the left.', 'It’s already here.', 'Any time.', 'Ribbit!'],
    },
    fr: {
      write: 'Écrire à ', send: 'Envoyer', list: 'Conversations', find: 'Chercher', none: 'Personne n’a dit ça.', date: 'Aujourd’hui', you: 'Vous', draw: 'Dessins', look: 'Voir la photo', answer: 'Répondre', shut: 'Fermer', play: 'Écouter', night: 'Nuit', ink: ['Mes bulles', 'Vert', 'Bleu', 'Violet', 'Rouge'],
      pad: 'Nénuphar', drop: 'Goutte', fly: 'Mouche', flower: 'Fleur', heart: 'Cœur', take: ['Un autre est en route', 'La dernière ?', 'Prendre une part'],
      people: [
        ['Lily', 'au bord de l’eau', ['Nénuphar commandé.', 'En combien de parts ?', 'Il est arrivé !', 'Il manque une part.'], ['À tout de suite, alors.', '~Troisième roseau à gauche. Ne sonne pas. Saute.', 'Ha ! Bien sûr.']],
        ['Moss', 'dans le bus', ['~Gardez-moi la part avec la fleur. J’arrive.', 'Elle est prise.', 'Par qui ?'], ['C’est toi qui l’as prise.', 'Bon. Deux parts, alors.']],
        ['Mint', 'à trois sauts d’ici', ['Tu apportes quoi ?', 'Devine.', 'Toutes fraîches.'], ['Lily n’est pas au courant.', 'À tout de suite !']],
        ['Tout le monde', 'cinq grenouilles', ['On commande un nénuphar ?', 'Un grand.', 'J’arrive en sautant.'], ['Une part chacun.', 'Qui a pris la fleur ?'], 'Écrire à tout le monde']],
      know: ['Pas de mouches sur ma part.', 'La fleur est prise.', 'Ils sont tous comme ça.', 'Dew s’en occupe.', 'C’est la place de Moss.', 'Sers-toi.', 'Troisième roseau à gauche.', 'Il est déjà là.', 'Avec plaisir.', 'Coâ !'],
    },
  },
  html: (t, name) => `<i class="wash" data-key="box"></i><div class="room"><header>${press('about', '')}${press('list', '')}</header><div class="thread" role="log" tabindex="0" data-walk="li:not([inert]) .touch"><p class="date">${t.date}</p><ol></ol></div><div class="foot"><p class="note"><span></span>${press('drop', CROSS, t.shut)}</p><form><input autocomplete="off" maxlength="200" enterkeyhint="send">${press('draw', line('<path d="M12 5V19M5 12H19"/>'), t.draw)}<button class="send" aria-label="${t.send}">${line('<path d="M12 19V5.5M5.5 12L12 5.5L18.5 12"/>')}</button></form><p class="gifts" data-walk>${GIFTS.map(k => press('give ' + k, friend(k), t[k])).join('')}</p></div></div>
<nav aria-label="${name}"><h2>${name}</h2><input placeholder="${t.find}"><div class="rows" data-walk></div></nav><section class="sheet" role="dialog" aria-label="${t.ink[0]}">${press('shut', CROSS, t.shut)}<h2>${t.ink[0]}</h2><p class="inks" role="radiogroup" data-walk>${INKS.map((c, i) => press('ink ' + i, '', t.ink[i + 1], `role="radio" style="--c:${c}"`)).join('')}</p>${press('night', t.night, '', 'role="switch"')}</section><div class="view"></div>`,

  mount(e, changed, t) {
    const [room, thread, said, form, input, gifts, nav, find, sheet, view] = ['.room', '.thread', 'ol', 'form', 'form input', '.gifts', 'nav', 'nav input', '.sheet', '.view'].map(s => $(s, e)), over = { list: nav, about: sheet, look: view }, names = { you: t.you, dew: 'Dew' }, set = { ink: 0, night: false }, late = []
    const say = (who, text, more) => ({ who, voice: text[0] === '~', text: safe(text.replace(/^~/, '')), at: '19:10', ...more }), aim = n => n?.focus({ preventScroll: true }), later = (ms, f) => setTimeout(() => { live ? f() : late.push(f) }, ms)
    const all = Object.keys(STORY).map((who, i) => { const [name, place, texts, next, write = t.write + name] = t.people[i]; names[who] = name; return { who, name, place, next, write, n: 0, fresh: [0, 0, 2, 1][i], said: STORY[who].split(',').map((s, j) => { const [at, who, pic] = s.split(' '); return say(who, texts[j], { at, pic, key: !i && j > 1 }) }) } })
    let on = 0, met = 0, up = '', last, open = null, to = null, play = null, small = true, live = false, from = null, whole, plate = []

    // a message
    const row = m => {
      const li = m.li = document.createElement('li'), { who, text, pic, key, voice, draw } = m, me = who === 'you', now = m === open; li.m = m; li.inert = on && key; li.className = `${me ? 'me' : ''} ${key ? 'key' : ''} ${m.mark ? 'marked' : ''}`
      li.innerHTML = `${on > 2 && !me && !key ? friend(who) : ''}<div class="${draw ? 'bare' : pic || voice ? 'bubble seen' : 'bubble'}"${key ? ' data-key' : ''}>${m.to ? `<p class="quote"><b>${names[m.to.who]}</b> ${m.to.text}</p>` : ''}${pic ? press('look', shot(pic, '0 0 300 180'), t.look) : ''}${voice ? `<div class="told">${press('play', '', t.play)}<div class="voice" role="slider" tabindex="0" aria-label="${t.play}"><svg class="bars" viewBox="0 0 114 40"><path/><path/></svg></div><em></em></div>` : ''}${press('touch', draw ? art(draw) : voice ? text.replace(/[^ ]+/g, '<u>$&</u>') : text, `${names[who]}: ${text}`, `tabindex="-1" aria-expanded="${now}"`)}${m.mark ? `<i class="mark">${friend(m.mark)}</i>` : ''}</div>`
        + (now ? `<time>${m.at}</time><p class="acts" data-walk>${me ? '' : ['heart', 'pad', 'fly'].map(k => press('stamp ' + k, friend(k), t[k])).join('')}${press('answer', t.answer)}</p>` : ''); if (voice) sound(m); return li
    }
    // a voice
    const sound = m => {
      const { li, text, p = 0 } = m, long = text.length + 1, v = $('.voice', li); let n = 0; v.ariaValueNow = p * 100 | 0
      $$('path', v).forEach((b, k) => { let d = ''; for (let j = 0; j < 26 * (k ? p : 1); j++) { const c = text[j * long / 26 | 0], h = c === ' ' ? 3 : 8 + c.charCodeAt() * 7 % 23; d += `M${j * 4.4 + 2} ${20 - h / 2}v${h}` } b.setAttribute('d', d) })
      $$('u', li).forEach(u => { u.className = p && n < p * long ? 'on' : ''; n += u.textContent.length + 1 }); $('em', li).textContent = v.ariaValueText = `0:0${Math.ceil(long / 10 * (1 - p))}`; $('.play', li).innerHTML = line(m === play ? '<path d="M8.5 6V18M15.5 6V18"/>' : '<path fill="currentColor" d="M9 6.5V17.5L18 12Z"/>')
    }
    const down = () => { thread.scrollTop = 1e6; changed() }, put = m => { const li = row(m); li.className += ' new'; said.append(li); down(); later(300, changed); return li }, redo = m => { m.li.replaceWith(row(m)); changed() }
    const touch = m => { const was = open; open = m === open ? null : m; for (const n of [was, open]) if (n) redo(n); const { li } = m, y = said.offsetTop + li.offsetTop - 14; aim($('.touch', li)); thread.scrollTop = clamp(thread.scrollTop, y + li.offsetHeight + 34 - thread.clientHeight, y) }

    // the conversation
    const draw = () => { const p = all[on]; open = null; said.replaceChildren(...[...p.said, ...on ? all[0].said.slice(2, 4) : []].map(row)); if (p.busy) wait(p.busy); tell(); down() }, wait = who => { const li = put({ who, text: '<u></u><u></u><u></u>' }); li.className += ' wait'; li.inert = true }
    const tell = () => {
      const p = all[on], q = plain(safe(find.value.trim())), news = all.reduce((s, q) => s + q.fresh, 0), others = $('.list', e); e.style.setProperty('--mine', INKS[set.ink]); e.classList.toggle('night', set.night)
      $('.about', e).innerHTML = `${friend(p.who)}<span><b>${p.name}</b><em>${p.place}</em></span>`; others.innerHTML = all.filter(q => q !== p).map(q => friend(q.who)).join('') + (news ? `<u>${news}</u>` : ''); others.ariaLabel = `${t.list} (${news})`; input.placeholder = input.ariaLabel = p.write
      for (const b of $$('button[role]', sheet)) { const [k, n] = b.dataset.do.split(' '), yes = n ? set[k] == n : set[k]; b.ariaChecked = yes; b.tabIndex = yes || !n ? 0 : -1 }
      $('.rows', nav).innerHTML = all.flatMap((p, i) => (q ? p.said.filter(m => plain(names[m.who] + ' ' + m.text).includes(q)) : p.said.slice(-1)).map(m => press(`with ${i} ${q && p.said.indexOf(m)}`, `${friend(p.who)}<span><b>${p.name}</b><em>${m.text}</em></span>${!q && p.fresh ? `<u>${p.fresh}</u>` : ''}`))).join('') || t.none; changed()
    }

    // what opens over it
    const lay = v => { if (v && !up) last = document.activeElement; up = e.dataset.up = v; room.inert = !!v; for (const k in over) over[k].inert = k !== v; aim(v ? $('button', over[v]) : last); changed(); later(300, changed) }
    const cite = m => { to = m; e.classList.toggle('cites', !!m); if (m) { $('.note span', e).innerHTML = `<b>${names[m.who]}</b> ${m.text}`; aim(input) } down() }, draws = v => { e.classList.toggle('draws', v); gifts.inert = !v; down() }
    // the picture
    const look = (m, next) => {
      const cut = m.pic === 'pad'; whole = m; plate = cut ? SIX.map(i => rest(i, 17)) : []; view.innerHTML = `${shot(m.pic, '26 -144 248 512.5')}<b>${m.text}</b><em>${names[m.who]}, ${m.at}</em>${cut ? press('take', '') : ''}${press('shut', CROSS, t.shut)}`; lay('look'); if (cut) drag(0, ...plate[0])
      if (next) glide([-300], [0], 1500, ([x]) => { $('g g', view).setAttribute('transform', `rotate(${x / 3}) translate(${x})`); changed() })
    }
    const here = i => plate.at(i % 6) && !plate.at(i % 6).gone, drag = (i, ...p) => {
      Object.assign(plate[i], p); $$('.slice', view)[i].setAttribute('transform', seat(i, ...p)); let d = ''; const left = plate.filter(p => !p.gone).length, b = $('.take', view); b.textContent = t.take[min(left, 2)]; b.ariaDisabled = !left
      plate.forEach(([x, y], i) => { const far = Math.hypot(x, y); if (far > 4 && far < 62) for (const s of [-1, 1]) if (i + s / 2 !== 3.5 && here(i + s)) for (const r of [21, 38, 55]) d += `M${at(way(i) + s * S / 2, r)}q${x / 2} ${y / 2 + far / 5} ${x} ${y}` }); for (const n of $$('.dew', view)) n.setAttribute('d', d); changed()
    }
    const eat = i => {
      if (!here(i)) return; const p = plate[i], far = Math.hypot(...p), pull = (r, ms) => later(ms, () => glide([...p], at(far > 25 ? atan2(p[1], p[0]) : way(i), r), 500, q => { if (plate[i] === p) drag(i, ...q) }))
      p.gone = true; drag(i, ...p); $$('.slice', view)[i].classList.add('held'); pull(max(45, far), 240); pull(330, 780); if (plate.every(p => p.gone)) later(1900, () => { if (up === 'look') look(whole, 1) })
    }

    // the loop
    let frame = 0, then = 0; const run = () => { if (!frame && live && play) frame = requestAnimationFrame(tick) }
    const tick = t => { const h = t - then; frame = 0; if (h > 31) { then = t; const m = play; if (m) { m.p = min(1, (m.p ?? 0) + min(80, h) / 100 / m.text.length); if (m.p === 1) play = null; sound(m); changed() } } run() }

    // one writes, they answer
    const reply = (p, who, word) => { p.busy = who; later(700, () => { if (p === all[on] && !$('.wait', said)) wait(who); later(1500, () => { const m = say(who, word()); p.busy = 0; p.said.push(m); if (p === all[on]) { $('.wait', said)?.remove(); put(m) } if (p !== all[on] || small || up === 'list') p.fresh++; tell() }) }) }
    const send = (text, draw) => {
      const p = all[on], m = say('you', text, { to, voice: false, draw }), who = on > 2 ? all[p.said.length % 3].who : p.who; if (open) touch(open); cite(null); p.said.push(m); put(m); tell(); if (draw === GIFTS[on]) later(800, () => { m.mark = 'heart'; redo(m); down() })
      if (!p.busy) reply(p, who, () => { const asked = p.said.findLast(m => m.who === 'you').text; return t.know[KNOW.findIndex((k, i) => k.test(asked) && (i || who !== 'mint'))] ?? p.next[p.n++ % p.next.length] })
    }

    // the hand and the keys
    const back = () => { if (up) lay(''); else if (to) cite(null); else if (!gifts.inert) draws(false); else if (open) touch(open); else return false; return true }
    const seek = (m, p) => { m.p = clamp(p, 0, .999); sound(m); changed() }, spot = v => { const W = view.clientWidth, H = view.clientHeight, s = min(W / 248, H / 512.5); return [((v.offsetX - W / 2) / s + 10) / 1.32, (v.offsetY - H / 2) / s / 1.32] }
    const hold = v => { if (from.m) return seek(from.m, v.offsetX / 114); const [x, y] = spot(v), a = x - from.x, b = y - from.y; from.far = Math.hypot(a, b); drag(from.i, from.p[0] + a, from.p[1] + b) }
    const DO = {
      touch, look, shut: back, about: () => lay('about'), list: () => { find.value = ''; tell(); lay('list') }, drop: () => { cite(null); aim(input) }, draw: () => draws(gifts.inert), give: (m, k) => { draws(false); aim($('.draw', e)); send(t[k], k) }, answer: m => { touch(m); cite(m) }, stamp: (m, k) => { m.mark = m.mark === k ? '' : k; touch(m) }, take: () => eat(plate.findIndex(p => !p.gone)),
      play: m => { const was = play; play = m === play ? null : m; if (m.p === 1) m.p = 0; if (was) sound(was); sound(m); run() }, with: (m, n, j) => { on = +n; all[n].fresh = 0; cite(null); draws(false); draw(); lay(''); if (j) touch(all[n].said[j]) },
    }
    e.onclick = v => { const c = v.target.closest('button'); if (c?.dataset.do) { const [k, n, j] = c.dataset.do.split(' '); if (k in set) { set[k] = n ? +n : !set[k]; tell() } else DO[k](c.closest('li')?.m, n, j) } else if ((up || !to) && !v.target.closest('.bubble,.foot,.sheet,nav,.view')) back() }
    form.onsubmit = v => { v.preventDefault(); const text = input.value.trim(); input.value = form.className = ''; if (text) { send(text); aim(input) } }; input.oninput = () => { form.className = input.value.trim() && 'full'; changed() }; find.oninput = tell
    e.onkeydown = v => {
      if (v.key === 'Escape') { if (back()) { v.preventDefault(); v.stopPropagation() } return } const s = /wRight|wDown/.test(v.key) - /wLeft|wUp/.test(v.key), o = v.target, g = o.closest('[data-walk]'), m = o.closest('li')?.m; if (!s || o.tagName === 'INPUT') return
      if (o.className === 'voice') seek(m, (m.p ?? 0) + s * .08); else if (g) { const l = $$(g.dataset.walk || 'button', g), i = l.indexOf(o), n = l.at(i < 0 ? -1 : (i + s) % l.length); n.focus(); if (n.role === 'radio') n.click() } else return; v.preventDefault()
    }
    e.onpointerdown = v => { const o = v.target; if (o.className === 'voice') from = { m: o.closest('li').m }; else if (o === view) { const [x, y] = spot(v), i = (round((atan2(y, x) + .6) / S) + 6) % 6; if (Math.hypot(x, y) < 98 && here(i)) from = { i, x, y, p: [...plate[i]] } } if (from) { o.setPointerCapture(v.pointerId); hold(v) } }
    e.onpointermove = v => { if (from) hold(v) }; e.onlostpointercapture = () => { const { i, far } = from ?? {}; from = null; if (far < 3 || far > 34) eat(i); else if (far) glide([...plate[i]], rest(i, 17), 300, p => { if (here(i)) drag(i, ...p) }) }

    draws(false); draw(); lay('')
    return {
      shape(mode) { small = mode === 'small'; if (small) { play = null; on = 0; cite(null); draws(false); draw(); lay('') } else { all[on].fresh = 0; tell(); down(); if (!met++) reply(all[0], 'lily', () => t.know[2]) } },
      grow(o) { e.style.setProperty('--o', o) }, pause() { live = false; cancelAnimationFrame(frame); frame = 0 }, resume() { live = true; for (const f of late.splice(0)) f(); run() },
    }
  },
}
