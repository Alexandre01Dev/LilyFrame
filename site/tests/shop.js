// The shop of this page: one small app, used twice. make/make.mjs writes it into a folder, where LilyFrame tests it and photographs it; the page
// shows the very same one, live, on three screens. So what one sees being tested is what was tested.
export const LANGS = ['fr', 'en', 'de', 'es', 'it', 'pl'], PRICES = [14, 12, 9, 18]
export const WORDS = {
  fr: { shop: 'Jardin d’eau', find: 'Chercher', hint: 'rose, jaune…', add: 'Ajouter', cart: 'Votre panier', none: 'Votre panier est vide.', total: 'Total', more: 'Un de plus', order: 'Commander', mail: 'Votre e-mail', send: 'Envoyer', wrong: 'Il manque la fin de l’adresse.', names: ['Nénuphar rose', 'Nénuphar jaune', 'Nénuphar blanc', 'Lotus bleu'], notes: ['Pour un petit bassin', 'Aime le soleil', 'S’ouvre le matin', 'Pour un grand bassin'], word: 'rose' },
  en: { shop: 'Water Garden', find: 'Search', hint: 'pink, yellow…', add: 'Add', cart: 'Your cart', none: 'Your cart is empty.', total: 'Total', more: 'One more', order: 'Order', mail: 'Your email', send: 'Send', wrong: 'The end of the address is missing.', names: ['Pink water lily', 'Yellow water lily', 'White water lily', 'Blue lotus'], notes: ['For a small pond', 'Likes the sun', 'Opens in the morning', 'For a large pond'], word: 'pink' },
  de: { shop: 'Wassergarten', find: 'Suchen', hint: 'rosa, gelb…', add: 'Hinzufügen', cart: 'Ihr Warenkorb', none: 'Ihr Warenkorb ist leer.', total: 'Summe', more: 'Noch eine', order: 'Bestellen', mail: 'Ihre E-Mail', send: 'Senden', wrong: 'Das Ende der Adresse fehlt.', names: ['Rosa Seerose', 'Gelbe Seerose', 'Weiße Seerose', 'Blauer Lotus'], notes: ['Für kleine Teiche', 'Mag die Sonne', 'Öffnet sich morgens', 'Für große Teiche'], word: 'rosa' },
  es: { shop: 'Jardín de agua', find: 'Buscar', hint: 'rosa, amarillo…', add: 'Añadir', cart: 'Su carrito', none: 'Su carrito está vacío.', total: 'Total', more: 'Uno más', order: 'Comprar', mail: 'Su correo', send: 'Enviar', wrong: 'Falta el final de la dirección.', names: ['Nenúfar rosa', 'Nenúfar amarillo', 'Nenúfar blanco', 'Loto azul'], notes: ['Para un estanque pequeño', 'Le gusta el sol', 'Se abre por la mañana', 'Para un estanque grande'], word: 'rosa' },
  it: { shop: 'Giardino d’acqua', find: 'Cerca', hint: 'rosa, gialla…', add: 'Aggiungi', cart: 'Il tuo carrello', none: 'Il tuo carrello è vuoto.', total: 'Totale', more: 'Un’altra', order: 'Ordina', mail: 'La tua e-mail', send: 'Invia', wrong: 'Manca la fine dell’indirizzo.', names: ['Ninfea rosa', 'Ninfea gialla', 'Ninfea bianca', 'Loto blu'], notes: ['Per un laghetto piccolo', 'Ama il sole', 'Si apre al mattino', 'Per un laghetto grande'], word: 'rosa' },
  pl: { shop: 'Wodny ogród', find: 'Szukaj', hint: 'różowa, żółta…', add: 'Dodaj', cart: 'Twój koszyk', none: 'Twój koszyk jest pusty.', total: 'Razem', more: 'Jeszcze jedna', order: 'Zamów', mail: 'Twój e-mail', send: 'Wyślij', wrong: 'Brakuje końca adresu.', names: ['Różowa lilia', 'Żółta lilia', 'Biała lilia', 'Niebieski lotos'], notes: ['Do małego stawu', 'Lubi słońce', 'Otwiera się rano', 'Do dużego stawu'], word: 'różowa' },
}
export const euros = (n, l) => l === 'en' ? `€${n}` : `${n}\u00a0€`

