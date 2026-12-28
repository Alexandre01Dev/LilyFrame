'use strict';
// CSS check: each property written with a plain value, then with each function; the computed value must be the same.
// Edge's reference is in edge.js (window.EDGE), made again by reference.py.
const communes = (v, u) => [
  ['var()', '--v:' + v, 'var(--v)'], ['var() fallback', '', `var(--absente, ${v})`], ['env() fallback', '', `env(absente, ${v})`],
];
// A value `v` = a number `n` and its unit `u`, written in every way.
const calculs = (n, u) => { const x = (k) => `${+(k).toFixed(6)}${u}`; const v = x(n); return [
  ['calc *', '', `calc(${x(n / 2)} * 2)`], ['calc /', '', `calc(${x(n * 2)} / 2)`], ['calc +', '', `calc(${x(n / 2)} + ${x(n / 2)})`], ['calc -', '', `calc(${x(n * 2)} - ${x(n)})`],
  ['calc(var)', '--k:2', `calc(var(--k) * ${x(n / 2)})`], ['nested calc', '', `calc(calc(${x(n / 4)} * 2) * (1 + 1))`],
  ['min()', '', `min(${v}, ${x(n * 3)})`], ['max()', '', `max(${v}, ${x(n / 3)})`], ['clamp()', '', `clamp(${x(n / 3)}, ${v}, ${x(n * 3)})`],
  ['round()', '', `round(${x(n * 1.1)}, ${x(n)})`], ['mod()', '', `mod(${x(n * 4)}, ${x(n * 3)})`], ['rem()', '', `rem(${x(n * 4)}, ${x(n * 3)})`],
  ['abs()', '', `abs(${x(-n)})`], ['sign()', '', `calc(${v} * sign(5))`], ['sin()', '', `calc(${x(n * 2)} * sin(30deg))`], ['cos()', '', `calc(${v} * cos(0))`], ['tan()', '', `calc(${v} * tan(45deg))`],
  ['pow()', '', `calc(${x(n / 4)} * pow(2, 2))`], ['sqrt()', '', `calc(${x(n / 2)} * sqrt(4))`], ['hypot()', '', `calc(${v} * hypot(.6, .8))`], ['exp()', '', `calc(${v} * exp(0))`], ['log()', '', `calc(${v} * log(8, 8))`],
  ['pi, e', '', `calc(${v} * pi / pi)`], ['progress()', '', `calc(${x(n * 2)} * progress(5, 0, 10))`], ['sibling-index()', '', `calc(${v} * sibling-index())`],
  ['if()', '--k:1', `if(style(--k: 1): ${v}; else: ${x(n * 2)})`], ['@function', '', `--double(${x(n / 2)})`],
  ...communes(v),
]; };
const attr = (nom, type) => (v) => ['attr()', '', `attr(data-${nom} type(<${type}>), ${v})`];
const T = {
  nombre: { titre: 'Numbers', n: 1.5, u: '', attr: attr('n', 'number') }, entier: { titre: 'Integers', n: 12, u: '' }, longueur: { titre: 'Lengths', n: 12, u: 'px' }, pourcent: { titre: 'Percentages', n: 24, u: '%' },
  angle: { titre: 'Angles', n: 48, u: 'deg' }, temps: { titre: 'Times', n: 1.2, u: 's' }, part: { titre: 'Numbers from 0 to 1', n: 0.24, u: '' },
};
// type -> rows: [property, template (#: the value), the other element]
const lignes = {
  part: [['opacity'], ['filter', 'grayscale(#)'], ['filter', 'invert(#)'], ['filter', 'sepia(#)'], ['filter', 'opacity(#)'], ['backdrop-filter', 'opacity(#)'], ['shape-image-threshold'],
    ['color', 'rgb(10 20 30 / #)'], ['color', 'rgba(10, 20, 30, #)'], ['color', 'hsl(120 50% 50% / #)'], ['color', 'oklch(# 0.1 120)'], ['color', 'oklab(# 0.1 0.1)'], ['color', 'color(srgb # 0.5 1)'], ['color', 'color(display-p3 0.5 # 1)'],
    ['background-color', 'rgb(0 0 0 / #)'], ['border-top-color', 'rgb(0 0 0 / #)'], ['box-shadow', 'rgb(0 0 0 / #) 1px 1px'], ['animation-timing-function', 'cubic-bezier(#, 0, 0.5, 1)'], ['animation-timing-function', 'linear(0, # 50%, 1)'],
    ['fill-opacity', '#', 1], ['stroke-opacity', '#', 1], ['stop-opacity', '#', 1], ['flood-opacity', '#', 1], ['opacity', '#', 1]],
  nombre: [['flex-grow'], ['flex-shrink'], ['flex', '# 1 0px'], ['line-height'], ['aspect-ratio'], ['zoom'], ['scale'], ['scale', '1 #'], ['font-size-adjust'], ['border-image-width'], ['border-image-outset'], ['animation-iteration-count'],
    ['transform', 'scale(#)'], ['transform', 'scaleX(#)'], ['transform', 'scale3d(#, 1, 1)'], ['transform', 'matrix(#, 0, 0, 1, 0, 0)'], ['transform', 'rotate3d(#, 0, 0, 45deg)'], ['rotate', '# 0 0 45deg'],
    ['filter', 'brightness(#)'], ['filter', 'contrast(#)'], ['filter', 'saturate(#)'], ['backdrop-filter', 'brightness(#)'], ['backdrop-filter', 'saturate(#)'], ['stroke-width', '#', 1], ['stroke-miterlimit', '#', 1]],
  entier: [['z-index'], ['order'], ['orphans'], ['widows'], ['column-count'], ['-webkit-line-clamp'], ['tab-size'], ['border-image-slice'], ['grid-row-start'], ['grid-column-end', 'span #'], ['grid-template-columns', 'repeat(#, 5px)'], ['counter-reset', 'a #'], ['counter-increment', 'a #'], ['counter-set', 'a #'],
    ['animation-timing-function', 'steps(#)'], ['initial-letter'], ['hyphenate-limit-chars', '# 3 2'], ['math-depth'], ['font-variation-settings', '"wght" #'], ['color', 'rgb(# 20 30)'], ['color', 'rgb(#, 20, 30)'], ['color', 'hsl(# 50% 50%)'], ['color', 'lab(50 # 30)'], ['color', 'lch(50 # 120)'], ['color', 'rgb(from red r # b)']],
  longueur: [['width'], ['height'], ['min-width'], ['max-height'], ['left'], ['inset', '# 0px'], ['margin-left'], ['margin', '1px #'], ['padding-top'], ['gap'], ['column-width'], ['flex-basis'], ['font-size'], ['line-height'], ['letter-spacing'], ['word-spacing'], ['text-indent'], ['vertical-align'], ['tab-size'], ['border-spacing'],
    ['border-top-width'], ['border-radius'], ['border-top-left-radius', '# 5px'], ['outline-width'], ['outline-offset'], ['column-rule-width'], ['text-decoration-thickness'], ['text-underline-offset'], ['-webkit-text-stroke-width'], ['border-image-width'],
    ['box-shadow', 'rgb(0, 0, 0) # 1px 2px 3px'], ['box-shadow', 'rgb(0, 0, 0) 1px 1px #'], ['text-shadow', 'rgb(0, 0, 0) 1px # 2px'], ['transform', 'translate(#, 5px)'], ['transform', 'translate3d(1px, 2px, #)'], ['transform', 'perspective(#)'], ['translate', '# 5px'], ['perspective'], ['perspective-origin', '# 5px'], ['transform-origin', '# 5px'],
    ['filter', 'blur(#)'], ['filter', 'drop-shadow(rgb(0, 0, 0) 1px 1px #)'], ['backdrop-filter', 'blur(#)'], ['background-position', '# 5px'], ['background-size', '# 5px'], ['background-image', 'linear-gradient(red #, blue)'], ['background-image', 'radial-gradient(circle # at 5px 5px, red, blue)'], ['background-image', 'radial-gradient(at # 5px, red, blue)'],
    ['mask-size', '# 5px'], ['mask-position', '# 5px'], ['object-position', '# 5px'], ['clip-path', 'inset(#)'], ['clip-path', 'inset(1px round #)'], ['clip-path', 'circle(#)'], ['clip-path', 'polygon(# 5px, 50% 0px, 0px 100%)'], ['shape-margin'], ['shape-outside', 'circle(#)'],
    ['grid-template-columns', '# 5px'], ['grid-template-columns', 'minmax(#, 50px)'], ['grid-auto-rows'], ['scroll-margin-top'], ['scroll-padding-top'], ['contain-intrinsic-width'], ['offset-distance'], ['overflow-clip-margin'], ['column-gap'], ['row-gap'],
    ['stroke-width', '#', 1], ['stroke-dasharray', '#, 5px', 1], ['stroke-dashoffset', '#', 1], ['r', '#', 1], ['x', '#', 1], ['rx', '#', 1]],
  pourcent: [['width'], ['margin-left'], ['padding-left'], ['left'], ['flex-basis'], ['font-size'], ['line-height'], ['text-indent'], ['border-radius'], ['opacity'], ['scale'], ['translate'], ['font-stretch'], ['transform-origin', '# 5px'], ['transform', 'translateX(#)'], ['transform', 'scale(#)'], ['filter', 'brightness(#)'], ['filter', 'grayscale(#)'], ['background-position', '# 5px'], ['background-size', '# 5px'],
    ['background-image', 'linear-gradient(red #, blue)'], ['background-image', 'conic-gradient(red #, blue)'], ['border-image-slice'], ['clip-path', 'inset(#)'], ['object-position', '# 5px'], ['offset-distance'], ['grid-template-columns', '# 5px'], ['color', 'rgb(# 20% 30%)'], ['color', 'hsl(120 # 50%)'], ['color', 'hwb(120 # 30%)'], ['color', 'rgb(10 20 30 / #)'], ['color', 'color-mix(in srgb, red #, blue)'], ['color', 'oklch(# 0.1 120)'], ['animation-timing-function', 'linear(0, 0.5 #, 1)'], ['fill-opacity', '#', 1]],
  angle: [['rotate'], ['transform', 'rotate(#)'], ['transform', 'rotateX(#)'], ['transform', 'skew(#)'], ['transform', 'skewY(#)'], ['transform', 'rotate3d(1, 0, 0, #)'], ['filter', 'hue-rotate(#)'], ['backdrop-filter', 'hue-rotate(#)'], ['background-image', 'linear-gradient(#, red, blue)'], ['background-image', 'conic-gradient(from #, red, blue)'], ['background-image', 'conic-gradient(red #, blue)'], ['color', 'hsl(# 50% 50%)'], ['color', 'oklch(0.5 0.1 #)'], ['color', 'hwb(# 20% 30%)'], ['offset-rotate'], ['font-style', 'oblique #']],
  temps: [['animation-duration'], ['animation-delay'], ['transition-duration'], ['transition-delay'], ['animation', '# linear x'], ['transition', 'opacity # ease']],
};
const couleur = 'rgb(128, 0, 128)';
const couleurs = [['name', '', 'purple'], ['#hex', '', '#800080'], ['#hex8', '', '#800080ff'], ['rgb spaces', '', 'rgb(128 0 128)'], ['rgb %', '', 'rgb(50.2% 0% 50.2%)'], ['hsl()', '', 'hsl(300 100% 25.1%)'], ['hwb()', '', 'hwb(300 0% 49.8%)'], ['rgb(calc)', '', 'rgb(calc(64 * 2) 0 128)'], ['alpha calc', '', 'rgb(128 0 128 / calc(1 / 1))'],
  ['color-mix()', '', 'color-mix(in srgb, #800080 40%, rgb(128, 0, 128))'], ['color-mix(var)', '--m:#800080', 'color-mix(in srgb, var(--m), var(--m) 30%)'], ['relative', '', 'rgb(from #800080 r g b)'], ['relative calc', '', 'rgb(from #400040 calc(r * 2) g calc(b * 2))'], ['light-dark()', '', 'light-dark(#800080, #fff)'], ['currentColor', 'color:#800080', 'currentColor'], ['if()', '--k:1', 'if(style(--k: 1): #800080; else: red)'], ...communes('#800080')];
