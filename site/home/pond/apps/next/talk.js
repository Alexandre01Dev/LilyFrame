// The chat, on the telephone: the poster goes on, with its picture and its answer
import { $, $$, PI, sin, cos, min, round, atan2, clamp, line, face, glide } from '../tools.js'

// the drawings, in a square of 100; the pizza, around 0 0, is six slices
const CHEESE = [[[44, -9, 1.2], [27, 5, .7]], [[38, 8, 1.3]], [[50, 10, 1], [32, -7, .9]], [[42, -4, 1.4]], [[48, -12, .9], [36, 8, 1]], [[40, 3, 1.2]]]
const at = (a, r) => [cos(a) * r, sin(a) * r], way = i => i * PI / 3 - .6, rest = (i, out) => at(way(i), i ? 1.3 : out), seat = (i, x, y) => `translate(${x} ${y}) rotate(${i * 60 - 34.4})`
const wedge = (c, r) => `<path fill="${c}" d="M0 0L${r * .866} ${-r / 2}A${r} ${r} 0 0 1 ${r * .866} ${r / 2}Z"/>`
const slice = i => wedge('#F5B14A', 78) + wedge('#E8412F', 66) + CHEESE[i].map(([x, y, k]) => `<path fill="#FFE59A" transform="translate(${x} ${y}) scale(${k})" d="M-10 0Q-10-10 0-9.5Q11-8 10 1Q9 10 0 9Q-11 9-10 0Z"/>`).join('') + (i ? '' : '<g transform="translate(29 -2) rotate(10)"><path fill="#0E8F55" d="M0 0C4-13 20-17 33-7C24 8 9 11 0 0Z"/><path fill="none" stroke="#0A6A3E" stroke-width="2" d="M3-1Q16-6 27-6"/></g>')
const pizza = out => CHEESE.map((_, i) => `<g class="slice" transform="${seat(i, ...rest(i, out))}">${slice(i)}</g>`).join('')
const ART = {
  pizza: `<g transform="translate(50 50) scale(.42)">${pizza(1.3)}</g>`,
  record: '<circle cx="50" cy="50" r="28" fill="#392C6B" stroke="#241A4A" stroke-width="10"/><circle cx="50" cy="50" r="13" fill="#FF8C6B"/><circle cx="50" cy="50" r="2.6" fill="#241A4A"/>',
  pineapple: '<path fill="#0A6A3E" d="M50 46L29 27L41 29L38 11L50 22L62 11L59 29L71 27Z"/><ellipse cx="50" cy="62" rx="20" ry="25" fill="#FFC42B"/><path stroke="#E8912A" stroke-width="3" d="M36 47L64 77M44 40L69 66M31 58L55 84M64 47L36 77M56 40L31 66M69 58L45 84"/>',
  cone: '<path fill="#E9A23B" d="M36 47H64L50 86Z"/><circle cx="50" cy="38" r="18" fill="#FF8FB5"/><circle cx="50" cy="17" r="6" fill="#E8412F"/>',
  heart: '<path fill="#EF4A31" d="M50 82L19 51A19 19 0 0 1 46 25L50 29L54 25A19 19 0 0 1 81 51Z"/>',
}, GIFTS = Object.keys(ART).slice(0, 4), INKS = ['#0A6A3E', '#2355C4', '#5B49E6', '#C8351F'] // what one can send, in the order of the friends who love it
const SHOTS = { pizza: `<g transform="translate(140 112) scale(1.32)">${pizza(17)}<path class="melt"/></g>`, pineapple: `<g transform="translate(58 -2) scale(1.84)">${ART.pineapple}</g>` }

// the evening: when, who, which picture (`pizza` is the group too); what they know, in the order of `know`
const STORY = { nour: '18:56 nour,18:57 you,19:08 nour pizza,19:09 you', basile: '18:41 basile,18:44 you,18:45 basile', ines: '18:50 you,18:58 ines,18:59 ines pineapple', pizza: '17:58 nour,18:02 ines,18:03 basile' }
const KNOW = ['pineapple|ananas', 'dessert', 'cheese|fromage', 'record|music|song|disque|musique|chanson', 'game|play|jeu|jouer', 'pizza|slice|hungry|part|faim', 'where|où', 'when|time|quand|heure', 'thank|merci', 'hello|hi|hey|bonsoir|bonjour|salut|coucou'].map(k => RegExp(`(?<!\\p{L})(${k})s?(?!\\p{L})`, 'iu'))

