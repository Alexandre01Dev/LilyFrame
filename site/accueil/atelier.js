// Le Studio, sur un vrai projet : alder/site.moss est le fichier d'exemple de LilyFrame Studio.
// Les deux pages sont dessinees depuis ce fichier. Un geste change le fichier, le fichier change les pages.
import { min, max, borne, calme } from '../commun.js'
const $ = (s, e = document) => e.querySelector(s), ech = t => t.replace(/&/g, '&amp;').replace(/</g, '&lt;')

// ---- le fichier : des lignes, chacune avec ce qu'elle disait au depart
const cotes = v => { const p = v.trim().split(/\s+/); return [p[0], p[1] ?? p[0], p[2] ?? p[0], p[3] ?? p[1] ?? p[0]] }
const deCotes = s => s[3] !== s[1] ? s.join(' ') : s[2] !== s[0] ? `${s[0]} ${s[1]} ${s[2]}` : s[1] !== s[0] ? `${s[0]} ${s[1]}` : s[0]
class Fichier {
  constructor(texte) { this.lignes = texte.replace(/\n$/, '').split('\n').map(t => ({ t, avant: t })); this.passe = []; this.jetons = Object.fromEntries([...texte.match(/tokens \{([^}]*)\}/)[1].matchAll(/([\w-]+):\s*([^\n]+)/g)].map(m => [m[1], m[2].trim()])) }
  bloc(nom) { const a = this.lignes.findIndex(l => l.t === `style ${nom} {`); let b = a; while (this.lignes[b].t !== '}') b++; return [a, b] }
  lit(nom, prop, tel) { const [a, b] = this.bloc(nom); let v = ''; for (let i = a + 1; i < b; i++) { const m = this.lignes[i].t.match(/^ {4}([\w-]+): (.+)$/); if (m && m[1] === prop) v = m[2] } if (tel) { const l = this.mobile(nom); if (l) { const m = l.t.match(new RegExp(`[{;] ${prop}: ([^;}]+?)\\s*[;}]`)); if (m) v = m[1] } } return v }
  mobile(nom) { const [a, b] = this.bloc(nom); return this.lignes.slice(a, b).find(l => l.t.startsWith('    @mobile {')) }
  ecrit(nom, prop, v, tel) {
    const [a, b] = this.bloc(nom)
    if (!tel) { for (let i = a + 1; i < b; i++) { const m = this.lignes[i].t.match(/^ {4}([\w-]+): (.+)$/); if (m && m[1] === prop) { this.lignes[i].t = `    ${prop}: ${v}`; return } } const i = this.lignes.slice(a + 1, b).findIndex(l => /^ {4}[:@]/.test(l.t)); this.lignes.splice(i < 0 ? b : a + 1 + i, 0, { t: `    ${prop}: ${v}`, avant: null }); return }
    const l = this.mobile(nom), r = new RegExp(`([{;] ${prop}: )([^;}]+?)(\\s*[;}])`); if (!l) this.lignes.splice(b, 0, { t: `    @mobile { ${prop}: ${v} }`, avant: null }); else l.t = r.test(l.t) ? l.t.replace(r, `$1${v}$3`) : l.t.replace(/ \}$/, `; ${prop}: ${v} }`)
  }
  garde() { this.passe.push(this.lignes.map(l => ({ ...l }))) } annule() { const p = this.passe.pop(); if (p) this.lignes = p; return !!p }
  get changees() { return this.lignes.filter(l => l.t !== l.avant).length }
  // MOSS vers CSS, pour les seules regles de ce fichier
  css(tel) {
    const NOMS = { direction: 'flex-direction', justify: 'justify-content', align: 'align-items', grid: 'grid-template-columns', shrink: 'flex-shrink' }, val = (p, v) => { v = v.replace(/(^|\s)([a-z]+)(?=\s|$)/g, (m, e, n) => this.jetons[n] ? e + this.jetons[n] : m); return p === 'font' ? v.replace(/^(\S+) ([\d.]+) /, '$1/$2 ') : v }, regle = d => d.split(';').map(x => x.trim()).filter(Boolean).map(x => { const i = x.indexOf(':'), p = x.slice(0, i).trim(); return `${NOMS[p] || p}:${val(p, x.slice(i + 1).trim())}` }).join(';')
    let r = '', q = '', m = ''; const L = this.lignes.map(l => l.t); let ou = ''
    for (const t of L) { if (/^style (\w+) \{$/.test(t)) { ou = 'style'; q = `.${t.split(' ')[1]}{`; m = '' } else if (t === 'page {') ou = 'page'; else if (t === '}') { if (ou === 'style') r += q + '}' + m; ou = '' } else if (ou === 'page') { const x = t.trim().match(/^(.+?) \{(.+)\}$/); r += `${x[1] === 'body' ? ':host' : x[1]}{${regle(x[2])}}` } else if (ou === 'style') { const x = t.trim(); if (x.startsWith('@mobile')) { if (tel) m = q.slice(0, q.indexOf('{') + 1) + regle(x.slice(x.indexOf('{') + 1, -1)) + '}' } else if (!x.startsWith(':')) q += regle(x) + ';' } }
    return r
  }
}
const PAGE = `<main class="page"><header class="top"><a class="brand">Alder Mill</a><nav class="menu"><a>Bread</a><a>Flour</a><a>Visit</a></nav></header><section class="hero"><div class="words"><h1 class="title">Ground on Tuesday. Baked on Wednesday.</h1><p class="lead">We mill one tonne of wheat a week and sell what comes out of the oven.</p><a class="action">Order for Wednesday</a></div><svg class="wheel" viewBox="0 0 300 300"><g fill="none" stroke="#1c1b18" stroke-width="7"><circle cx="150" cy="150" r="118"/><circle cx="150" cy="150" r="88"/><circle cx="150" cy="150" r="20" fill="#1c1b18"/><path d="M150 20V130M150 170V280M20 150H130M170 150H280M58 58L136 136M164 164L242 242M242 58L164 136M136 164L58 242"/></g></svg></section><section class="list"><h2 class="heading">This week's bread</h2>${[['Wednesday loaf', 'Wheat, rye, 20 h rise', '1 kg', '€6.40'], ['Seeded tin', 'Sunflower, flax, oats', '700 g', '€5.20'], ['Buckwheat round', 'Naturally gluten free', '500 g', '€5.80'], ['Butter brioche', 'Saturday only', '400 g', '€7.00']].map(b => `<div class="row"><strong>${b[0]}</strong><span class="detail">${b[1]}</span><span class="weight">${b[2]}</span><span class="price">${b[3]}</span></div>`).join('')}</section><section class="figures"><div class="figure"><b class="number">1 t</b><p>of wheat milled each week, from two farms.</p></div><div class="figure"><b class="number">20 h</b><p>of slow rise before the oven.</p></div><div class="figure"><b class="number">9 km</b><p>from the field to the stone.</p></div></section></main>`
const NOMS = { top: 'Top', hero: 'Hero', list: 'List', figures: 'Figures', row: 'Row', words: 'Words', menu: 'Menu', wheel: 'Wheel' }, BORDS = ['haut', 'droite', 'bas', 'gauche']

