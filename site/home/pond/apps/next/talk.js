// The chat: the green poster goes on, with its white card and its drawings; one writes in the water
import { $, $$, PI, sin, min, atan2, clamp, calm, clock, line, face, HULL } from '../tools.js'

// Pictures that go on above and below: the whole telephone shows the rest
const SCENES = {
  boat: `<path fill="#BDE8F8" d="M0-300H300V300H0Z"/><g>${HULL}</g><path class="sea" fill="#2E6BE6" d="M0 136Q25 126 50 136T100 136T150 136T200 136T250 136T300 136V500H0Z"/>`,
  fruit: '<path fill="#FFF3DA" d="M0-300H300V500H0Z"/><ellipse cx="150" cy="142" rx="108" ry="19" fill="#2E6BE6"/><g fill="#FF6A13"><circle cx="108" cy="110" r="35"/><circle cx="191" cy="112" r="35"/></g><circle cx="149" cy="72" r="35" fill="#FF8F2E"/><path fill="#17B26A" d="M149 38Q160 14 188 21Q178 46 149 38Z"/>',
}
const MARKS = ['<path fill="#EF4A31" d="M12 20.5L4 12.3A4.9 4.9 0 0 1 11 5.5L12 6.6L13 5.5A4.9 4.9 0 0 1 20 12.3Z"/>', `<g transform="translate(-9.7 -.2) scale(.142)">${HULL}</g>`, '<path fill="#D6F2FD" d="M2.5 12Q9 4 16.5 12Q9 20 2.5 12ZM15 12L21.5 7V17Z"/>'], CROSS = line('<path d="M6 6L18 18M18 6L6 18"/>')
const INKS = ['#0A6A3E', '#2355C4', '#5B49E6', '#C8351F', '#B83280'], WARM = /thank|love|great|bravo|merci|super|beau|belle|j.adore/i
const KNOW = ['rope|corde', 'key|clé|clef', 'windy?|weather|knot|vent|météo|n(œ|oe)ud|voile', 'tide|water|sea|marée|mer|l.eau', 'food|lunch|eat|hungry|bread|faim|manger?|pain|orange', 'cold|jumper|froid|pull', 'when|time|late|ten|quand|heure|tard|dix', 'thank|merci', 'hello|hi|morning|bonjour|salut'].map(k => RegExp(`(^|[^a-zà-ÿœ])(${k})s?([^a-zà-ÿœ]|$)`, 'i'))
const STORY = { nour: '07:52 nour,07:53 you,08:04 nour boat,08:05 you', basile: '07:30 basile,07:34 you,07:35 basile', ines: '07:40 you,08:06 ines,08:07 ines fruit', you: '07:45 nour,07:46 ines,08:08 basile' }, WHO = Object.keys(STORY) // when, who, with which picture