const quiColore = [['background-color'], ['border-top-color'], ['outline-color'], ['text-decoration-color'], ['caret-color'], ['accent-color'], ['column-rule-color'], ['-webkit-text-fill-color'], ['-webkit-text-stroke-color'], ['text-emphasis-color'], ['box-shadow', '# 1px 1px'], ['text-shadow', '# 1px 1px 2px'], ['filter', 'drop-shadow(# 1px 1px 2px)'], ['background-image', 'linear-gradient(#, red)'], ['background-image', 'radial-gradient(#, red)'], ['background-image', 'conic-gradient(#, red)'], ['scrollbar-color', '# red'], ['fill', '#', 1], ['stroke', '#', 1], ['stop-color', '#', 1], ['flood-color', '#', 1]];

const cible = document.getElementById('cible'), forme = document.getElementById('forme');
const appui = (p) => (/^(outline|border-(top|image|w))/.test(p) ? 'border:3px solid;outline:3px solid;' : /^column-rule/.test(p) ? 'column-rule-style:solid;' : /grid|gap/.test(p) ? 'display:grid;' : /^(left|inset|z-index)/.test(p) ? 'position:absolute;' : /flex|order/.test(p) ? '' : '');
// (Written in the style attribute, as a style sheet would write it: `style.setProperty` filters the values before the engine.)
const calcule = (el, p, avant, v) => { el.setAttribute('style', appui(p) + avant + (v === null ? '' : `${p}:${v}`)); return getComputedStyle(el).getPropertyValue(p); };
const nombres = /-?\d*\.?\d+(?:e-?\d+)?/g;
// (A mixed color is told as color(srgb ...): the same one as rgb().)
const enRgb = (x) => x.replace(/color\(srgb ([\d.e-]+) ([\d.e-]+) ([\d.e-]+)(?: \/ ([\d.]+))?\)/g, (_, r, g, b, a) => { const v = [r, g, b].map((n) => Math.round(n * 255)).join(', '); return a === undefined ? `rgb(${v})` : `rgba(${v}, ${a})`; });
const pareil = (x, y) => { x = enRgb(x); y = enRgb(y); if (x === y) return true; const a = (x.match(nombres) || []).map(Number), b = (y.match(nombres) || []).map(Number); return a.length === b.length && x.replace(nombres, '#') === y.replace(nombres, '#') && a.every((n, i) => Math.abs(n - b[i]) <= Math.max(0.021, Math.abs(n) * 0.004)); };

