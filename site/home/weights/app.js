// The small app that floats twice: a room where a boat club talks. One state, two windows: what one writes in the first
// is in the second. It is a page like another, and the one that will be weighed on every system.
const P = (fill, d) => `<path fill="${fill}" d="${d}"/>`, O = (fill, x, y, r) => `<circle fill="${fill}" cx="${x}" cy="${y}" r="${r}"/>`, L = (stroke, w, d) => `<path fill="none" stroke="${stroke}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" d="${d}"/>`
const FACES = { // the same people as in the three windows of the first page
  nour: O('#453E55', 20, 20, 20) + O('#F1DFAE', 20, 20, 11.5) + P('#DCC58C', 'M25.7 10a11.5 11.5 0 1 1-15 16.9A13.5 13.5 0 0 0 25.7 10Z') + O('#CDB479', 16.4, 16.3, 2.3) + O('#CDB479', 22.6, 23.7, 3) + O('#D8C088', 15.2, 23.2, 1.3),
  basile: O('#5C6B66', 20, 20, 20) + P('#3F4B47', 'M7.6 27.2c2.6 5.3 20.6 6 25.4.6 1.2 3.7-5.3 6.5-12.7 6.5S6.4 31.2 7.6 27.2Z') + P('#CFC5B3', 'M7.3 23.3c.4-6.6 6.6-12.4 14.3-12.4 7.3 0 12.3 5.6 11.9 11.3-.4 6-6.6 8.8-13.7 8.8-7 0-12.8-2.5-12.5-7.7Z') + P('#B3A894', 'M7.4 24.6c4.3 3 18.3 3.6 26-1.2-.9 5.2-6.8 7.6-13.6 7.6-6.6 0-12.1-2.2-12.4-6.4Z') + L('#F4EEE1', 1.7, 'M14.2 12.9c2.5 4.3 8.8 6.9 18.5 5.3'),
  ines: O('#F4E4C6', 20, 20, 20) + P('#E07B22', 'M6.7 14.3h26.6a13.3 13.3 0 0 1-26.6 0Z') + P('#FCEFD2', 'M8.5 14.3h23a11.5 11.5 0 0 1-23 0Z') + P('#F59B33', 'M9.9 15.3h8.6l-6.3 6.1a10 10 0 0 1-2.3-6.1ZM30.1 15.3h-8.6l6.3 6.1a10 10 0 0 0 2.3-6.1ZM13.2 22.4l6.2-6v8.7a10 10 0 0 1-6.2-2.7ZM26.8 22.4l-6.2-6v8.7a10 10 0 0 0 6.2-2.7Z'),
  you: O('#A8483A', 20, 20, 20) + P('#8E3A2E', 'M6 26.8c4.3 2.7 23.7 2.7 28 0A15.7 15.7 0 0 1 20 35.6 15.7 15.7 0 0 1 6 26.8Z') + P('#F6EFE2', 'M20 9.3 27.3 21H12.7Z') + P('#DACDB6', 'M20 9.3 27.3 21H20Z') + P('#F6EFE2', 'M5.7 19.3 13 21h14l7.3-1.7-5.5 9.2H11.2Z') + P('#DACDB6', 'M5.7 19.3 13 21l4.7 7.5h-6.5ZM34.3 19.3 27 21l-4.7 7.5h6.5Z'),
}
export const strings = {
  en: { room: 'At the slipway', names: { nour: 'Nour', basile: 'Basile', ines: 'Inès', you: 'You' }, write: 'Write to the club', send: 'Send', answer: 'Heard, in both windows.',
    talk: [['nour', 'High water is at 12:58.'], ['basile', 'So we launch at ten.'], ['ines', 'I have the rope.'], ['nour', 'Heron still smells of paint.'], ['basile', 'Bring dry socks.'], ['ines', 'And the big thermos.'], ['nour', 'The slip is ours from nine.'], ['basile', 'Then I am there at eight.']] },
  fr: { room: 'À la cale', names: { nour: 'Nour', basile: 'Basile', ines: 'Inès', you: 'Vous' }, write: 'Écrire au club', send: 'Envoyer', answer: 'Bien reçu, dans les deux fenêtres.',
    talk: [['nour', 'Pleine mer à 12:58.'], ['basile', 'Alors on met à l’eau à dix heures.'], ['ines', 'J’ai la corde.'], ['nour', 'Heron sent encore la peinture.'], ['basile', 'Prenez des chaussettes sèches.'], ['ines', 'Et le grand thermos.'], ['nour', 'La cale est à nous dès neuf heures.'], ['basile', 'J’y suis à huit heures, alors.']] },
}
const face = who => `<svg viewBox="0 0 40 40" aria-hidden="true">${FACES[who]}</svg>`, safe = s => s.replace(/[&<>"]/g, c => `&#${c.charCodeAt()};`)

/** Runs the app in the elements of `places`, the same one in each. `said()` is called when something new is on the screen. */
export function harbour(places, lang, { calm = false, said = () => {} } = {}) {
  const t = strings[lang] ?? strings.en, log = t.talk.slice(0, 2).map(m => [...m]); let next = 2, clock = 0, going = false, speaker = 'basile'
  for (const e of places) e.innerHTML = `<header class="bar"><i></i><i></i><i></i><b>Harbour</b></header><div class="room"><span>${t.room}</span><div class="people">${['nour', 'basile', 'ines', 'you'].map(w => `<em data-who="${w}" title="${t.names[w]}">${face(w)}</em>`).join('')}</div></div><ol class="said"></ol><form><input type="text" maxlength="70" autocomplete="off" placeholder="${t.write}" aria-label="${t.write}"><button type="submit" aria-label="${t.send}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.2 7.6 13.6 2.4 9.4 13.6 7.4 8.8Z"/></svg></button></form>`
  const show = () => { for (const e of places) { e.querySelector('.said').innerHTML = log.slice(-4).map(([w, s], i, l) => `<li${i === l.length - 1 ? ' class="new"' : ''}><b>${t.names[w]}</b> ${safe(s)}</li>`).join(''); for (const f of e.querySelectorAll('[data-who]')) f.classList.toggle('on', f.dataset.who === speaker) } said() }
  const say = (who, text) => { log.push([who, text]); speaker = who === 'you' ? '' : who; show() }
  const later = ms => { clearTimeout(clock); if (going && !calm) clock = setTimeout(() => { say(...t.talk[next++ % t.talk.length]); later(3600 + 1500 * (next % 3)) }, ms) }
  for (const e of places) { const box = e.querySelector('input'); box.addEventListener('input', () => { for (const o of places) if (o !== e) o.querySelector('input').value = box.value }); e.querySelector('form').addEventListener('submit', v => { v.preventDefault(); const s = box.value.trim(); if (!s) return; for (const o of places) o.querySelector('input').value = ''; say('you', s); clearTimeout(clock); clock = setTimeout(() => { say('basile', t.answer); later(5200) }, 1100) }) }
  show(); return { resume() { if (!going) { going = true; later(2600) } }, pause() { going = false; clearTimeout(clock) } }
}