const safe = s => s.replace(/[&<"]/g, c => `&#${c.charCodeAt()};`).replace(/ (?=[?!:;])/g, '\u00a0'), plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase(), friend = who => `<i>${face(who)}</i>`, scene = (k, y = 0, h = 180) => `<svg class="boat" viewBox="0 ${y} 300 ${h}">${SCENES[k]}</svg>`
const press = (does, inside, name = '', more = '') => `<button type="button" class="${does.split(' ')[0]}" data-do="${does}" aria-label="${name}" ${more}>${inside}</button>`
const pick = (k, [title, ...l]) => `<h2>${title}</h2><p class="picks" role="radiogroup" aria-label="${title}" data-walk>${l.map((s, i) => press(`${k} ${i}`, k === 'ink' ? '<u></u>' : 'A', s, `role="radio" style="--c:${INKS[i]};font-size:${15 + i * 6}px"`)).join('')}</p>`
/** A boat on the water: `Y` is the edge of the sea, `x` its place, `k` its size, `lean` what the hand adds. */
const float = (n, Y, x, k, lean = 0) => { let d = 'M0 500'; for (let i = 0; i < 306; i += 2) d += `L${i} ${Y(i).toFixed(1)}`; $('.sea', n).setAttribute('d', d + 'V500Z'); $('g', n).setAttribute('transform', `translate(${x} ${(Y(x - 20) + Y(x) + Y(x + 20)) / 3 - 2}) rotate(${atan2(Y(x + 40) - Y(x - 40), 80) * 57 + lean}) scale(${k}) translate(-153 -134)`) }

export default {
  id: 'talk', device: 'phone', near: 1, small: [252, 252], glow: '#17B26A', name: { en: 'Harbour', fr: 'Harbour' },
  words: { // ~ begins a voice; `know` follows KNOW
    en: {
      write: 'Write to ', send: 'Send', list: 'Conversations', find: 'Search', none: 'Nothing on the water.', fresh: 'new', date: 'Saturday 26 December', me: 'You', drawn: 'A drawing', draw: 'Drawings', look: 'See the picture', answer: 'Answer', erase: 'Erase', shut: 'Close', play: 'Play', about: 'How it looks', size: ['Size of the text', 'Small', 'Medium', 'Large'], ink: ['My bubbles', 'Green', 'Blue', 'Violet', 'Red', 'Pink'], night: 'Night', marks: ['Heart', 'Sail', 'Fish'],
      people: [
        ['Nour', 'at the slip', ['The paint is dry.', 'And in the water?', 'She floats!', 'I’m coming!'], ['See you at ten, then.', '~Bring a towel. And a jumper. And dry socks. Trust me.', 'Ha! Of course.']],
        ['Basile', 'on the quay', ['~Nine knots, from the south-west. Ten by noon.', 'Enough for us.', 'I’ll bring the rope.'], ['And the anchor?', 'I had forgotten the anchor.']],
        ['Inès', 'at the market', ['Who brings lunch?', 'I have oranges.', 'Only oranges.'], ['Fine. And bread.', 'No pineapple.', 'See you in a while!']],
        ['The club', 'Nour, Basile, Inès', ['Ten o’clock at the slip.', 'Eleven?', 'The tide won’t wait.'], ['Ten it is.', 'Who has the key?'], 'Write to the club']],
      later: 'I found bread.', self: 'Is that me?',
      know: ['On a boat it is a line.', 'Under the pebble.', 'South-west, nine to ten knots.', 'High water at 12:58.', 'There are oranges.', 'Bring a jumper.', 'Ten o’clock, at the slip.', 'Any time.', 'Morning!'],
    },
    fr: {
      write: 'Écrire à ', send: 'Envoyer', list: 'Conversations', find: 'Chercher', none: 'Rien sur l’eau.', fresh: 'à lire', date: 'Samedi 26 décembre', me: 'Vous', drawn: 'Un dessin', draw: 'Dessins', look: 'Voir la photo', answer: 'Répondre', erase: 'Effacer', shut: 'Fermer', play: 'Écouter', about: 'Apparence', size: ['Taille du texte', 'Petite', 'Moyenne', 'Grande'], ink: ['Mes bulles', 'Vert', 'Bleu', 'Violet', 'Rouge', 'Rose'], night: 'Nuit', marks: ['Cœur', 'Voile', 'Poisson'],
      people: [
        ['Nour', 'à la cale', ['La peinture est sèche.', 'Et dans l’eau ?', 'Elle flotte !', 'J’arrive !'], ['À dix heures, alors.', '~Prends une serviette. Et un pull. Et des chaussettes. Crois-moi.', 'Ha ! Bien sûr.']],
        ['Basile', 'sur le quai', ['~Neuf nœuds, de sud-ouest. Dix vers midi.', 'Ça nous suffit.', 'J’apporte la corde.'], ['Et l’ancre ?', 'J’avais oublié l’ancre.']],
        ['Inès', 'au marché', ['Qui apporte à manger ?', 'J’ai des oranges.', 'Que des oranges.'], ['Bon, et du pain.', 'Pas d’ananas.', 'À tout à l’heure !']],
        ['Le club', 'Nour, Basile, Inès', ['Dix heures à la cale.', 'Onze ?', 'La marée n’attend pas.'], ['Va pour dix heures.', 'Qui a la clé ?'], 'Écrire au club']],
      later: 'J’ai trouvé du pain.', self: 'C’est moi, ça ?',
      know: ['Sur un bateau, on dit un bout.', 'Sous le galet.', 'Sud-ouest, neuf à dix nœuds.', 'Pleine mer à 12:58.', 'Il y a des oranges.', 'Prends un pull.', 'À dix heures, à la cale.', 'Avec plaisir.', 'Salut !'],
    },
  },
  html: (t, name) => `<i class="wash" data-key="box"><svg viewBox="0 0 300 10"><path d="M0 6Q25-4 50 6T100 6T150 6T200 6T250 6T300 6V10H0Z"/></svg></i><div class="room"><header>${press('about', '')}${press('list', '')}</header><div class="thread" role="log" tabindex="0" data-walk="li:not([inert]) .touch"><p class="date">${t.date}</p><ol></ol></div><div class="foot"><p class="note"><span></span>${press('drop', CROSS, t.shut)}</p><form><input autocomplete="off" maxlength="200" enterkeyhint="send">${press('draw', line('<path d="M12 5V19M5 12H19"/>'), t.draw)}<button class="send" aria-label="${t.send}">${line('<path d="M12 19V5.5M5.5 12L12 5.5L18.5 12"/>')}</button></form><p class="friends" data-walk>${WHO.map((k, i) => press('give ' + i, friend(k), t.people[i][0])).join('')}</p></div></div>
<nav aria-label="${name}"><h2>${name}</h2><input placeholder="${t.find}"><div class="rows" data-walk></div></nav><section class="sheet" role="dialog" aria-label="${t.about}">${press('shut', CROSS, t.shut)}${pick('ink', t.ink)}${pick('size', t.size)}${press('night', t.night, '', 'role="switch"')}</section><div class="view"></div>`,

  mount(e, changed, t) {
    const [room, thread, said, form, input, friends, nav, find, sheet, view] = ['.room', '.thread', 'ol', 'form', 'form input', '.friends', 'nav', 'nav input', '.sheet', '.view'].map(s => $(s, e)), over = { list: nav, about: sheet, look: view }, t0 = Date.now(), names = { you: t.me }
    const say = (who, text, more) => ({ who, voice: text[0] === '~', text: safe(text.replace(/^~/, '')), at: clock(8.17 + (Date.now() - t0) / 36e5), ...more }), aim = n => n?.focus({ preventScroll: true })
    const all = WHO.map((who, i) => { const [name, place, texts, next, write = t.write + name] = t.people[i]; names[who] ??= name; return { who, name, place, next, write, n: 0, fresh: [0, 0, 2, 1][i], said: STORY[who].split(',').map((s, j) => { const [at, who, pic] = s.split(' '); return say(who, texts[j], { at, pic, key: !i && j > 1 }) }) } })
    let on = 0, at = '', last, open = null, to = null, play = null, small = true, met = false, live = false, from = null, b = {} // at: what is open in `over`; b: the boat of the picture
    const set = { ink: 0, size: 1, night: false }, late = [], later = (ms, f) => setTimeout(() => { live ? f() : late.push(f) }, ms)

    // a message
    const row = m => {
      const li = m.li = document.createElement('li'), me = m.who === 'you', up = m === open, { text } = m; li.m = m; li.inert = on && m.key; li.className = (me ? 'me' : '') + (m.key ? on ? ' key away' : ' key' : '') + (m.mark ? ' marked' : '')
      const words = press('touch', m.draw ? face(m.draw) : m.voice ? text.replace(/[^ ]+/g, '<u>$&</u>') : text, `${names[m.who]}: ${text}`, `tabindex="-1" aria-expanded="${up}"`)
      li.innerHTML = (on > 2 && !me && !m.key ? friend(m.who) : '') + `<div class="bubble${m.pic || m.voice ? ' seen' : m.draw ? ' bare' : ''}"${m.key ? ' data-key' : ''}>${m.to ? press('jump', `<b>${names[m.to.who]}</b> ${m.to.text}`) : ''}${m.pic ? press('look', scene(m.pic), t.look) : ''}${m.voice ? `<div class="voice" role="slider" tabindex="0" aria-label="${t.play}"><svg viewBox="0 0 206 72">${SCENES.boat}</svg><em></em></div><div class="told">${press('play', '', t.play)}${words}</div>` : words}${m.mark ? `<i class="mark">${line(MARKS[m.mark - 1])}</i>` : ''}</div>`
        + (up ? `<time>${m.at}</time><p class="acts" data-walk>${me ? m.key ? '' : press('erase', t.erase) : MARKS.map((d, i) => press('stamp ' + (i + 1), line(d), t.marks[i])).join('')}${press('answer', t.answer)}</p>` : ''); if (m.voice) sail(m); return li
    }
    /** A voice is a sea: each word is a wave, long and high like the word, and the boat is where the voice is. */
    const sail = m => {
      const { li, p = 0 } = m, long = m.text.length + 1, W = [], v = $('.voice', li); let a = 0; for (const w of m.text.split(' ')) { const b = (w.length + 1) / long; W.push([a, b]); a += b }
      float(li, x => { const v = (x - 24) / 158, [a, b] = W.find(([a, b]) => v >= a && v < a + b) ?? [v, 1]; return 57 - 52 * b * sin(PI * (v - a) / b) ** 2 }, 24 + p * 158, .25)
      const s = `0:0${Math.ceil(long / 10 * (1 - p))}`; $$('.touch u', li).forEach((u, i) => { u.className = p > W[i][0] ? 'on' : '' }); $('em', v).textContent = s; v.setAttribute('aria-valuenow', p * 100 | 0); v.setAttribute('aria-valuetext', s); $('.play', li).innerHTML = line(m === play ? '<path d="M8.5 6V18M15.5 6V18"/>' : '<path fill="currentColor" d="M9 6.5V17.5L18 12Z"/>')
    }
    const down = () => { thread.scrollTop = 1e6; changed() }, put = m => { const li = row(m); li.className += ' new'; said.append(li); down(); later(300, changed); return li }, redo = m => { m.li.replaceWith(row(m)); changed() }
    const touch = m => { const was = open; open = m === open ? null : m; for (const n of [was, open]) if (n) redo(n); const { li } = m, y = said.offsetTop + li.offsetTop - 14; aim($('.touch', li)); thread.scrollTop = clamp(thread.scrollTop, y + li.offsetHeight + 34 - thread.clientHeight, y) }

    // the conversation, its head, the list, the search, the settings
    const draw = () => { const p = all[on]; open = null; said.replaceChildren(...[...p.said, ...on ? all[0].said.filter(m => m.key) : []].map(row)); if (p.busy) wait(p.busy); tell(); down() }, still = () => $('.wait', said)?.remove(), wait = who => { still(); const li = put({ who, text: '~~~' }); li.className += ' wait'; li.inert = true }
    const tell = () => {
      const p = all[on], q = plain(safe(find.value.trim())), news = all.reduce((s, q) => s + q.fresh, 0), others = $('.list', e); e.style.setProperty('--mine', INKS[set.ink]); e.style.setProperty('--text', [14.5, 16, 19][set.size] + 'px'); e.classList.toggle('night', set.night)
      $('.about', e).innerHTML = `${friend(p.who)}<span><b>${p.name}</b><em>${p.place}</em></span>`; others.innerHTML = all.filter(q => q !== p).map(q => friend(q.who)).join('') + (news ? `<u>${news}</u>` : ''); others.setAttribute('aria-label', `${t.list}, ${news} ${t.fresh}`); input.placeholder = p.write; input.setAttribute('aria-label', p.write)
      for (const b of $$('.sheet button[role]', e)) { const [k, n] = b.dataset.do.split(' '), yes = n ? set[k] == n : set[k]; b.setAttribute('aria-checked', yes); b.tabIndex = yes || !n ? 0 : -1 }
      $('.rows', nav).innerHTML = all.flatMap((p, i) => (q ? p.said.filter(m => plain(names[m.who] + ' ' + m.text).includes(q)) : p.said.slice(-1)).map(m => press(`with ${i} ${q && p.said.indexOf(m)}`, `${friend(q ? m.who : p.who)}<span><b>${p.name}</b><em>${m.text}</em></span>${!q && p.fresh ? `<u>${p.fresh}</u>` : ''}`))).join('') || `<p>${t.none}</p>`; changed()
    }

    // what opens over the conversation; what is hidden cannot be reached
    const lay = v => { if (v && !at) last = document.activeElement; at = e.dataset.at = v; room.inert = !!v; for (const k in over) over[k].inert = k !== v; aim(v ? $('button', over[v]) : last); changed(); later(300, changed) }
    const cite = m => { to = m; e.classList.toggle('cites', !!m); if (m) { $('.note span', e).innerHTML = `<b>${names[m.who]}</b> ${m.text}`; aim(input) } down() }, draws = v => { e.classList.toggle('draws', v); friends.inert = !v; down() }
    // the picture, whole: the boat floats, one pulls it, the sea follows
    const look = m => { view.innerHTML = scene(m.pic, -250, 620) + `<b>${m.text}</b><em>${names[m.who]}, ${m.at}</em>${press('shut', CROSS, t.shut)}`; b = { on: m.pic === 'boat', x: 90, v: 0, to: 153, k: 1, T: 0 }; lay('look'); rock(0); run() }
    const rock = h => { if (!b.on) return; b.T += h; b.v += ((b.to - b.x) * 26 - b.v * 6) * h; b.x = calm ? b.to : b.x + b.v * h; b.k = min(1.5, b.k * (1 - h * .6) + Math.abs(b.v) * h * .006); float(view, x => 136 + (4 + 8 * b.k) * sin(x / 43 + b.T * 1.5) + 3 * sin(x / 19 - b.T * 2.1), b.x, 1, clamp(b.v * .06, -16, 16)); changed() }

    // the only loop: a voice, a boat that floats
    let frame = 0, then = 0; const run = () => { if (!frame && live && (play || at === 'look' && b.on && !calm)) frame = requestAnimationFrame(tick) }
    const tick = t => { const h = min(.08, (t - then) / 1000); frame = 0; if (h > .031) { then = t; if (play) { const m = play; m.p = min(1, (m.p ?? 0) + h * 10 / m.text.length); if (m.p === 1) play = null; sail(m); changed() } if (at === 'look') rock(h) } run() }

    // one writes, they answer: true, on this day and this island
    const hear = (p, who, text) => { const m = say(who, text); p.said.push(m); if (p === all[on]) put(m); if (p !== all[on] || small || at === 'list') p.fresh++; tell() }
    const send = (text, more) => {
      const p = all[on], m = say('you', text, { to, voice: false, ...more }); if (open) touch(open); cite(null); p.said.push(m); put(m); tell(); if (m.draw === p.who || WARM.test(text)) later(800, () => { m.mark = 1; redo(m); down() }); if (p.busy) return; const who = p.busy = p.who === 'you' ? WHO[p.said.length % 3] : p.who
      later(700, () => { if (p === all[on]) wait(who); later(1500, () => { const m = p.said.findLast(m => m.who === 'you') ?? {}; p.busy = 0; if (p === all[on]) still(); hear(p, who, m.draw === who ? t.self : t.know[KNOW.findIndex(k => k.test(m.text))] ?? p.next[p.n++ % p.next.length]) }) })
    }

    // the hand and the keys
    const back = () => { if (at === 'list' && find.value) { find.value = ''; tell(); find.focus() } else if (at) lay(''); else if (to) cite(null); else if (!friends.inert) draws(false); else if (open) touch(open); else return false; return true }
    const seek = (m, p) => { m.p = clamp(p, 0, .999); sail(m); changed() }, steer = x => { b.to = clamp(x, 58, 248); if (calm) rock(0) }, hold = v => from.m ? seek(from.m, (v.offsetX - 24) / 158) : steer(v.offsetX)
    const DO = {
      touch, look, shut: back, list: () => { find.value = ''; tell(); lay('list') }, about: () => lay('about'), drop: () => { cite(null); aim(input) }, draw: () => draws(friends.inert), give: (m, n) => { draws(false); aim($('.draw', e)); send(t.drawn, { draw: WHO[n] }) }, jump: m => { if (open !== m.to && all[on].said.includes(m.to)) touch(m.to) }, answer: m => { touch(m); cite(m) }, erase: m => { const l = all[on].said; if (to === m) cite(null); touch(m); l.splice(l.indexOf(m), 1); m.li.remove(); aim(thread); tell() }, stamp: (m, n) => { m.mark = m.mark === n ? 0 : n; touch(m) },
      play: m => { const was = play; play = m === play ? null : m; if (m.p === 1) m.p = 0; if (was) sail(was); sail(m); run() }, with: (m, n, j) => { on = n; all[n].fresh = 0; cite(null); draws(false); draw(); lay(''); if (j) touch(all[n].said[j]) },
    }
    e.onclick = v => { const c = v.target.closest('button'); if (c?.dataset.do) { const [k, n, j] = c.dataset.do.split(' '); if (k in set) { set[k] = n ? +n : !set[k]; tell() } else DO[k](c.closest('li')?.m, +n, j) } else if ((at || !to) && !v.target.closest('.bubble,.foot,.sheet,nav,.view')) back() } // a touch beside closes
    form.onsubmit = v => { v.preventDefault(); const text = input.value.trim(); input.value = form.className = ''; if (text) send(text) }; input.oninput = () => { form.className = input.value.trim() && 'full'; changed() }; find.oninput = tell
    e.onkeydown = v => {
      if (v.key === 'Escape') { if (back()) { v.preventDefault(); v.stopPropagation() } return } const s = /wRight|wDown/.test(v.key) - /wLeft|wUp/.test(v.key), o = v.target, g = o.closest('[data-walk]'), m = o.closest('li')?.m; if (!s || o.tagName === 'INPUT') return
      if (at === 'look') steer(b.to + s * 34); else if (o.className === 'voice') seek(m, (m.p ?? 0) + s * .08); else if (g) { const l = $$(g.dataset.walk || 'button', g), i = l.indexOf(o), n = l.at(i < 0 ? -1 : (i + s) % l.length); n.focus(); if (n.getAttribute('role') === 'radio') n.click() } else return; v.preventDefault()
    }
    e.onpointerdown = v => { const o = v.target; if (o.className === 'voice' || o === view) { from = { m: o.closest('li')?.m }; o.setPointerCapture(v.pointerId); hold(v) } }; e.onpointermove = v => { if (from) hold(v) }; e.onlostpointercapture = () => { from = null }

    draws(false); draw(); lay('')
    return {
      shape(mode) { small = mode === 'small'; if (small) { play = null; on = 0; cite(null); draws(false); draw(); lay('') } else { all[on].fresh = 0; tell(); down(); if (!met) { met = true; later(16000, () => hear(all[2], 'ines', t.later)) } } },
      grow(o) { e.style.setProperty('--o', o) }, pause() { live = false; cancelAnimationFrame(frame); frame = 0 }, resume() { live = true; for (const f of late.splice(0)) f(); run() },
    }
  },
}
