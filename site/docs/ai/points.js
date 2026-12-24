// Who drew this point of the page? Seven points of a picture, and what `inspect_paint_at` answered for each on 24 December 2026.
// An answer lists what was drawn there, the topmost first: its kind, the element, the colour, and its box [x, y, width, height].
// They are written by make/build.py from the recorded answers. FrogLight draws an SVG as a picture, which has no colour of its own.
const answers = {
  en: [
    { x: 420, y: 229, items: [['rect', 'li', '#A3C3D1', [304, 229, 384, 1]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 40, y: 150, items: [['image', 'svg', '', [31, 89, 242, 242]], ['ring', 'div.pizza', '#C97B2E', [32, 90, 240, 240]], ['rect', 'div.pizza', '#FFC94A', [32, 90, 240, 240]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 240, y: 210, items: [['image', 'svg', '', [31, 89, 242, 242]], ['rect', 'div.pizza', '#D1382A', [208, 184, 34, 34]], ['rect', 'div.pizza', '#FFC94A', [32, 90, 240, 240]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 97, y: 160, items: [['image', 'svg', '', [31, 89, 242, 242]], ['rect', 'div.pizza', '#D1382A', [80, 143, 34, 34]], ['rect', 'div.pizza', '#FFC94A', [32, 90, 240, 240]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 312, y: 121, items: [['glyph', 'b#coming', '#152B45', [304, 112, 15, 17]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 340, y: 190, items: [['rect', 'input#who', '#F9FCFD', [304, 169, 104, 42]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 640, y: 190, items: [['glyph', 'button', '#F9FCFD', [627, 186, 14.5, 10.5]], ['rect', 'button', '#152B45', [560, 169, 123.5, 42]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
  ],
  fr: [
    { x: 420, y: 229, items: [['rect', 'li', '#A3C3D1', [304, 229, 384, 1]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 40, y: 150, items: [['image', 'svg', '', [31, 89, 242, 242]], ['ring', 'div.pizza', '#C97B2E', [32, 90, 240, 240]], ['rect', 'div.pizza', '#FFC94A', [32, 90, 240, 240]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 240, y: 210, items: [['image', 'svg', '', [31, 89, 242, 242]], ['rect', 'div.pizza', '#D1382A', [208, 184, 34, 34]], ['rect', 'div.pizza', '#FFC94A', [32, 90, 240, 240]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 97, y: 160, items: [['image', 'svg', '', [31, 89, 242, 242]], ['rect', 'div.pizza', '#D1382A', [80, 143, 34, 34]], ['rect', 'div.pizza', '#FFC94A', [32, 90, 240, 240]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 312, y: 121, items: [['glyph', 'b#coming', '#152B45', [304, 112, 15, 17]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 340, y: 190, items: [['rect', 'input#who', '#F9FCFD', [304, 169, 104, 42]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
    { x: 600, y: 190, items: [['glyph', 'button', '#F9FCFD', [596.5, 186, 10.5, 10.5]], ['rect', 'button', '#152B45', [560, 169, 93, 42]], ['rect', '', '#CDE3EC', [-1, -1, 722, 422]]] },
  ],
}
const lang = document.documentElement.lang, size = { width: 720, height: 420 }, t = {
  en: { choose: 'A point of the page', point: (x, y) => `The point ${x}, ${y}`, page: 'the page', kinds: { rect: 'a rectangle', ring: 'a border', glyph: 'a letter', image: 'a picture' }, box: (w, h) => `${w} by ${h}`, picture: 'The finished page, 720 by 420' },
  fr: { choose: 'Un point de la page', point: (x, y) => `Le point ${x}, ${y}`, page: 'la page', kinds: { rect: 'un rectangle', ring: 'une bordure', glyph: 'une lettre', image: 'une image' }, box: (w, h) => `${w} sur ${h}`, picture: 'La page finie, 720 sur 420' },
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
  list.innerHTML = items.map(([kind, element, colour, box], n) => `<li data-n="${n}"><i${colour ? ` style="background:${colour}"` : ' class="none"'}></i><b>${element || t.page}</b><span>${t.kinds[kind]}</span><code>${colour}</code><code>${t.box(number(box[2]), number(box[3]))}</code></li>`).join('')
  show(items[0][3]); list.onpointerover = e => { const li = e.target.closest('li'); li && show(items[li.dataset.n][3]) }; list.onpointerleave = () => show(items[0][3])
}
root.addEventListener('change', e => choose(+e.target.value)); choose(0)
