// The Electron app to rebuild: a team talks, on the office PC and on the old laptop of a colleague. The same furniture shop as in the orders, invented.
// What one writes on the first arrives on the second; a lamp asked for in the conversation appears in the shop window.
import { ART } from './apps.js'
export const WORDS = {
  en: { team: 'The team', to: 'Reply', again: 'Start over', you: 'You', writes: n => `${n} is writing`, says: (n, t) => `${n}: ${t}`, pc: 'An office computer: the team’s messages', laptop: 'An old laptop: the same messages, at Lina’s', picture: ['The shop window: a sofa, a chair and a shelf', 'The shop window, with a lamp that is on'],
    rooms: [
      { name: 'Shop window', say: [['hugo', 'We open tomorrow. How is the window?'], ['lina', 'It is ready, look.', 1]], ask: [['Could you add a lamp?', { say: [['lina', 'With the lamp, then.', 2]], ask: [['Perfect, thank you!', { say: [['hugo', 'I’ll take a photo for the site.']] }]] }], ['It looks great!', { say: [['hugo', 'I’ll take a photo for the site.']] }]] },
      { name: 'Workshop', say: [['hugo', 'The round table is varnished.'], ['lina', 'Is it still drying?']], ask: [['Yes, it goes out after that.', { say: [['hugo', 'I’ll get the van ready.']] }]] },
      { name: 'Lunch', say: [['lina', 'Who is coming to the market?']], ask: [['I am!', { say: [['lina', 'Let’s go together.']] }], ['Not today', { say: [['lina', 'I’ll bring you something.']] }]] }] },
  fr: { team: 'L’équipe', to: 'Répondre', again: 'Recommencer', you: 'Vous', writes: n => `${n} écrit`, says: (n, t) => `${n} : ${t}`, pc: 'Un PC de bureau : les messages de l’équipe', laptop: 'Un vieux portable : les mêmes messages, chez Lina', picture: ['La vitrine : un canapé, une chaise et une bibliothèque', 'La vitrine, avec une lampe allumée'],
    rooms: [
      { name: 'Vitrine', say: [['hugo', 'On ouvre demain. La vitrine avance ?'], ['lina', 'Elle est prête, regardez.', 1]], ask: [['On ajoute une lampe ?', { say: [['lina', 'Avec la lampe, alors.', 2]], ask: [['Parfait, merci !', { say: [['hugo', 'Je la prends en photo pour le site.']] }]] }], ['Elle est très belle !', { say: [['hugo', 'Je la prends en photo pour le site.']] }]] },
      { name: 'Atelier', say: [['hugo', 'La table ronde est vernie.'], ['lina', 'Elle sèche encore ?']], ask: [['Oui, elle part après.', { say: [['hugo', 'Je prépare le camion.']] }]] },
      { name: 'Midi', say: [['lina', 'Qui vient au marché ?']], ask: [['Moi !', { say: [['lina', 'On part ensemble, alors.']] }], ['Pas aujourd’hui', { say: [['lina', 'Je vous rapporte quelque chose.']] }]] }] },
}
const WHO = { lina: ['Lina', '#C9622F'], hugo: ['Hugo', '#2F7D5B'], you: ['', '#2F5BD0'] }, put = (k, x, y, s) => `<svg x="${x}" y="${y}" width="${s}" height="${s}" viewBox="0 0 64 64">${ART[k]}</svg>`
/** The shop window, as a picture in the conversation; the second time the lamp is there, and it is on. */
const shot = n => `<svg viewBox="0 0 320 176"><path d="M0 0h320v176H0z" fill="${n > 1 ? '#F1D7A4' : '#D9D3C4'}"/><path d="M0 134h320v42H0z" fill="${n > 1 ? '#B5793F' : '#94765A'}"/>${n > 1 ? '<path d="M214 60h52l44 92H170z" fill="#FFF3C4" opacity=".7"/>' : ''}${put('shelf', 14, 42, 104)}${put('sofa', 92, 66, 92)}${n > 1 ? put('lamp', 194, 24, 124) : ''}${put('chair', n > 1 ? 262 : 222, 78, 74)}<path d="M0 0h320v20H0z" fill="#23405C"/><path d="M0 20h320a20 11 0 0 1-40 0 20 11 0 0 1-40 0 20 11 0 0 1-40 0 20 11 0 0 1-40 0 20 11 0 0 1-40 0 20 11 0 0 1-40 0 20 11 0 0 1-40 0 20 11 0 0 1-40 0z" fill="#C9622F"/></svg>`