const safe = s => s.replace(/[&<"]/g, c => `&#${c.charCodeAt()};`).replace(/ (?=[?!:;])/g, '\u00a0'), plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').replace(/\s/g, ' ').toLowerCase()
const art = k => ART[k] ? `<svg class="face" viewBox="0 0 100 100" aria-hidden="true">${ART[k]}</svg>` : face(k), friend = who => `<i>${art(who)}</i>`, shot = (k, box) => `<svg class="shot ${k}" viewBox="${box}">${SHOTS[k]}</svg>`
const press = (does, inside, name = '', more = '') => `<button type="button" class="${does.split(' ')[0]}" data-do="${does}" aria-label="${name}" ${more}>${inside}</button>`, CROSS = line('<path d="M6 6L18 18M18 6L6 18"/>')

export default {
  id: 'talk', device: 'phone', near: 1, small: [252, 252], glow: '#17B26A', name: { en: 'Messages', fr: 'Messages' },
  words: { // ~ begins a voice
    en: {
      write: 'Write to ', send: 'Send', list: 'Conversations', find: 'Search', none: 'Nobody said that.', date: 'Saturday 26 December', you: 'You', draw: 'Drawings', look: 'See the picture', answer: 'Answer', shut: 'Close', play: 'Play', night: 'Night', ink: ['My bubbles', 'Green', 'Blue', 'Violet', 'Red'],
      pizza: 'Pizza', record: 'Record', pineapple: 'Pineapple', cone: 'Dessert', heart: 'Heart', take: ['There’s another one in the oven', 'The last one?', 'Take a slice'],
      people: [
        ['Nour', 'by the oven', ['The pizza is in the oven.', 'How long?', 'It’s ready!', 'On my way!'], ['See you in a bit, then.', '~Third floor. The lift is taking a break. Use the stairs.', 'Ha! Of course.']],
        ['Basile', 'on the bus', ['~I’ve got the record. Twenty minutes a side. No skipping.', 'Not even Théo’s song?', 'Especially not Théo’s.'], ['Who has a record player?', 'I forgot the record player.']],
        ['Inès', 'running late', ['What are you bringing?', 'A game.', 'And a pineapple.'], ['And ham.', 'Nour doesn’t know yet.', 'See you in a bit!']],
        ['Saturday night', '19:30, at Nour’s', ['Seven thirty, at mine.', 'Eight?', 'The pizza won’t wait.'], ['Seven thirty it is.', 'What are we playing?'], 'Write to everyone']],
      know: ['Not on a pizza.', 'You’re on dessert.', 'Théo has the cheese.', 'Side A first.', 'A game for five.', 'There’s another one in the oven.', 'Third floor, green door.', 'Seven thirty.', 'Any time.', 'Hey!'],
    },
    fr: {
      write: 'Écrire à ', send: 'Envoyer', list: 'Conversations', find: 'Chercher', none: 'Personne n’a dit ça.', date: 'Samedi 26 décembre', you: 'Vous', draw: 'Dessins', look: 'Voir la photo', answer: 'Répondre', shut: 'Fermer', play: 'Écouter', night: 'Nuit', ink: ['Mes bulles', 'Vert', 'Bleu', 'Violet', 'Rouge'],
      pizza: 'Pizza', record: 'Disque', pineapple: 'Ananas', cone: 'Dessert', heart: 'Cœur', take: ['Il y en a une autre au four', 'La dernière ?', 'Prendre une part'],
      people: [
        ['Nour', 'devant le four', ['La pizza est au four.', 'Combien de temps ?', 'Elle est prête !', 'J’arrive !'], ['À tout de suite, alors.', '~Troisième étage. L’ascenseur fait une pause. Prends l’escalier.', 'Ha ! Bien sûr.']],
        ['Basile', 'dans le bus', ['~J’ai le disque. Vingt minutes par face. On ne zappe pas.', 'Même pas la chanson de Théo ?', 'Surtout pas.'], ['Et la platine ?', 'J’ai oublié la platine.']],
        ['Inès', 'en retard', ['Tu apportes quoi ?', 'Un jeu.', 'Et un ananas.'], ['Et du jambon.', 'Nour n’est pas au courant.', 'À tout de suite !']],
        ['Samedi soir', '19 h 30, chez Nour', ['19 h 30, chez moi.', '20 h ?', 'La pizza n’attend pas.'], ['Va pour 19 h 30.', 'On joue à quoi ?'], 'Écrire à tout le monde']],
      know: ['Pas sur une pizza.', 'Le dessert, c’est toi.', 'Théo a le fromage.', 'D’abord la face A.', 'Un jeu pour cinq.', 'Il y en a une autre au four.', 'Troisième étage, porte verte.', 'À 19 h 30.', 'Avec plaisir.', 'Salut !'],
    },
  },
  html: (t, name) => `<i class="wash" data-key="box"></i><div class="room"><header>${press('about', '')}${press('list', '')}</header><div class="thread" role="log" tabindex="0" data-walk="li:not([inert]) .touch"><p class="date">${t.date}</p><ol></ol></div><div class="foot"><p class="note"><span></span>${press('drop', CROSS, t.shut)}</p><form><input autocomplete="off" maxlength="200" enterkeyhint="send">${press('draw', line('<path d="M12 5V19M5 12H19"/>'), t.draw)}<button class="send" aria-label="${t.send}">${line('<path d="M12 19V5.5M5.5 12L12 5.5L18.5 12"/>')}</button></form><p class="gifts" data-walk>${GIFTS.map(k => press('give ' + k, friend(k), t[k])).join('')}</p></div></div>
<nav aria-label="${name}"><h2>${name}</h2><input placeholder="${t.find}"><div class="rows" data-walk></div></nav><section class="sheet" role="dialog" aria-label="${t.ink[0]}">${press('shut', CROSS, t.shut)}<h2>${t.ink[0]}</h2><p class="inks" role="radiogroup" data-walk>${INKS.map((c, i) => press('ink ' + i, '', t.ink[i + 1], `role="radio" style="--c:${c}"`)).join('')}</p>${press('night', t.night, '', 'role="switch"')}</section><div class="view"></div>`,

  mount(e, changed, t) {
    const [room, thread, said, form, input, gifts, nav, find, sheet, view] = ['.room', '.thread', 'ol', 'form', 'form input', '.gifts', 'nav', 'nav input', '.sheet', '.view'].map(s => $(s, e)), over = { list: nav, about: sheet, look: view }, names = { you: t.you }, set = { ink: 0, night: false }, late = []
    const say = (who, text, more) => ({ who, voice: text[0] === '~', text: safe(text.replace(/^~/, '')), at: '19:10', ...more }), aim = n => n?.focus({ preventScroll: true }), later = (ms, f) => setTimeout(() => { live ? f() : late.push(f) }, ms)
    const all = Object.keys(STORY).map((who, i) => { const [name, place, texts, next, write = t.write + name] = t.people[i]; names[who] = name; return { who, name, place, next, write, n: 0, fresh: [0, 0, 2, 1][i], said: STORY[who].split(',').map((s, j) => { const [at, who, pic] = s.split(' '); return say(who, texts[j], { at, pic, key: !i && j > 1 }) }) } })
    let on = 0, up = '', last, open = null, to = null, play = null, small = true, live = false, from = null, whole, plate = [] // up: what covers the conversation; whole, plate: the picture, and where its slices are

    // a message
    const row = m => {
      const li = m.li = document.createElement('li'), { who, text, pic, key, voice, draw } = m, me = who === 'you', now = m === open; li.m = m; li.inert = on && key; li.className = `${me ? 'me' : ''} ${key ? 'key' : ''} ${m.mark ? 'marked' : ''}`
      li.innerHTML = `${on > 2 && !me && !key ? friend(who) : ''}<div class="${draw ? 'bare' : pic || voice ? 'bubble seen' : 'bubble'}"${key ? ' data-key' : ''}>${m.to ? `<p class="quote"><b>${names[m.to.who]}</b> ${m.to.text}</p>` : ''}${pic ? press('look', shot(pic, '0 0 300 180'), t.look) : ''}${voice ? `<div class="told">${press('play', '', t.play)}<div class="voice" role="slider" tabindex="0" aria-label="${t.play}"><svg class="bars" viewBox="0 0 114 40"><path/><path/></svg></div><em></em></div>` : ''}${press('touch', draw ? art(draw) : voice ? text.replace(/[^ ]+/g, '<u>$&</u>') : text, `${names[who]}: ${text}`, `tabindex="-1" aria-expanded="${now}"`)}${m.mark ? `<i class="mark">${friend(m.mark)}</i>` : ''}</div>`
        + (now ? `<time>${m.at}</time><p class="acts" data-walk>${me ? '' : ['heart', 'pizza', 'pineapple'].map(k => press('stamp ' + k, friend(k), t[k])).join('')}${press('answer', t.answer)}</p>` : ''); if (voice) sound(m); return li
    }
    // a voice: its bars come from its letters, its words darken one by one
    const sound = m => {
      const { li, text, p = 0 } = m, long = text.length + 1, v = $('.voice', li); let n = 0; v.ariaValueNow = p * 100 | 0
      $$('path', v).forEach((b, k) => { let d = ''; for (let j = 0; j < 26 * (k ? p : 1); j++) { const c = text[j * long / 26 | 0], h = c === ' ' ? 3 : 8 + c.charCodeAt() * 7 % 23; d += `M${j * 4.4 + 2} ${20 - h / 2}v${h}` } b.setAttribute('d', d) })
      $$('u', li).forEach(u => { u.className = p && n < p * long ? 'on' : ''; n += u.textContent.length + 1 }); $('em', li).textContent = v.ariaValueText = `0:0${Math.ceil(long / 10 * (1 - p))}`; $('.play', li).innerHTML = line(m === play ? '<path d="M8.5 6V18M15.5 6V18"/>' : '<path fill="currentColor" d="M9 6.5V17.5L18 12Z"/>')
    }
    const down = () => { thread.scrollTop = 1e6; changed() }, put = m => { const li = row(m); li.className += ' new'; said.append(li); down(); later(300, changed); return li }, redo = m => { m.li.replaceWith(row(m)); changed() }
    const touch = m => { const was = open; open = m === open ? null : m; for (const n of [was, open]) if (n) redo(n); const { li } = m, y = said.offsetTop + li.offsetTop - 14; aim($('.touch', li)); thread.scrollTop = clamp(thread.scrollTop, y + li.offsetHeight + 34 - thread.clientHeight, y) }

    // the conversation, its head, the list, the settings
    const draw = () => { const p = all[on]; open = null; said.replaceChildren(...[...p.said, ...on ? all[0].said.slice(2, 4) : []].map(row)); if (p.busy) wait(p.busy); tell(); down() }, wait = who => { const li = put({ who, text: '<u></u><u></u><u></u>' }); li.className += ' wait'; li.inert = true }
    const tell = () => {
      const p = all[on], q = plain(safe(find.value.trim())), news = all.reduce((s, q) => s + q.fresh, 0), others = $('.list', e); e.style.setProperty('--mine', INKS[set.ink]); e.classList.toggle('night', set.night)
      $('.about', e).innerHTML = `${friend(p.who)}<span><b>${p.name}</b><em>${p.place}</em></span>`; others.innerHTML = all.filter(q => q !== p).map(q => friend(q.who)).join('') + (news ? `<u>${news}</u>` : ''); others.ariaLabel = `${t.list} (${news})`; input.placeholder = input.ariaLabel = p.write
      for (const b of $$('button[role]', sheet)) { const [k, n] = b.dataset.do.split(' '), yes = n ? set[k] == n : set[k]; b.ariaChecked = yes; b.tabIndex = yes || !n ? 0 : -1 }
      $('.rows', nav).innerHTML = all.flatMap((p, i) => (q ? p.said.filter(m => plain(names[m.who] + ' ' + m.text).includes(q)) : p.said.slice(-1)).map(m => press(`with ${i} ${q && p.said.indexOf(m)}`, `${friend(p.who)}<span><b>${p.name}</b><em>${m.text}</em></span>${!q && p.fresh ? `<u>${p.fresh}</u>` : ''}`))).join('') || t.none; changed()
    }

    // what opens over it; the hidden cannot be reached
    const lay = v => { if (v && !up) last = document.activeElement; up = e.dataset.up = v; room.inert = !!v; for (const k in over) over[k].inert = k !== v; aim(v ? $('button', over[v]) : last); changed(); later(300, changed) }
    const cite = m => { to = m; e.classList.toggle('cites', !!m); if (m) { $('.note span', e).innerHTML = `<b>${names[m.who]}</b> ${m.text}`; aim(input) } down() }, draws = v => { e.classList.toggle('draws', v); gifts.inert = !v; down() }
    // the picture, whole: one takes a slice, and the cheese holds on
    const look = m => { const pie = m.pic === 'pizza'; whole = m; plate = pie ? CHEESE.map((_, i) => rest(i, 17)) : []; view.innerHTML = `${shot(m.pic, '26 -144 248 512.5')}<b>${m.text}</b><em>${names[m.who]}, ${m.at}</em>${pie ? press('take', '') : ''}${press('shut', CROSS, t.shut)}`; lay('look'); if (pie) drag(0, ...plate[0]) }
    const here = i => plate.at(i % 6) && !plate.at(i % 6).gone, drag = (i, ...p) => {
      Object.assign(plate[i], p); $$('.slice', view)[i].setAttribute('transform', seat(i, ...p)); let d = ''; const left = plate.filter(p => !p.gone).length, b = $('.take', view); b.textContent = t.take[min(left, 2)]; b.ariaDisabled = !left
      plate.forEach(([x, y], i) => { const far = Math.hypot(x, y); if (far > 4 && far < 62) for (const s of [-1, 1]) if (here(i + s)) for (const r of [21, 38, 55]) d += `M${at(way(i) + s * PI / 6, r)}q${x / 2} ${y / 2 + far / 5} ${x} ${y}` }); $('.melt', view).setAttribute('d', d); changed()
    }
    const eat = i => { if (!here(i)) return; const p = plate[i], [x, y] = p; p.gone = true; glide([x, y], at(Math.hypot(x, y) > 25 ? atan2(y, x) : way(i), 330), 420, q => { if (plate[i] === p) drag(i, ...q) }); if (plate.every(p => p.gone)) later(1600, () => { if (up === 'look') look(whole) }) }

    // the only loop: a voice
    let frame = 0, then = 0; const run = () => { if (!frame && live && play) frame = requestAnimationFrame(tick) }
    const tick = t => { const h = t - then; frame = 0; if (h > 31) { then = t; const m = play; if (m) { m.p = min(1, (m.p ?? 0) + min(80, h) / 100 / m.text.length); if (m.p === 1) play = null; sound(m); changed() } } run() }

    // one writes, they answer, and it is true; Inès alone sees no harm in a pineapple
    const send = (text, draw) => {
      const p = all[on], m = say('you', text, { to, voice: false, draw }); if (open) touch(open); cite(null); p.said.push(m); put(m); tell(); if (draw === GIFTS[on]) later(800, () => { m.mark = 'heart'; redo(m); down() }); if (p.busy) return; const who = p.busy = on > 2 ? all[p.said.length % 3].who : p.who
      later(700, () => { if (p === all[on] && !$('.wait', said)) wait(who); later(1500, () => { const asked = p.said.findLast(m => m.who === 'you').text, m = say(who, t.know[KNOW.findIndex((k, i) => k.test(asked) && (i || who !== 'ines'))] ?? p.next[p.n++ % p.next.length]); p.busy = 0; p.said.push(m); if (p === all[on]) { $('.wait', said)?.remove(); put(m) } if (p !== all[on] || small || up === 'list') p.fresh++; tell() }) })
    }

    // the hand and the keys
    const back = () => { if (up) lay(''); else if (to) cite(null); else if (!gifts.inert) draws(false); else if (open) touch(open); else return false; return true }
    const seek = (m, p) => { m.p = clamp(p, 0, .999); sound(m); changed() }, spot = v => [(v.offsetX * .827 - 114) / 1.32, (v.offsetY * .827 - 256) / 1.32]
    const hold = v => { if (from.m) return seek(from.m, v.offsetX / 114); const [x, y] = spot(v), a = x - from.x, b = y - from.y; from.far = Math.hypot(a, b); drag(from.i, from.p[0] + a, from.p[1] + b) }
    const DO = {
      touch, look, shut: back, about: () => lay('about'), list: () => { find.value = ''; tell(); lay('list') }, drop: () => { cite(null); aim(input) }, draw: () => draws(gifts.inert), give: (m, k) => { draws(false); aim($('.draw', e)); send(t[k], k) }, answer: m => { touch(m); cite(m) }, stamp: (m, k) => { m.mark = m.mark === k ? '' : k; touch(m) }, take: () => eat(plate.findIndex(p => !p.gone)),
      play: m => { const was = play; play = m === play ? null : m; if (m.p === 1) m.p = 0; if (was) sound(was); sound(m); run() }, with: (m, n, j) => { on = +n; all[n].fresh = 0; cite(null); draws(false); draw(); lay(''); if (j) touch(all[n].said[j]) },
    }
    e.onclick = v => { const c = v.target.closest('button'); if (c?.dataset.do) { const [k, n, j] = c.dataset.do.split(' '); if (k in set) { set[k] = n ? +n : !set[k]; tell() } else DO[k](c.closest('li')?.m, n, j) } else if ((up || !to) && !v.target.closest('.bubble,.foot,.sheet,nav,.view')) back() } // a touch beside closes
    form.onsubmit = v => { v.preventDefault(); const text = input.value.trim(); input.value = form.className = ''; if (text) { send(text); aim(input) } }; input.oninput = () => { form.className = input.value.trim() && 'full'; changed() }; find.oninput = tell
    e.onkeydown = v => {
      if (v.key === 'Escape') { if (back()) { v.preventDefault(); v.stopPropagation() } return } const s = /wRight|wDown/.test(v.key) - /wLeft|wUp/.test(v.key), o = v.target, g = o.closest('[data-walk]'), m = o.closest('li')?.m; if (!s || o.tagName === 'INPUT') return
      if (o.className === 'voice') seek(m, (m.p ?? 0) + s * .08); else if (g) { const l = $$(g.dataset.walk || 'button', g), i = l.indexOf(o), n = l.at(i < 0 ? -1 : (i + s) % l.length); n.focus(); if (n.role === 'radio') n.click() } else return; v.preventDefault()
    }
    e.onpointerdown = v => { const o = v.target; if (o.className === 'voice') from = { m: o.closest('li').m }; else if (o === view) { const [x, y] = spot(v), i = (round((atan2(y, x) + .6) * 3 / PI) + 6) % 6; if (Math.hypot(x, y) < 98 && here(i)) from = { i, x, y, p: [...plate[i]] } } if (from) { o.setPointerCapture(v.pointerId); hold(v) } }
    e.onpointermove = v => { if (from) hold(v) }; e.onlostpointercapture = () => { const { i, far } = from ?? {}; from = null; if (far < 3 || far > 34) eat(i); else if (far) glide([...plate[i]], rest(i, 17), 300, p => { if (here(i)) drag(i, ...p) }) } // a touch or a frank pull takes it

    draws(false); draw(); lay('')
    return {
      shape(mode) { small = mode === 'small'; if (small) { play = null; on = 0; cite(null); draws(false); draw(); lay('') } else { all[on].fresh = 0; tell(); down() } },
      grow(o) { e.style.setProperty('--o', o) }, pause() { live = false; cancelAnimationFrame(frame); frame = 0 }, resume() { live = true; for (const f of late.splice(0)) f(); run() },
    }
  },
}
