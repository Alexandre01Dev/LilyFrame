// Un jeu, et sa page posee dessus : le jeu donne une valeur, la page appelle une fonction.
import { S, C, PI, min, max, borne, calme } from '../commun.js'
import { dessine } from './fenetres.js'
const $ = (s, e = document) => e.querySelector(s), ech = t => t.replace(/&/g, '&amp;').replace(/</g, '&lt;')
export const CODES = {
  'hud.html': `<link rel="stylesheet" href="hud.css">

<p>Santé <b data-value="health"></b></p>
<div id="bar"></div>

<button data-call="use" data-with='["Pomme"]'>Pomme</button>
<button data-call="use" data-with='["Potion"]'>Potion</button>
<button data-call="use" data-with='["Champignon"]'>Champignon</button>

<script>
  lilyframe.watch("health", v => bar.style.width = v + "%");
</script>`,
  Python: `import lilyframe

health = §
hud = lilyframe.Page.open("hud.html", 600, 470)
hud.set("health", health)

def use(item):              # la page l'appelle
    global health
    health = min(100, health + GAIN[item])
    hud.set("health", health)
    print(item, health)

hud.define("use", use)`,
  'C++': `#include "lilyframe.hpp"

int health = §;
auto hud = lilyframe::Page::open("hud.html", {600, 470});
hud.set("health", health);

// la page l'appelle
hud.define("use", [&](std::string item) {
    health = std::min(100, health + gain[item]);
    hud.set("health", health);
    std::cout << item << " " << health << "\\n";
});`,
  Java: `static int health = §;

static void start(JFrame window) {
    var panel = new LilyFramePanel(Path.of("hud.html"), new View.Options(600, 470));
    Page hud = panel.page();
    hud.set("health", health);
    hud.define("use", (String item) -> {   // la page l'appelle
        health = Math.min(100, health + GAIN.get(item));
        hud.set("health", health);
        System.out.println(item + " " + health);
    });
    window.add(panel);
}`,
  Node: `import { Page } from './lilyframe.mjs';

let health = §;
const hud = await Page.open('hud.html', { width: 600, height: 470 });
hud.set('health', health);

hud.define('use', (item) => {   // la page l'appelle
  health = Math.min(100, health + gain[item]);
  hud.set('health', health);
  console.log(item, health);
});`,
  Froglet: `import lilyframe.embed.{View, PageEvent};

Int health = §;
using var hud = View(600, 470, 1.0, true) {
    hud.open("/jeu/hud.html");
    hud.setInt("health", health);
    for (said in hud.events()) {
        match (said) {
            // la page appelle une fonction
            PageEvent.Call(name, given, ask) => { health = use(given); },
            _ => {}
        }
    }
}`,
}
const MOTS = /\b(import|def|global|print|auto|int|include|static|void|var|new|const|let|await|using|for|in|match|from)\b/, REGLE = /(#include[^\n]*|\/\/[^\n]*|#[^\n]*)|("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')|(§)|(\b\d[\d.]*\b)|([A-Za-z_][\w-]*)(?=\()|([A-Za-z_][\w]*)|(<\/?[a-z][\w-]*)/g
const colore = (t, v) => { let r = '', i = 0; for (const m of t.matchAll(REGLE)) { r += ech(t.slice(i, m.index)); i = m.index + m[0].length; const s = ech(m[0]); r += m[1] ? (s.startsWith('#include') ? `<span class="m">#include</span><span class="t">${s.slice(8)}</span>` : `<span class="c">${s}</span>`) : m[2] ? `<span class="t">${s}</span>` : m[3] ? `<span class="vif" role="spinbutton" tabindex="0" aria-label="Santé" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${v}">${v}</span>` : m[4] ? `<span class="n">${s}</span>` : m[5] ? (MOTS.test(s) ? `<span class="m">${s}</span>` : `<span class="f">${s}</span>`) : m[6] ? (MOTS.test(s) ? `<span class="m">${s}</span>` : s) : `<span class="m">${s}</span>` } return r + ech(t.slice(i)) }

const LILY = '......GGGGGG..../....GGGGGGGGPP../...GGGGGGGGPPPP./..GGGGGGGGGPPPP./..gggggggggggg../....CCCCCCCC..../....CKCCCCKC..../....CCCCCCCC..../.....CCCCCC...../....YYYYYYYY..../...YYYYYYYYYY.../..CYYYYYYYYYYC../..CYYYYYYYYYYC../...YYYYYYYYYY.../...yyyyyyyyyy.../....KK....KK..../....KK....KK....'.split('/'), T = { G: '#4FB36B', g: '#2F7A48', P: '#F78BB6', C: '#FFE3C2', K: '#22345E', Y: '#FFCF5C', y: '#E2A938' }
const GAIN = { Pomme: 10, Potion: 100, Champignon: -15 }

export function programme(racine) {
  const jeu = $('.jeu', racine), c = $('.jeu>canvas', racine), pre = $('pre', racine), dit = $('.sortie', racine), L = 200, H = 157, x = c.getContext('2d'); c.width = L; c.height = H; let sante = 73, saut = 0, vs = 0, t = 0, quoi = 'Python', lignes = [], vu = false; const eclats = []
  // la page
  $('.sacoche', racine).innerHTML = Object.keys(GAIN).map(n => `<button type="button" data-n="${n}"><canvas width="11" height="11" aria-hidden="true"></canvas>${n}</button>`).join(''); racine.querySelectorAll('.sacoche button').forEach(b => dessine(b.dataset.n, $('canvas', b)))
  const montre = () => { $('.sante span', racine).textContent = sante; const i = $('.jauge i', racine); i.style.width = sante + '%'; i.style.background = sante > 55 ? '#5CC582' : sante > 25 ? '#FFC24D' : '#FF5470'; const v = $('.vif', pre); if (v) { v.textContent = sante; v.setAttribute('aria-valuenow', sante) } }
  const ecrit = l => { lignes = [...lignes, l].slice(-2); dit.textContent = lignes.length ? 'Votre programme écrit :\n' + lignes.join('\n') : 'Votre programme écrira ici.' }
  const ouvre = n => { quoi = n; pre.innerHTML = colore(CODES[n], sante); racine.querySelectorAll('[role=tab]').forEach(b => { const la = b.dataset.n === n; b.setAttribute('aria-selected', la); b.tabIndex = la ? 0 : -1 }) }
  $('.sacoche', racine).onclick = e => { const b = e.target.closest('button'); if (!b) return; const g = GAIN[b.dataset.n]; sante = borne(sante + g, 0, 100); montre(); ecrit(`${b.dataset.n} ${sante}`); vs = g > 0 ? 62 : 26; for (let i = 0; i < 9; i++) eclats.push({ x: L / 2 + (i - 4) * 2.4, y: 88, vx: (i - 4) * 5, vy: -34 - (i * 37 % 20), t: 0, k: g > 0 ? ['#F78BB6', '#FFCF5C', '#A7E3B8'][i % 3] : '#8E7BC4' }); if (calme) image(0) }
  $('.onglets', racine).innerHTML = Object.keys(CODES).map((n, i) => `<button type="button" role="tab" data-n="${n}">${n}</button>${i ? '' : '<i></i>'}`).join('')
  $('.onglets', racine).onclick = e => { const b = e.target.closest('[role=tab]'); if (b) ouvre(b.dataset.n) }; $('.onglets', racine).onkeydown = e => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (d) { const K = Object.keys(CODES), n = K[(K.indexOf(quoi) + d + K.length) % K.length]; ouvre(n); $(`[data-n="${n}"]`, racine).focus() } }
  // le nombre du programme : on le tire, ou on prend les fleches
  let tire = null; pre.addEventListener('pointerdown', e => { const v = e.target.closest('.vif'); if (v) { tire = [e.clientX, sante]; v.setPointerCapture(e.pointerId); e.preventDefault(); v.focus() } }); pre.addEventListener('pointermove', e => { if (tire) { sante = borne(Math.round(tire[1] + (e.clientX - tire[0]) / 3), 0, 100); montre() } }); for (const n of ['pointerup', 'pointercancel']) pre.addEventListener(n, () => { tire = null }); pre.addEventListener('keydown', e => { if (!e.target.closest('.vif')) return; const d = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 10, PageDown: -10 }[e.key]; if (d) { e.preventDefault(); sante = borne(sante + d, 0, 100); montre() } })
  $('.seul', racine).onclick = e => { const s = jeu.classList.toggle('seule'); e.currentTarget.textContent = s ? 'Remettre le jeu' : 'Voir la page seule'; e.currentTarget.setAttribute('aria-pressed', s) }
  // le jeu : une petite image, agrandie
  const image = dt => {
    t += dt; vs -= 190 * dt; saut = max(0, saut + vs * dt); if (saut === 0) vs = max(0, vs)
    ;['#17103A', '#21164D', '#2E1F63', '#42297A', '#5E3790', '#83499F', '#AE62A6', '#D683A6'].forEach((k, i) => { x.fillStyle = k; x.fillRect(0, i * 12, L, 12) }); x.fillStyle = '#FFF4DA'; x.beginPath(); x.arc(152, 26, 11, 0, 7); x.fill(); x.fillStyle = '#21164D'; x.beginPath(); x.arc(147, 23, 9, 0, 7); x.fill(); x.fillStyle = '#FFFFFF'; for (let i = 0; i < 26; i++) if ((i * 7 + (t * 2 | 0)) % 11) x.fillRect((i * 53) % L, (i * 29) % 62, 1, 1)
    const col = (k, y, a, f, p) => { x.fillStyle = k; for (let X = 0; X < L; X++) { const Y = y - a * S(X * f + p) - a * .5 * S(X * f * 2.3 + p * 2); x.fillRect(X, Y | 0, 1, H) } }; col('#3A2570', 88, 8, .035, 1); col('#2B1C5C', 97, 6, .05, 4)
    for (const [X, h, k] of [[14, 34, 0], [34, 24, 1], [172, 38, 0], [190, 26, 1], [150, 20, 1]]) { x.fillStyle = '#1C1240'; x.fillRect(X - 1, 104 - 6, 3, 10); for (let i = 0; i < h; i += 2) { const w = 2 + ((h - i) * .42 + (i % 6 ? 0 : 3)) | 0; x.fillStyle = ['#1F5A4A', '#8F3D7E'][k]; x.fillRect(X - (w >> 1), 100 - i, w, 2) } }
    x.fillStyle = '#23694F'; x.fillRect(0, 105, L, 60); x.fillStyle = '#2F8460'; x.fillRect(0, 105, L, 3); for (let i = 0; i < 40; i++) x.fillRect((i * 47) % L, 111 + (i * 13) % 44, 2, 1)
    x.fillStyle = '#184B3C'; x.fillRect(L / 2 - 8, 114, 16, 3); const X0 = L / 2 - 8, Y0 = Math.round(98 - saut - (S(t * 3) > .2 ? 1 : 0)); LILY.forEach((r, y) => [...r].forEach((k, X) => { if (T[k]) { x.fillStyle = k === 'K' && y === 6 && (t % 3.4) < .14 ? '#FFE3C2' : T[k]; x.fillRect(X0 + X, Y0 + y, 1, 1) } }))
    for (const e of eclats) { e.t += dt; e.vy += 90 * dt; e.x += e.vx * dt; e.y += e.vy * dt; if (e.t < .9) { x.fillStyle = e.k; x.fillRect(e.x | 0, e.y | 0, 2, 2) } } while (eclats.length && eclats[0].t > .9) eclats.shift()
    for (let i = 0; i < 9; i++) if (S(t * 2 + i * 2.4) > -.2) { x.fillStyle = '#E6FF8A'; x.fillRect((20 + i * 21 + 6 * S(t * .7 + i)) | 0, (82 + 13 * C(t * .5 + i * 1.7)) | 0, 1, 1) }
  }
  new IntersectionObserver(([v]) => { vu = v.isIntersecting }).observe(jeu); let av = 0; const boucle = w => { if (vu && w - av > 48) { image(min(.08, (w - av) / 1000)); av = w } requestAnimationFrame(boucle) }; image(.01); if (!calme) requestAnimationFrame(boucle)
  ouvre('Python'); montre(); ecrit(''); lignes = []; dit.textContent = 'Votre programme écrira ici.'
}