// ---- the four flowers: petals in three rows, a leaf with its notch, still water
const INK = [['#FFC1DA', '#F2689F', '#C93F7C', '#FFE08A'], ['#FFF0A8', '#FFC73D', '#E39A15', '#FFF6D6'], ['#FFFFFF', '#E6EEF2', '#B9CBD6', '#FFD766'], ['#C6D9FF', '#6D95EE', '#3E63C4', '#FFE9A6']]
export const flower = (i, id = 'f') => {
  const [light, mid, dark, heart] = INK[i], n = v => +v.toFixed(1), petal = (turn, long, wide, fill) => `<path transform="rotate(${turn} 100 104)" d="M100 104C${n(100 - wide)} ${n(104 - long * .34)} ${n(100 - wide * .72)} ${n(104 - long * .8)} 100 ${n(104 - long)}C${n(100 + wide * .72)} ${n(104 - long * .8)} ${n(100 + wide)} ${n(104 - long * .34)} 100 104Z" fill="url(#${id}${i}${fill})"/>`
  const grad = (k, a, b) => `<linearGradient id="${id}${i}${k}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`
  return `<svg viewBox="0 0 200 130" aria-hidden="true"><defs>${grad('a', light, mid)}${grad('b', mid, dark)}${grad('l', '#5DBB78', '#227A49')}</defs><ellipse cx="100" cy="111" rx="86" ry="17" fill="#0B4A4A" opacity=".16"/><path d="M100 108L176 94C190 102 184 122 100 122C44 122 14 116 14 106C14 96 48 90 100 90C128 90 150 91 164 94Z" fill="url(#${id}${i}l)"/>${[-72, 72, -50, 50].map(t => petal(t, 66, 15, 'b')).join('')}${[-60, 60, -30, 30].map(t => petal(t, 74, 16, 'a')).join('')}${[-14, 14].map(t => petal(t, 80, 15, 'b')).join('')}${petal(0, 72, 17, 'a')}<circle cx="100" cy="99" r="8" fill="${heart}"/></svg>`
}

// ---- the page. `small`: the rule that asks how wide the window is, or how wide the screen that holds it
export const css = (small, dark = '') => `
.shop{display:flex;flex-direction:column;height:100%;background:var(--back);color:var(--ink);font:400 15px/1.3 Fira,sans-serif;--back:#F1F5F1;--card:#FFFFFF;--line:#DDE6E1;--ink:#12303A;--soft:#55707A;--go:#17503F;--on:#FFFFFF;--less:#DDEBE5;--water:#CFE8E6}
${dark}
.shop *{box-sizing:border-box;margin:0;padding:0}
.shop header{display:flex;align-items:center;gap:16px;height:58px;flex:none;padding:0 22px;background:var(--card);border-bottom:1px solid var(--line)}
.shop header b{font-size:20px;font-weight:500}
.shop form{display:flex;align-items:center;gap:10px;margin-left:auto;color:var(--soft)}
.shop input{width:190px;height:38px;padding:0 12px;border:1px solid var(--soft);border-radius:9px;background:var(--card);color:var(--ink);font:400 16px Fira,sans-serif}
.shop input:focus{outline:2px solid #2C8C78}
.shop main{display:flex;gap:16px;flex:1;min-height:0;padding:16px 22px}
.shop ul{list-style:none;flex:1;display:grid;grid-template-columns:1fr 1fr;gap:12px;align-content:start}
.shop li{padding:9px 9px 11px;border-radius:14px;background:var(--card);border:1px solid var(--line)}
.shop .pic{height:74px;border-radius:9px;background:var(--water);display:flex;justify-content:center;overflow:hidden}
.shop .pic svg{width:126px;height:82px;flex:none}
.shop h2{margin:7px 4px 0;font-size:17px;font-weight:500;line-height:1.2}
.shop li p{margin:0 4px;color:var(--soft);font-size:14px}
.shop .buy{display:flex;align-items:center;justify-content:space-between;margin:6px 0 0 4px}
.shop .buy b{font-size:18px;font-weight:500}
.shop button{height:34px;padding:0 14px;border:0;border-radius:9px;background:var(--go);color:var(--on);font:500 15px Fira,sans-serif}
.shop aside{width:226px;flex:none;padding:15px 17px 17px;border-radius:14px;background:var(--card);border:1px solid var(--line);display:flex;flex-direction:column}
.shop aside h2{margin:0 0 10px;font-size:19px}
.shop .what{padding-top:10px;border-top:1px solid var(--line);font-size:16px}
.shop .qty{display:flex;align-items:center;gap:12px;margin-top:8px}
.shop .qty button{background:var(--less);color:var(--go)}
.shop .n{min-width:12px;font-weight:500;font-size:20px}
.shop .mail{display:grid;gap:6px;margin-top:12px;color:var(--soft)}
.shop .mail input{width:100%}
.shop .wrong{min-height:20px;color:#C2303F;font-size:14px}
.shop .sum{display:flex;justify-content:space-between;align-items:baseline;margin-top:auto;padding-top:10px;font-size:16px}
.shop .sum strong{font-size:31px;font-weight:500;line-height:1.15}
.shop .order{margin-top:11px;height:44px;background:#F78BB6;color:#3B0B22;font-size:16px}
.shop .gone{display:none}
${small}(max-width:620px){
.shop main{flex-direction:column;gap:14px;padding:16px 18px 18px}
.shop header{padding:0 18px}
.shop ul{flex:1;min-height:0;overflow:hidden}
.shop .pic{height:104px}.shop .pic svg{width:172px;height:112px}
.shop aside{width:auto;min-height:204px}
}
${small}(max-width:400px){
.shop header{flex-direction:column;align-items:stretch;gap:9px;height:104px;padding:12px 14px 0}
.shop form{margin:0}.shop input{flex:1;width:60px}
.shop main{padding:12px 14px 14px;gap:12px}
.shop ul{gap:10px}
.shop li{padding:7px 7px 9px}
.shop h2{font-size:16px}.shop li p{display:none}
.shop .pic{height:74px}.shop .pic svg{width:114px;height:76px}
.shop li button{padding:0 9px;font-size:14px}
.shop .buy{margin-left:3px}.shop .buy b{font-size:16px}
.shop aside{min-height:206px;padding:13px 15px 15px}
}`
export const DARK = '--back:#0E1B20;--card:#17282F;--line:#2A414A;--ink:#EAF4F0;--soft:#9DB6BB;--go:#7FD9A0;--on:#0B2A1C;--less:#24434A;--water:#1D4048'
export const html = (l, id = 'f', prices = PRICES) => { const w = WORDS[l]; return `<header><b>${w.shop}</b><form><label for="${id}find">${w.find}</label><input id="${id}find" name="find" autocomplete="off" placeholder="${w.hint}"></form></header>
<main><ul>${w.names.map((n, i) => `<li><div class="pic">${flower(i, id || 'f')}</div><h2>${n}</h2><p>${w.notes[i]}</p><div class="buy"><b>${euros(prices[i], l)}</b><button type="button">${w.add}</button></div></li>`).join('')}</ul>
<aside><h2>${w.cart}</h2><p class="none">${w.none}</p><div class="line gone"><p class="what"></p><div class="qty"><span class="n">1</span><button type="button" class="more">${w.more}</button></div></div>
<div class="mail gone"><label for="${id}mail">${w.mail}</label><input id="${id}mail" name="mail" autocomplete="off"><p class="wrong" id="${id}wrong"></p></div>
<div class="sum"><span>${w.total}</span><strong id="${id}total">${euros(0, l)}</strong></div><button type="button" class="order">${w.order}</button></aside></main>` }

