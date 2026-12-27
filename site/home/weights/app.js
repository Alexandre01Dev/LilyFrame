// The small app that floats twice: a chat between friends. One state, two windows: what one writes in the first
// is in the second. It is a page like another, and the one that will be weighed on every system.
// Everyone is Froglet's mascot, its own head (froglet-identite/mascotte/01-debout.svg), told apart by one flat thing each.
const HEAD = 'M102.3 292C111.4 236.1 123.2 181.5 137.1 128.5C143.9 102.7 166.9 84.5 193.6 83.8L568.4 74C577.7 73.8 586.2 79.4 589.5 88.1C592.9 96.8 590.4 106.7 583.3 112.7C512 172 343.7 238.9 215.4 283.7C189.4 292.7 178 302 170 324C152 350 106.3 336 102.3 292Z'
const frog = (disc, skin, more = '') => `<circle cx="20" cy="20" r="20" fill="${disc}"/><g transform="translate(-4.4 6.8) scale(.07)"><path fill="${skin}" d="${HEAD}"/><circle cx="282" cy="104" r="62" fill="#FFD25A"/><rect x="272" y="78" width="54" height="54" rx="9" fill="#173D2B"/><circle cx="312" cy="92" r="8.8" fill="#fff"/>${more}</g>`
export const FACES = { // a water lily behind the eye, a tuft of moss, another green, and nothing for the visitor
  lily: frog('#173D2B', '#97D44E', `<g transform="translate(168 108) scale(3.6)"><g fill="#F78BB6">${[0, 60, 120, 180, 240, 300].map(a => `<path transform="rotate(${a})" d="M0 0Q15-10 0-22Q-15-10 0 0"/>`).join('')}</g><circle r="6" fill="#FFD25A"/></g>`),
  moss: frog('#173D2B', '#6FAE33', '<path fill="#B9E37A" d="M112 206A33 33 0 0 1 106 146A35 35 0 0 1 138 88A36 36 0 0 1 206 64A30 30 0 0 1 214 116Q160 122 146 190A30 30 0 0 1 112 206Z"/>'),
  mint: frog('#173D2B', '#35C2AE'), you: frog('#F8FBF2', '#86C440'),
}
export const strings = {
  en: { room: 'Everyone', names: { lily: 'Lily', moss: 'Moss', mint: 'Mint', you: 'You' }, write: 'Write to everyone', send: 'Send', answer: 'Got it, in both windows.',
    talk: [['lily', 'Lily pad ordered.'], ['moss', 'How many slices?'], ['mint', 'With flies.'], ['lily', 'Without.'], ['moss', 'Where is it?'], ['mint', 'On its way.'], ['lily', 'It’s here!'], ['moss', 'There’s a slice missing.']] },
  fr: { room: 'Tout le monde', names: { lily: 'Lily', moss: 'Moss', mint: 'Mint', you: 'Vous' }, write: 'Écrire à tout le monde', send: 'Envoyer', answer: 'Bien reçu, dans les deux fenêtres.',
    talk: [['lily', 'Nénuphar prêt.'], ['moss', 'On coupe en 4 ?'], ['mint', 'Avec des mouches.'], ['lily', 'Sans.'], ['moss', 'Il est où ?'], ['mint', 'En route.'], ['lily', 'Il est arrivé !'], ['moss', 'Et ma part ?']] },
}
const face = who => `<svg viewBox="0 0 40 40" aria-hidden="true">${FACES[who]}</svg>`, safe = s => s.replace(/[&<>"]/g, c => `&#${c.charCodeAt()};`)

/** Runs the app in the elements of `places`, the same one in each. `said()` is called when something new is on the screen. */
export function chat(places, lang, { calm = false, said = () => {} } = {}) {
  const t = strings[lang] ?? strings.en, log = t.talk.slice(0, 2).map(m => [...m]); let next = 2, clock = 0, going = false, speaker = 'moss'
  for (const e of places) e.innerHTML = `<header class="bar"><i></i><i></i><i></i><b>Chat</b><b class="one">Hello World!</b></header><p class="one">Hello World!</p><div class="room"><span>${t.room}</span><div class="people">${['lily', 'moss', 'mint', 'you'].map(w => `<em data-who="${w}" title="${t.names[w]}">${face(w)}</em>`).join('')}</div></div><ol class="said"></ol><form><input type="text" maxlength="70" autocomplete="off" placeholder="${t.write}" aria-label="${t.write}"><button type="submit" aria-label="${t.send}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.2 7.6 13.6 2.4 9.4 13.6 7.4 8.8Z"/></svg></button></form>`
  const show = () => { for (const e of places) { e.querySelector('.said').innerHTML = log.slice(-4).map(([w, s], i, l) => `<li${i === l.length - 1 ? ' class="new"' : ''}><b>${t.names[w]}</b> ${safe(s)}</li>`).join(''); for (const f of e.querySelectorAll('[data-who]')) f.classList.toggle('on', f.dataset.who === speaker) } said() }
  const say = (who, text) => { log.push([who, text]); speaker = who === 'you' ? '' : who; show() }
  const later = ms => { clearTimeout(clock); if (going && !calm) clock = setTimeout(() => { say(...t.talk[next++ % t.talk.length]); later(3600 + 1500 * (next % 3)) }, ms) }
  for (const e of places) { const box = e.querySelector('input'); box.addEventListener('input', () => { for (const o of places) if (o !== e) o.querySelector('input').value = box.value }); e.querySelector('form').addEventListener('submit', v => { v.preventDefault(); const s = box.value.trim(); if (!s) return; for (const o of places) o.querySelector('input').value = ''; say('you', s); clearTimeout(clock); clock = setTimeout(() => { say('moss', t.answer); later(5200) }, 1100) }) }
  show(); return { resume() { if (!going) { going = true; later(2600) } }, pause() { going = false; clearTimeout(clock) } }
}