const groupes = [];
for (const [type, l] of Object.entries(lignes)) { const t = T[type], v = `${t.n}${t.u}`; groupes.push({ titre: t.titre, simple: v, lignes: l, facons: calculs(t.n, t.u) }); }
groupes.push({ titre: 'Colors', simple: couleur, lignes: quiColore, facons: couleurs });

const resultat = {}, EDGE = window.EDGE || null, bilan = { bon: 0, trou: 0, absent: 0, rien: 0 };
const cles = [];
groupes.forEach((g) => g.lignes.forEach(([p, m = '#', svg]) => cles.push([g, p, m, svg])));
const page = document.getElementById('tables'); let courant = null, corps = null, debut = performance.now(), fait = 0;
const cellule = (cle, simple, initial, x) => { const e = EDGE ? EDGE[cle] : null; const ici = pareil(simple, x); if (EDGE && (!e || !e[0])) return 'rien'; if (ici && !pareil(simple, initial)) return 'bon'; if (pareil(simple, initial)) return 'absent'; return 'trou'; };
function ligne([g, p, m, svg]) {
  if (g !== courant) { courant = g; const s = document.createElement('section'); s.className = 'ok'; s.innerHTML = `<h2>${g.titre}<small>plain value: ${g.simple}</small></h2><table><thead><tr><th></th>${g.facons.map((f) => `<th>${f[0]}</th>`).join('')}</tr></thead><tbody></tbody></table>`; page.append(s); corps = s.querySelector('tbody'); }
  const el = svg ? forme : cible, met = (v) => m.replace('#', v), nom = (svg ? 'svg ' : '') + p + (m === '#' ? '' : ': ' + m);
  const initial = calcule(el, p, '', null), simple = calcule(el, p, '', met(g.simple));
  const tr = document.createElement('tr'); tr.className = 'ok'; const th = document.createElement('th'); th.textContent = nom; tr.append(th);
  for (const [f, avant, v] of g.facons) {
    const x = calcule(el, p, avant ? avant + ';' : '', met(v)), cle = `${g.titre}|${nom}|${f}`;
    resultat[cle] = [pareil(simple, x) && !pareil(simple, initial) ? 1 : 0, x.length > 300 ? x.slice(0, 300) : x];
    const etat = cellule(cle, simple, initial, x); bilan[etat]++;
    const td = document.createElement('td'), i = document.createElement('i'); i.className = etat; td.append(i); tr.append(td);
    if (etat === 'trou' || etat === 'absent') { tr.className = ''; corps.closest('section').className = ''; }
    i.dataset.dit = `${p}: ${met(v)}${avant ? '\nwith ' + avant : ''}\n\nhere   ${x}\nplain  ${simple}${EDGE && EDGE[cle] ? '\nEdge   ' + EDGE[cle][1] : ''}`;
  }
  corps.append(tr); el.removeAttribute('style');
}
const dit = () => { const total = bilan.bon + bilan.trou + bilan.absent; document.getElementById('bilan').innerHTML = `<div><b>${total ? Math.round(1000 * bilan.bon / total) / 10 : 0} %</b><span>supported</span></div><div><b style="color:var(--bon)">${bilan.bon}</b><span>good</span></div><div><b style="color:var(--trou)">${bilan.trou}</b><span>holes</span></div><div><b style="color:var(--absent)">${bilan.absent}</b><span>missing properties</span></div><div><b>${bilan.rien}</b><span>not in Edge either</span></div><div><b>${fait < cles.length ? Math.round(100 * fait / cles.length) + ' %' : ((performance.now() - debut) / 1000).toFixed(1) + ' s'}</b><span>${fait < cles.length ? 'running' : 'time taken'}</span></div>`; };
function suite() { const fin = performance.now() + 24; while (fait < cles.length && performance.now() < fin) ligne(cles[fait++]); dit(); if (fait < cles.length) requestAnimationFrame(suite); else { window.resultat = JSON.stringify({ bilan, ms: Math.round(performance.now() - debut), agent: navigator.userAgent, resultat }); document.documentElement.dataset.fini = '1'; if (location.hash === '#texte-known') return void window.genererConnus().then((r) => textes('CONNUS', r)); if (location.hash === '#texte-written') return void textes('ECRITS', window.genererEcrits()); if (location.hash === '#texte') { window.gen = window.genererReference(); window.genererFamilles().then((fam) => { window.fam = fam; const pre = document.createElement('pre'); pre.id = 'texte'; pre.textContent = 'RESULTAT' + window.resultat + 'FINI' + 'GENERE' + JSON.stringify(window.gen) + 'FINGEN' + 'FAMILLES' + JSON.stringify(window.fam) + 'FINFAM'; document.body.append(pre); }); } else window.lancerGenerateur(); } }
// The parts after the generator, or one alone: #known, #written.
const textes = (nom, r) => { if (location.protocol === 'http:') return void fetch('/said', { method: 'POST', body: JSON.stringify(r) }); const pre = document.createElement('pre'); pre.id = 'texte'; pre.textContent = nom + JSON.stringify(r) + 'FIN' + nom; document.body.append(pre); };
window.lancerSuite = async () => { if (!location.hash.includes('g:')) { await window.lancerConnus(); await window.lancerEcrits(); } };
// (Performance is measured alone.)
if (location.hash.startsWith('#known')) window.lancerConnus(); else if (location.hash.startsWith('#written')) window.lancerEcrits();
else if (location.hash === '#texte-known' || location.hash === '#texte-written') { fait = cles.length; suite(); }
else if (!location.hash.startsWith('#perf')) { window.showPerformance(); suite(); }
document.getElementById('seuls').addEventListener('change', (e) => document.body.classList.toggle('trous', e.target.checked));
const boite = document.getElementById('detail');
page.addEventListener('mouseover', (e) => { const d = e.target.dataset && e.target.dataset.dit; boite.style.display = d ? 'block' : 'none'; if (d) boite.textContent = d; });
