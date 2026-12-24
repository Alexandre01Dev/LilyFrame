// The chat: bubbles, and a boat. On the telephone
import { $, $$, clock, line, face, HULL } from './tools.js'
const PICTURE = `<svg class="boat" viewBox="0 0 300 180" aria-hidden="true"><path fill="#BDE8F8" d="M0 0H300V180H0Z"/>${HULL}<path fill="#2E6BE6" d="M0 136Q25 126 50 136T100 136T150 136T200 136T250 136T300 136V180H0Z"/></svg>`
export default {
  id: 'talk', device: 'phone', near: 1, small: [252, 252], glow: '#17B26A', name: { en: 'Harbour', fr: 'Harbour' },
  words: {
    en: { write: n => `Write to ${n}`, send: 'Send', list: 'Conversations', here: 'online', people: [
      ['nour', 'Nour', [['nour', 'The paint is dry.'], ['you', 'And in the water?'], ['nour', 'She floats!', 1], ['you', 'I’m coming!']], ['See you at ten, then.', 'Bring a towel.', 'Ha! Of course.']],
      ['basile', 'Basile', [['basile', 'Nine knots, from the south-west.'], ['you', 'Enough for us.'], ['basile', 'I’ll bring the rope.']], ['And the anchor?', 'I had forgotten the anchor.', 'Good.']],
      ['ines', 'Inès', [['you', 'Who brings lunch?'], ['ines', 'I have oranges.'], ['ines', 'Only oranges.']], ['Fine. And bread.', 'No pineapple.', 'See you tomorrow!']],
      ['you', 'The club', [['nour', 'Ten o’clock at the slip.'], ['ines', 'Eleven?'], ['basile', 'The tide won’t wait.']], ['Ten it is.', 'Who has the key?', 'It is under the pebble.']]] },
    fr: { write: n => `Écrire à ${n}`, send: 'Envoyer', list: 'Conversations', here: 'en ligne', people: [
      ['nour', 'Nour', [['nour', 'La peinture est sèche.'], ['you', 'Et dans l’eau ?'], ['nour', 'Elle flotte !', 1], ['you', 'J’arrive !']], ['À dix heures, alors.', 'Prends une serviette.', 'Ha ! Bien sûr.']],
      ['basile', 'Basile', [['basile', 'Neuf nœuds, de sud-ouest.'], ['you', 'Ça nous suffit.'], ['basile', 'J’apporte la corde.']], ['Et l’ancre ?', 'J’avais oublié l’ancre.', 'Parfait.']],
      ['ines', 'Inès', [['you', 'Qui apporte à manger ?'], ['ines', 'J’ai des oranges.'], ['ines', 'Que des oranges.']], ['Bon, et du pain.', 'Pas d’ananas.', 'À demain !']],
      ['you', 'Le club', [['nour', 'Dix heures à la cale.'], ['ines', 'Onze ?'], ['basile', 'La marée n’attend pas.']], ['Va pour dix heures.', 'Qui a la clé ?', 'Elle est sous le galet.']]] },
  },
  html: t => `<i class="wash" data-key="box"></i><header><button type="button" class="back" aria-label="${t.list}">${line('<path d="M14.500 5L7.500 12L14.500 19"/>')}</button><i class="who"></i><b></b><em>${t.here}</em></header><ol class="thread" aria-live="polite"></ol><form><input autocomplete="off" maxlength="200" enterkeyhint="send"><button type="submit" aria-label="${t.send}">${line('<path d="M12 19V5.500M5.500 12L12 5.500L18.500 12"/>')}</button></form><nav aria-label="${t.list}" inert><h2>${t.list}</h2>${t.people.map(([who, name], i) => `<button type="button" data-with="${i}"><i class="${who}">${face(who)}</i><span><b>${name}</b><em></em></span></button>`).join('')}</nav>`,
  mount(e, changed, t) {
    const list = t.people.map(([who, name, said, next]) => ({ who, name, said: said.map(m => [...m]), next, n: 0, typing: false })), thread = $('.thread', e), input = $('input', e), nav = $('nav', e); let on = 0
    const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;'), draw = () => {
      const p = list[on], last = p.said.length - 1; thread.innerHTML = p.said.map(([who, text, boat], i) => { const key = on === 0 && (boat || i === 3); return `<li class="${who === 'you' ? 'me' : 'them'}${key ? ' key' : ''}"><div class="bubble${boat ? ' seen' : ''}"${key ? ' data-key' : ''}>${boat ? PICTURE : ''}<p>${safe(text)}</p></div></li>` }).join('') + (p.typing ? '<li class="them typing"><div class="bubble"><u></u><u></u><u></u></div></li>' : ''); thread.scrollTop = 1e6; input.placeholder = t.write(p.name); input.setAttribute('aria-label', input.placeholder)
      $('header .who', e).innerHTML = face(p.who); $('header .who', e).className = `who ${p.who}`; $('header b', e).textContent = p.name; $$('nav button', e).forEach((b, i) => { b.setAttribute('aria-current', i === on); $('em', b).textContent = list[i].said.at(-1)[1] }); changed()
    }
    const leaf = v => { e.classList.toggle('lists', v); nav.inert = !v; if (v) $(`nav [data-with="${on}"]`, e).focus({ preventScroll: true }); setTimeout(changed, 320); changed() }
    $('.back', e).addEventListener('click', () => leaf(true)); nav.addEventListener('click', m => { const b = m.target.closest('button'); if (b) { on = +b.dataset.with; draw(); leaf(false); $('.back', e).focus({ preventScroll: true }) } }); nav.addEventListener('keydown', m => { if (m.key === 'Escape') { leaf(false); $('.back', e).focus({ preventScroll: true }) } })
    $('form', e).addEventListener('submit', m => { m.preventDefault(); const text = input.value.trim(), p = list[on]; if (!text) return; input.value = ''; p.said.push(['you', text]); draw(); if (p.typing) return; setTimeout(() => { p.typing = true; draw(); setTimeout(() => { p.typing = false; p.said.push([p.who === 'you' ? 'basile' : p.who, p.next[p.n++ % p.next.length]]); draw() }, 1300) }, 600) }); draw()
    return { shape(mode) { if (mode === 'small') { on = 0; e.classList.remove('lists'); nav.inert = true; draw() } thread.scrollTop = 1e6 } }
  },
}
