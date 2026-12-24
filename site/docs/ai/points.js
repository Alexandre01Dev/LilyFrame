// Who drew this point of the page? Seven points of a picture, and what `inspect_paint_at` answered for each on 24 December 2026.
// An answer lists what was drawn there, the topmost first: its kind, the element, the colour, and its box [x, y, width, height].
const answers = {
  en: [
    { x: 400, y: 240, items: [['rect', 'li', '#D9B63C', [278, 239.5, 410, 1]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 24, y: 74, items: [['rect', 'div.pot', '#1D2B53', [15, 66, 244, 16]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 137, y: 48, items: [['rect', 'div#empty', '#FBE8A6', [41, 32, 192, 33.5]], ['rect', 'div.pot', '#B3264F', [32, 32, 210, 199]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 137, y: 150, items: [['rect', 'div.pot', '#B3264F', [32, 32, 210, 199]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 404, y: 129, items: [['glyph', 'p#left', '#1D2B53', [399, 120, 8.5, 16]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 340, y: 200, items: [['rect', 'input#who', '#FFF8DF', [278, 179.5, 170, 42]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 640, y: 203, items: [['glyph', 'button', '#FFF8DF', [634, 196.5, 9, 10.5]], ['rect', 'button', '#1D2B53', [532, 179.5, 127.5, 42]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
  ],
  fr: [
    { x: 400, y: 240, items: [['rect', 'li', '#D9B63C', [278, 239.5, 410, 1]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 24, y: 74, items: [['rect', 'div.pot', '#1D2B53', [15, 66, 244, 16]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 137, y: 48, items: [['rect', 'div#empty', '#FBE8A6', [41, 32, 192, 33.5]], ['rect', 'div.pot', '#B3264F', [32, 32, 210, 199]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 137, y: 150, items: [['rect', 'div.pot', '#B3264F', [32, 32, 210, 199]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 419, y: 129, items: [['glyph', 'p#left', '#1D2B53', [413, 122.5, 11.5, 13.5]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 340, y: 200, items: [['rect', 'input#who', '#FFF8DF', [278, 179.5, 170, 42]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
    { x: 608, y: 203, items: [['glyph', 'button', '#FFF8DF', [604, 196.5, 9.5, 11]], ['rect', 'button', '#1D2B53', [532, 179.5, 97, 42]], ['rect', '', '#F5D362', [-1, -1, 722, 422]]] },
  ],
}
const lang = document.documentElement.lang, size = { width: 720, height: 420 }, t = {
  en: { choose: 'A point of the page', point: (x, y) => `The point ${x}, ${y}`, page: 'the page', kinds: { rect: 'a rectangle', shape: 'a border', glyph: 'a letter' }, box: (w, h) => `${w} by ${h}`, picture: 'The finished page, 720 by 420' },
  fr: { choose: 'Un point de la page', point: (x, y) => `Le point ${x}, ${y}`, page: 'la page', kinds: { rect: 'un rectangle', shape: 'une bordure', glyph: 'une lettre' }, box: (w, h) => `${w} sur ${h}`, picture: 'La page finie, 720 sur 420' },
}[lang], number = n => String(n).replace('.', lang === 'fr' ? ',' : '.'), percent = (n, of) => 100 * n / of + '%'
const root = document.querySelector('.points')
root.innerHTML = `<div class="points-page"><div class="screen"><img src="${root.dataset.picture}" width="1440" height="840" alt="${t.picture}"><span class="outline"></span>
<div role="radiogroup" aria-label="${t.choose}">${answers[lang].map(({ x, y }, i) => `<label style="left:${percent(x, size.width)};top:${percent(y, size.height)}"><input type="radio" name="point" value="${i}" aria-label="${t.point(x, y)}"${i ? '' : ' checked'}><i></i></label>`).join('')}</div></div><span class="water" aria-hidden="true"></span></div>
<figure class="block asks"><figcaption class="head"><span></span></figcaption><ol class="body drawn" aria-live="polite"></ol></figure>`
root.querySelector('.water').append(Object.assign(root.querySelector('img').cloneNode(), { alt: '' }))
const head = root.querySelector('.head span'), list = root.querySelector('.drawn'), outline = root.querySelector('.outline')
// the box of what is pointed at in the answer, or of the topmost thing
const show = ([x, y, w, h]) => { const right = Math.min(size.width, x + w), low = Math.min(size.height, y + h); x = Math.max(0, x); y = Math.max(0, y); Object.assign(outline.style, { left: percent(x, size.width), top: percent(y, size.height), width: percent(right - x, size.width), height: percent(low - y, size.height) }) }
const choose = i => {
  const { x, y, items } = answers[lang][i]
  head.innerHTML = `<b>inspect_paint_at</b> <span class="args"><span class="c-pu">{</span><span class="c-pr">"x"</span>: <span class="c-nu">${x}</span>, <span class="c-pr">"y"</span>: <span class="c-nu">${y}</span><span class="c-pu">}</span></span>`
  list.innerHTML = items.map(([kind, element, colour, box], n) => `<li data-n="${n}"><i style="background:${colour}"></i><b>${element || t.page}</b><span>${t.kinds[kind]}</span><code>${colour}</code><code>${t.box(number(box[2]), number(box[3]))}</code></li>`).join('')
  show(items[0][3]); list.onpointerover = e => { const li = e.target.closest('li'); li && show(items[li.dataset.n][3]) }; list.onpointerleave = () => show(items[0][3])
}
root.addEventListener('change', e => choose(+e.target.value)); choose(0)
