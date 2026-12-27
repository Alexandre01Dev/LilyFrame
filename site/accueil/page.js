// L'etang : les fenetres sont posees sur l'eau, l'eau renvoie leur lumiere.
import { $, $$, S, C, PI, min, max, borne, mel, hypot, calme } from '../commun.js'
import { eau, empreinte } from './eau.js'
import { FENETRES, LARGE } from './fenetres.js'
import { fleur, feuille } from './flore.js'
import { programme } from './programme.js'
import { weights } from '../home/weights/weights.js'
import { atelier } from './atelier.js'
import { fin } from './fin.js'
const etang = $('#etang'), quai = $('#quai'), defile = $('#defile'), E = eau($('#eau')), BASE = [15, 46]
let W = 0, H = 0, s = 1, yh = 440, T = 40, vu = true, besoin = 2, nuit = 1
const F = FENETRES.map((f, i) => {
  const a = document.createElement('div'), e = document.createElement('section'); a.className = 'aura nuit'; a.style.setProperty('--lueur', f.lueur); e.className = `fen ${f.id} nuit`; e.setAttribute('aria-label', f.nom); e.innerHTML = f.html; Object.assign(e.style, { width: f.l + 'px', height: f.h + 'px', zIndex: 1 + f.rang })
  quai.append(a, e); const o = { ...f, a, e, i, lum: 0, but: 0, sale: true, saut: 0, vs: 0, img: document.createElement('canvas'), av: 0 }; f.monte(e, () => { o.sale = true; besoin = max(besoin, 2) }); return o
}), ordre = [...F].sort((a, b) => a.rang - b.rang)
function taille() {
  W = etang.clientWidth; H = etang.clientHeight; const petit = W < 860, mots = $('.mots').offsetHeight + (petit ? 40 : 60)
  s = petit ? borne((H - mots - 80 - 70) / 330, .66, .92) : borne(min(W / (LARGE - 26), (H - mots - 76 - 40) / 340), .55, 1.4)
  const libre = H - 76 - mots - 332 * s; yh = Math.round(76 + 286 * s + max(8, libre * (petit ? .1 : .22))); etang.style.setProperty('--eau', yh + 'px')
  const large = LARGE * s; quai.style.width = large + 'px'; if (large > W && !petit) quai.style.marginLeft = (W - large) / 2 + 'px'; else quai.style.marginLeft = ''
  for (const f of F) { const y = yh + BASE[f.rang] * s; f.X = f.x * s; f.Y = y; Object.assign(f.e.style, { left: f.X + 'px', top: y - f.h + 'px' }); Object.assign(f.a.style, { left: f.X - 10 * s + 'px', top: y - f.h * s - 10 + 'px', width: f.l * s + 20 * s + 'px', height: f.h * s + 'px' }); f.sale = true }
  nuit = max(.42, ($('.mots').offsetTop - yh) / 430 * 1.22); E?.taille(W, H - yh); besoin = 3; flore()
}
// ---- feuilles et fleur, posees sur l'eau
let vegetal = []
function flore() {
  const b = $('#flore'); if (!vegetal.length) { b.innerHTML = feuille(150, 0, 'f1') + feuille(96, 1, 'f2') + feuille(120, 2, 'f3') + feuille(74, 3, 'f4') + fleur(92, 'fl'); vegetal = [...b.children] }
  const petit = W < 860, y0 = yh + (petit ? 104 : 150) * s, P = petit ? [[W * .80, y0 + 6, .62], [W * .99, y0 - 22, .6], [-14, y0 + 20, .6], [W * .2, y0 - 26, .5], [W * .79, y0 + 2, .62]] : [[W * .845, y0 + 46, 1], [W * .925, y0 + 2, 1], [W * .012, y0 + 26, 1], [W * .09, y0 - 24, .9], [W * .843, y0 + 40, 1]]
  vegetal.forEach((v, i) => { v.base = P[i]; v.style.left = P[i][0] + 'px'; v.style.top = P[i][1] + 'px'; v.style.transform = `scale(${(P[i][2] * mel(.8, 1, borne(s, 0, 1))).toFixed(3)})` })
}
addEventListener('resize', taille); defile.addEventListener('scroll', () => { besoin = max(besoin, 2) }, { passive: true })
// ---- l'image
function image(w, dt) {
  T += dt; const gauche = quai.offsetLeft - defile.scrollLeft, q = E ? E.q : 1
  for (const f of F) {
    f.lum += (f.but - f.lum) * (1 - Math.exp(-dt * 5)); f.vs += (-f.saut * 90 - f.vs * 6) * dt; f.saut += f.vs * dt; const b = calme ? 0 : S(T * .8 + f.i * 1.9) * 1.7 + f.saut; f.d = max(1, 5 + b) * s
    f.e.style.transform = `translateY(${f.d.toFixed(2)}px) scale(${s})`; f.e.style.clipPath = `inset(-80px -80px ${(f.d / s).toFixed(2)}px -80px)`
    if (f.sale && w - f.av > 60) { f.sale = false; f.av = w; empreinte(f.e, f.img, max(.35, s * q * 1.25)) }
  }
  if (!E) return; const x = E.x; x.setTransform(1, 0, 0, 1, 0, 0); x.globalAlpha = 1; x.clearRect(0, 0, x.canvas.width, x.canvas.height)
  for (const f of ordre) { const X = gauche + f.X, Y = f.Y - yh, l = f.l * s, h = f.h * s; if (X > W || X + l < 0) continue; x.globalAlpha = f.lum; x.setTransform(q, 0, 0, -q, X * q, (Y + h - f.d) * q); x.drawImage(f.img, 0, 0, l, h); x.setTransform(q, 0, 0, q, 0, 0); x.globalAlpha = f.lum * .4; x.fillStyle = '#fff'; x.fillRect(X, Y - .5, l, 1.6) }
  E.dessine(T, nuit)
  if (!calme) for (const [i, v] of vegetal.entries()) { const [, y, k] = v.base; v.style.top = (y + S(T * .7 + i * 2.1) * 1.6 * k).toFixed(2) + 'px' }
}
taille(); document.fonts?.ready.then(() => { F.forEach(f => { f.sale = true }); taille() })
// ---- les ronds dans l'eau
let der = [0, 0, 0]; etang.addEventListener('pointermove', e => { const r = etang.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top - yh; if (y < 6 || !E || calme) return; if (hypot(x - der[0], y - der[1]) > 26 && T - der[2] > .11) { E.onde(x, y, T, .5); der = [x, y, T] } })
etang.addEventListener('pointerdown', e => { if (!E) return; const r = etang.getBoundingClientRect(), f = F.find(f => f.e.contains(e.target)); if (f) { f.vs += 16; const X = quai.offsetLeft - defile.scrollLeft + f.X + f.l * s / 2; for (const k of [-.3, .3]) E.onde(X + f.l * s * k, f.Y - yh + 2, T, .7) } else if (!e.target.closest('a')) E.onde(e.clientX - r.left, max(2, e.clientY - r.top - yh), T, 1) })
// ---- les fenetres s'allument, l'une apres l'autre
const allume = (f, t) => setTimeout(() => { f.but = 1; f.e.classList.remove('nuit'); f.a.classList.remove('nuit'); if (!calme) { f.vs += 9; E?.onde(quai.offsetLeft - defile.scrollLeft + f.X + f.l * s / 2, f.Y - yh + 2, T, .6) } }, t)
const q = new URLSearchParams(location.search), tout = calme || q.has('tout'); [3, 1, 4, 0, 2, 5].forEach((n, i) => allume(F[n], tout ? 0 : 260 + i * 150)); if (tout) F.forEach(f => { f.lum = 1 })
if (W < 860) defile.scrollLeft = F[1].X - 14
new IntersectionObserver(([v]) => { vu = v.isIntersecting }).observe(etang)
let av = performance.now(); const boucle = w => { const dt = borne((w - av) / 1000, .001, .05); av = w; if (vu && (!calme || besoin > 0)) { besoin--; image(w, dt) } requestAnimationFrame(boucle) }; requestAnimationFrame(boucle)
const suit = () => $('.barre').classList.toggle('suit', scrollY > 24); addEventListener('scroll', suit, { passive: true }); suit()
for (const a of $$('a[href="#"]')) a.addEventListener('click', e => e.preventDefault())
programme($('#programme'))
// les deux eaux, le temps de choisir : ?eau=calme ou ?eau=reflets
let laquelle = q.get('eau') ?? localStorage.getItem('eau') ?? 'reflets'; const pesee = weights($('#poids'), { lang: 'fr', water: laquelle === 'calme' ? 'calm' : 'lit' }), essai = $('.essai'); $('#poids').append(essai)
const montre = v => { laquelle = v; localStorage.setItem('eau', v); for (const b of $$('[data-eau]')) { b.setAttribute('aria-checked', b.dataset.eau === v); b.tabIndex = b.dataset.eau === v ? 0 : -1 } }; montre(laquelle)
essai.addEventListener('click', e => { const b = e.target.closest('button'); if (b) { montre(b.dataset.eau); pesee.wear(laquelle === 'calme' ? 'calm' : 'lit') } })
essai.addEventListener('keydown', e => { if (!e.key.startsWith('Arrow')) return; e.preventDefault(); montre(laquelle === 'calme' ? 'reflets' : 'calme'); essai.querySelector('[aria-checked=true]')?.focus(); pesee.wear(laquelle === 'calme' ? 'calm' : 'lit') })
fin($('#fin')); window.etang = { F, image, pesee }; atelier($('#studio')).then(a => { window.etang.atelier = a })