/** The shop at work. Written so that its own text can be put in the page that LilyFrame tests: it uses nothing from outside. */
export function start(root, { prices, before, after, send, wrong, bug }) {
  const $ = s => root.querySelector(s), all = s => [...root.querySelectorAll(s)], write = (s, t) => { $(s).textContent = t }, show = (s, on) => $(s).classList.toggle('gone', !on)
  let which = 0, count = 0, asked = false
  const total = () => write('.sum strong', before + count * prices[which] + after)
  $('header input').addEventListener('input', e => { const v = e.target.value.toLowerCase(); for (const li of all('li')) li.classList.toggle('gone', !li.querySelector('h2').textContent.toLowerCase().includes(v)) })
  all('li button').forEach((b, i) => b.addEventListener('click', () => { which = i; count = 1; show('.none', false); show('.line', true); write('.what', all('li h2')[i].textContent); write('.n', count); total() }))
  $('.more').addEventListener('click', () => { count += 1; write('.n', count); if (!bug) total() })
  $('.order').addEventListener('click', () => { if (!asked) { asked = true; show('.line', false); show('.none', false); show('.mail', true); write('.order', send) } else write('.wrong', /@[^.]+\.\w/.test($('.mail input').value) ? '' : wrong) })
  for (const f of all('form')) f.addEventListener('submit', e => e.preventDefault())
}
export const options = (l, bug = false, prices = PRICES) => ({ prices, before: l === 'en' ? '€' : '', after: l === 'en' ? '' : '\u00a0€', send: WORDS[l].send, wrong: WORDS[l].wrong, bug })

// ---- the test that the page shows, in the two languages one writes it in; the lines are those of the file that was run
export const NAME = { fr: 'deux nénuphars roses dans le panier', en: 'two pink water lilies in the cart' }
export const test = (l, kind) => { const w = WORDS[l], a = kind === 'ts' ? 'await ' : '', q = s => kind === 'ts' ? `'${s}'` : `"${s}"`, p = `  ${a}`; return [
  kind === 'ts' ? `test('${NAME[l] ?? 'order'}', async ({ page }) => {` : `test("${NAME[l] ?? 'order'}") {`,
  `${p}page.getByLabel(${q(w.find)}).fill(${q(w.word)});`,
  `${p}page.getByRole(${q('button')}, { name: ${q(w.add)} }).click();`,
  `${p}page.getByRole(${q('button')}, { name: ${q(w.more)} }).click();`,
  `${p}expect(page.locator(${q('#total')})).toHaveText(${q(euros(28, l))});`,
  kind === 'ts' ? '});' : '}'] }
