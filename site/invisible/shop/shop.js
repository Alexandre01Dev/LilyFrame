// The shelf: asked for once the page is there, as many shops do. Without this script, the page is empty.
const lang = new URLSearchParams(location.search).get('lang') === 'fr' ? 'fr' : 'en', DRAW = {
  can: '<path d="M26 44h44v46a8 8 0 0 1-8 8H34a8 8 0 0 1-8-8z" fill="#4F9B74"/><path d="M70 60l22-20 6 6-24 34z" fill="#3E8261"/><path d="M88 34l16 14-5 5-16-13z" fill="#4F9B74"/><path d="M32 44c0-26 34-26 34 0" fill="none" stroke="#3E8261" stroke-width="6"/>',
  shears: '<path d="M54 58L78 12c8 10 4 28-14 48z" fill="#AEBCC0"/><path d="M50 58L30 14c-8 12-2 30 12 48z" fill="#8FA0A5"/><path d="M46 60c-14 10-18 22-16 38M58 60c14 10 18 22 16 38" fill="none" stroke="#D8573C" stroke-width="10" stroke-linecap="round"/><circle cx="52" cy="58" r="6" fill="#4C5B60"/>',
  pot: '<path d="M22 40h60v14H22z" fill="#C9683F"/><path d="M28 54h48l-7 42H35z" fill="#DB7D50"/><path d="M52 40c-4-14-16-20-26-18 2 12 12 18 26 18zM52 40c2-18 14-26 28-24 0 14-12 24-28 24z" fill="#5CA777"/>',
  gloves: '<path d="M22 58c-8-10-4-18 4-12l6 6V26c0-8 9-8 10 0v-6c0-8 10-8 10 0v6c1-7 10-7 10 1v7c2-5 9-4 9 3v26c0 8-4 12-6 16H36c-2-6-8-12-14-21z" fill="#E6B24A"/><path d="M36 84h30v14H36z" fill="#B9822A"/>',
}
document.documentElement.lang = lang
// `late`: milliseconds before it asks, to photograph the page as it is before its script has filled it.
new Promise(go => setTimeout(go, +new URLSearchParams(location.search).get('late') || 0)).then(() => fetch('stock.json')).then(answer => answer.json()).then(({ name, stock, items }) => {
  document.title = document.getElementById('name').textContent = name[lang]
  const field = document.getElementById('search'), plain = v => v.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase(), show = () => { document.getElementById('shelf').innerHTML = items.filter(i => plain(i[lang]).includes(plain(field.value))).map(i => `<article><svg viewBox="0 0 104 104" aria-hidden="true">${DRAW[i.draw]}</svg><div><h2>${i[lang]}</h2><p class="price">${i.price[lang]}</p><p class="stock${i.left ? '' : ' none'}">${stock[lang][i.left ? 0 : 1]}</p></div></article>`).join('') }
  field.ariaLabel = field.placeholder = lang === 'fr' ? 'Chercher' : 'Search'; field.addEventListener('input', show); show()
})