export async function atelier(racine) {
  const F = new Fichier(await (await fetch(new URL('alder/site.moss', import.meta.url))).text()), scene = $('.scene', racine), code = $('.moss', racine), dit = $('.bilan', racine), annule = $('.annule', racine)
  const P = ['ordi', 'tel'].map((nom, i) => { const h = $('.' + nom, scene), r = h.attachShadow({ mode: 'open' }); r.innerHTML = `<style></style><style>:host{display:block;-webkit-user-select:none;user-select:none;cursor:default}*{box-sizing:content-box}</style>${PAGE}`; return { nom, tel: !!i, h, r, l: i ? 390 : 1200, k: 1 } })
  let choisi = 'action', page = racine.clientWidth < 860 ? P[1] : P[0], geste = null, survol = null, touche = false; const cadre = $('.choisi', scene), autre = $('.pareil', scene), vise = $('.vise', scene), fantome = $('.fantome', scene)
  const el = p => $('.' + choisi, p.r), px = v => v === 'edge' ? parseInt(F.jetons.edge) : parseInt(v) || 0
  // une boite, dans le repere de la scene
  const boite = (p, e) => { const a = scene.getBoundingClientRect(), b = e.getBoundingClientRect(); return [b.left - a.left, b.top - a.top, b.width, b.height] }, place = (d, [x, y, l, h]) => { d.style.cssText = `left:${x}px;top:${y}px;width:${l}px;height:${h}px`; d.hidden = false }
  const marque = () => {
    const e = el(page); place(cadre, boite(page, e)); $('.nom', cadre).textContent = NOMS[choisi] || e.textContent.slice(0, 26); const v = F.lit(choisi, 'padding', page.tel), c = cotes(v || '0').map(px), k = page.k
    cadre.querySelectorAll('.pad').forEach((d, i) => { const n = c[i] * k, prise = max(n, 12); d.hidden = !v; d.style.setProperty('--n', n + 'px'); d.style.setProperty('--p', prise + 'px'); d.setAttribute('aria-valuenow', c[i]); $('b', d).textContent = (i % 2 ? n > 21 : n > 15) ? c[i] : '' })
    $('.coin', cadre).hidden = choisi !== 'wheel'; const q = P.find(p => p !== page), a = el(q); autre.hidden = q.h.offsetParent === null || !a.getBoundingClientRect().width; if (!autre.hidden) place(autre, boite(q, a)); for (const p of P) $(`.legende[data-p="${p.nom}"]`, racine).setAttribute('aria-pressed', p === page)
  }
  let vieux = ''; const montre = suit => {
    for (const p of P) p.r.firstChild.textContent = F.css(p.tel); marque(); const [a, b] = F.bloc(choisi); code.innerHTML = F.lignes.map((l, i) => { const t = ech(l.t), dans = i >= a && i <= b, neuf = l.t !== l.avant; return `<li class="${dans ? 'la ' : ''}${neuf ? 'neuf' : ''}"><i>${i + 1}</i><code>${neuf ? souligne(l) : t || ' '}</code></li>` }).join('')
    const n = F.changees, reste = F.lignes.length - n; dit.textContent = n ? `${n} ligne${n > 1 ? 's' : ''} changée${n > 1 ? 's' : ''}. Les ${reste} autres n’ont pas bougé.` : `${reste} lignes, comme vous les avez écrites.`; annule.disabled = !F.passe.length; racine.classList.toggle('change', !!n); if (suit) va(a, b)
  }
  const souligne = l => { if (l.avant === null) return `<mark>${ech(l.t)}</mark>`; let i = 0, a = l.t.length, b = l.avant.length; while (i < a && l.t[i] === l.avant[i]) i++; while (a > i && b > i && l.t[a - 1] === l.avant[b - 1]) { a--; b-- } while (i > 0 && /[\w.]/.test(l.t[i - 1]) && /[\w.]/.test(l.t[i] || '')) i--; while (l.t[i] === ' ') i++; return ech(l.t.slice(0, i)) + `<mark>${ech(l.t.slice(i, a))}</mark>` + ech(l.t.slice(a)) }
  const va = (a, b) => { const v = code.parentNode, li = code.children[a]; const haut = li.offsetTop - max(12, (v.clientHeight - (b - a + 1) * li.offsetHeight) / 2); v.scrollTo({ top: haut, behavior: calme || !vieux ? 'auto' : 'smooth' }); vieux = choisi }
  const taille = () => { const petit = racine.clientWidth < 860, T = $('.table', racine).clientWidth, f = $('.source', racine).offsetWidth, deux = racine.clientWidth > 1180, k = min(.9, (T - f - 20) / (deux ? 1404 : 1200)); for (const p of P) { p.k = petit ? min(1, (racine.clientWidth - 36) / p.l) : k; p.h.style.transform = `scale(${p.k})`; p.h.parentNode.style.width = p.l * p.k + 'px' } scene.classList.toggle('petit', petit); scene.dataset.page = page.nom; scene.style.setProperty('--k', P[0].k); marque() }
  const prend = (nom, p) => { choisi = nom; page = p; scene.dataset.page = p.nom; taille(); montre(true) }
  // choisir
  for (const p of P) { const de = e => { const c = e.composedPath().find(n => n.classList && n.parentNode && [...n.classList].some(k => F.lignes.some(l => l.t === `style ${k} {`)) && !n.classList.contains('page') && !n.classList.contains('words')); return c && c.classList[0] }; p.r.addEventListener('pointermove', e => { const n = de(e), v = n && e.composedPath().find(x => x.classList && x.classList.contains(n)); survol = v; if (v && !geste && !(n === choisi && p === page)) place(vise, boite(p, v)); else vise.hidden = true }); p.h.addEventListener('pointerleave', () => { vise.hidden = true }); p.r.addEventListener('click', e => { const n = de(e); if (n) prend(n, p) }) }
  racine.querySelectorAll('.legende').forEach(b => { b.onclick = () => prend(choisi, P.find(p => p.nom === b.dataset.p)) })
  // tirer un espacement, par pas de quatre ; avec Alt, les deux cotes ensemble
  const change = (i, n, deux) => { const s = cotes(F.lit(choisi, 'padding', page.tel)); s[i] = n ? n + 'px' : '0'; if (deux) s[(i + 2) % 4] = s[i]; F.ecrit(choisi, 'padding', deCotes(s), page.tel); montre() }
  cadre.querySelectorAll('.pad').forEach((d, i) => {
    d.addEventListener('pointerdown', e => { e.preventDefault(); d.focus({ preventScroll: true }); d.setPointerCapture(e.pointerId); touche = true; racine.classList.add('touche'); geste = { i, x: e.clientX, y: e.clientY, avant: px(cotes(F.lit(choisi, 'padding', page.tel))[i]), garde: false } })
    d.addEventListener('pointermove', e => { if (!geste) return; const dx = (e.clientX - geste.x) / page.k, dy = (e.clientY - geste.y) / page.k, par = [dy, -dx, -dy, dx][i]; if (!geste.garde && Math.abs(par) < 2) return; if (!geste.garde) { F.garde(); geste.garde = true } const n = max(0, Math.floor((geste.avant + Math.round(par) + 2) / 4) * 4); change(i, min(n, 220), e.altKey); const a = scene.getBoundingClientRect(); fantome.hidden = false; fantome.textContent = min(n, 220); fantome.style.transform = `translate(${e.clientX - a.left + 14}px,${e.clientY - a.top + 12}px)` })
    for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) d.addEventListener(n, () => { geste = null; fantome.hidden = true })
    d.addEventListener('keydown', e => { const s = [[-4, 4, 0, 0], [0, 0, 4, -4], [4, -4, 0, 0], [0, 0, -4, 4]][i][['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].indexOf(e.key)]; if (s) { e.preventDefault(); racine.classList.add('touche'); F.garde(); change(i, max(0, Math.floor((px(cotes(F.lit(choisi, 'padding', page.tel))[i]) + s + 2) / 4) * 4), e.altKey) } })
  })
  // le coin de la roue
  const coin = $('.coin', cadre); coin.addEventListener('pointerdown', e => { e.preventDefault(); coin.setPointerCapture(e.pointerId); const p = page; geste = { x: e.clientX, y: e.clientY, l: px(F.lit(choisi, 'width', p.tel)), h: px(F.lit(choisi, 'height', p.tel)) }; F.garde() }); coin.addEventListener('pointermove', e => { if (!geste) return; const l = borne(Math.round(geste.l + (e.clientX - geste.x) / page.k), 40, 460), h = borne(Math.round(geste.h + (e.clientY - geste.y) / page.k), 40, 460); F.ecrit(choisi, 'width', l + 'px', page.tel); F.ecrit(choisi, 'height', h + 'px', page.tel); montre(); const a = scene.getBoundingClientRect(); fantome.hidden = false; fantome.textContent = `${l} × ${h}`; fantome.style.transform = `translate(${e.clientX - a.left + 14}px,${e.clientY - a.top + 12}px)` }); for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) coin.addEventListener(n, () => { geste = null; fantome.hidden = true })
  annule.onclick = () => { F.annule(); montre(true) }; addEventListener('resize', () => { taille(); montre() }); taille(); montre(true); document.fonts?.ready.then(() => { taille(); montre(true) })
  new IntersectionObserver(([v], o) => { if (v.isIntersecting) { racine.classList.add('vu'); marque(); o.disconnect() } }, { threshold: .35 }).observe(scene)
  return { F, prend, change, P }
}