export function chat(lang, { tell }) {
  const w = WORDS[lang] ?? WORDS.en, name = by => by === 'you' ? w.you : WHO[by][0], face = by => `<i class="face" style="background:${WHO[by][1]}" aria-hidden="true">${name(by)[0]}</i>`; let rooms = [], at = 0, typing = '', timer = 0
  const pc = document.createElement('section'), laptop = document.createElement('section'); pc.className = 'shop chat'; laptop.className = 'shop chat hers'; pc.setAttribute('aria-label', w.pc); laptop.setAttribute('aria-label', w.laptop)
  pc.innerHTML = `<div class="rooms"><h4>${w.team}</h4>${w.rooms.map((r, i) => `<button type="button" data-r="${i}">${r.name}<i></i></button>`).join('')}</div><header><h5></h5><p class="faces">${face('lina')}${face('hugo')}${face('you')}</p></header><div class="thread" tabindex="-1"></div><div class="answers" role="group" aria-label="${w.to}"></div>`
  laptop.innerHTML = `<header><h4></h4><p class="faces">${face('you')}${face('hugo')}${face('lina')}</p></header><div class="thread"></div>`
  const both = [[pc, 'you'], [laptop, 'lina']], threads = both.map(([e]) => e.querySelector('.thread')), answers = pc.querySelector('.answers'), tabs = [...pc.querySelectorAll('.rooms button')], room = () => rooms[at]
  const line = ([by, text, art], me, late) => { const e = document.createElement('div'); e.className = `msg${by === me ? ' mine' : ''}${late ? ' late' : ''}`; e.innerHTML = `<div>${by === me ? '' : face(by)}<p><span class="who">${name(by)}</span><span class="text">${text}</span>${art ? `<span class="shot" role="img" aria-label="${w.picture[art - 1]}">${shot(art)}</span>` : ''}</p></div>`; return e }
  const dots = () => threads.forEach((t, i) => { t.querySelector('.dots')?.remove(); if (typing && typing !== both[i][1]) { const e = document.createElement('div'); e.className = 'msg dots'; e.innerHTML = `<div>${face(typing)}<p aria-label="${w.writes(name(typing))}"><i></i><i></i><i></i></p></div>`; t.append(e) } })
  // whoever answers from the keyboard waits in the conversation, and finds the next answers there
  const ask = () => { const on = answers.contains(document.activeElement) || document.activeElement === threads[0], r = room(), l = r.coming.length ? [] : r.ask; answers.innerHTML = l.map(([text], i) => `<button type="button" data-a="${i}">${text}</button>`).join('') || (r.coming.length ? '' : `<button type="button" data-a="again">${w.again}</button>`); if (on) (answers.querySelector('button') ?? threads[0]).focus({ preventScroll: true }) }
  const draw = () => { tabs.forEach((b, i) => { b.setAttribute('aria-current', i === at); b.classList.toggle('new', i !== at && !rooms[i].read) }); for (const [e, me] of both) { e.querySelector('header :is(h4,h5)').textContent = w.rooms[at].name; e.querySelector('.thread').replaceChildren(...room().seen.map(m => line(m, me))) } dots(); ask() }
  const add = m => { room().seen.push(m); typing = ''; dots(); threads.forEach((t, i) => t.append(line(m, both[i][1], true))); if (m[0] !== 'you') tell(w.says(name(m[0]), m[1])) }
  const send = i => { const r = room(), [text, then] = r.ask[i]; r.ask = then.ask ?? []; r.coming = [...then.say]; add(['you', text]); ask() }
  /** The colleagues answer: one sees them write, then the message is there. How long until the one after, in seconds. */
  const come = () => { const r = room(); if (!typing) { typing = r.coming[0][0]; dots(); return 1.2 } add(r.coming.shift()); ask(); return r.coming.length ? .9 : 1.9 }
  const free = () => { clearTimeout(timer); answers.querySelector('.pressed')?.classList.remove('pressed'); if (room().coming.length) timer = setTimeout(() => { const s = come(); if (room().coming.length) timer = setTimeout(free, s * 1000 - 400) }, 400) }
  const open = i => { clearTimeout(timer); const r = room(); typing = ''; r.seen.push(...r.coming.splice(0)); at = i; room().read = true; draw() }
  const again = () => { const r = w.rooms[at]; clearTimeout(timer); typing = ''; rooms[at] = { seen: [...r.say], coming: [], ask: r.ask, read: true }; draw() }
  pc.addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; if (b.dataset.r) return open(+b.dataset.r); if (b.dataset.a === 'again') return again(); send(+b.dataset.a); free() })
  const press = b => { b?.classList.add('pressed') }
  return {
    els: [pc, laptop], glow: ['#C3D2F2', '#B4C6EE'], free, stop: () => clearTimeout(timer),
    /** The conversation as the story begins: Hugo has asked, Lina is about to answer. `whole`: she has. */
    reset(whole) { clearTimeout(timer); typing = ''; at = 0; rooms = w.rooms.map(r => ({ seen: [...r.say], coming: [], ask: r.ask, read: false })); room().read = true; if (!whole) room().coming = room().seen.splice(1); draw() },
    next() {
      const r = room(); if (r.coming.length) return come(); if (!r.ask.length) return 0
      const b = answers.querySelector('button'); if (!b.classList.contains('pressed')) { press(b); return .3 } send(0); return 1
    },
  }
}
