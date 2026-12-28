// Generator: every property Edge knows, tried with a large set of values, compared to what Edge computes of them.
// The reference (edge-gen.js, window.EDGE_GEN) is made by the same page in Edge (reference.py). Each case is written
// `property: witness; property: value`: a value that is refused leaves the witness, one that is taken replaces it.
(() => {
'use strict';
const image = 'url("data:image/gif;base64,R0lGODlhAQABAAAAACw=")';
// The common set, tried on every property. (After adding a value: make the reference again.)
const LOT = [
  // CSS-wide keywords.
  'inherit', 'initial', 'unset', 'revert', 'revert-layer',
  // Numbers.
  '0', '1', '2', '12', '100', '700', '-1', '1.5', '.24', '-2.5', '1e2', '+3', '5e-1',
  // Lengths, each unit.
  '0px', '12px', '-12px', '.5px', '1.5em', '2rem', '3ex', '2ch', '1cap', '1ic', '2lh', '1rlh', '1rex', '1rch', '1cm', '10mm', '40q', '1in', '12pt', '2pc', '12PX',
  '5cqw', '5cqh', '5cqi', '5cqb', '5cqmin', '5cqmax',
  '5vw', '5vh', '5vmin', '5vmax', '5vi', '5vb', '5svw', '5svh', '5lvw', '5lvh', '5dvw', '5dvh', '5dvmin', '5lvmax',
  // Percentages, angles, times, other units.
  '24%', '-24%', '100%', '150%', '48deg', '-30deg', '.25turn', '100grad', '1rad', '1.2s', '300ms', '-1s', '1fr', '2dppx', '20hz',
  // Math.
  'calc(6px * 2)', 'calc(50% - 10px)', 'calc(1em + 2px)', 'calc(2 * 3)', 'calc(5 / 2)', 'calc(12% * 2)', 'calc(24deg * 2)', 'calc(.6s * 2)', 'calc(-1 * 12px)', 'calc(1px * infinity)', 'min(10px, 2em)', 'max(10%, 20px)', 'clamp(1px, 2em, 30px)',
  'round(13px, 5px)', 'mod(18px, 5px)', 'rem(-18px, 5px)', 'abs(-12px)', 'calc(10px * sign(-3px))', 'calc(1px * sin(90deg))', 'calc(1px * pow(2, 3))', 'calc(1px * sqrt(16))', 'hypot(3px, 4px)', 'calc(12px * sibling-index())', 'calc-size(auto, size)', 'calc-size(10px, size * 2)', 'calc(1px + 1)',
  // Substitutions.
  'var(--l)', 'var(--n)', 'var(--c)', 'var(--vide)', 'var(--non)', 'var(--non, 12px)', 'env(non, 12px)', 'attr(data-l type(<length>))', 'attr(data-n type(<number>), 1)', 'if(style(--n: 2): 12px; else: 5px)', 'if(media(width > 1px): red; else: blue)', '--double(6px)',
  // Colors.
  'red', 'RED', '#800080', '#80008080', '#f0c', '#f0c8', 'rgb(1 2 3)', 'rgba(1, 2, 3, .5)', 'rgb(10% 20% 30% / 40%)', 'hsl(120 50% 50%)', 'hsla(120, 50%, 50%, .5)', 'hwb(120 20% 30%)', 'lab(50 30 40)', 'lch(50 40 120)', 'oklab(.5 .1 .1)', 'oklch(.5 .1 120)', 'oklch(50% .1 120 / .5)', 'color(srgb 1 .5 0)', 'color(display-p3 .1 .2 .3)', 'color-mix(in srgb, red, blue)', 'color-mix(in oklch, red 30%, blue)',
  'color-mix(in srgb, currentcolor 50%, transparent)', 'rgb(from red r g 50)', 'oklch(from red l c h)', 'light-dark(red, blue)', 'currentcolor', 'transparent', 'canvastext', 'accentcolor', 'contrast-color(red)', 'red blue', 'red 12px',
  // Images and gradients.
  image, 'linear-gradient(red, blue)', 'linear-gradient(45deg, red 10%, blue 90%)', 'linear-gradient(to right, red, 30%, blue)', 'linear-gradient(in oklch, red, blue)', 'radial-gradient(circle at 10px 20px, red, blue)', 'radial-gradient(closest-side, red, blue 50%)', 'conic-gradient(from 45deg at 50% 50%, red, blue)', 'repeating-linear-gradient(red, blue 10px)', 'repeating-conic-gradient(red, blue 10deg)', `image-set(${image} 1x)`, `cross-fade(${image}, ${image} 50%)`, `${image}, linear-gradient(red, blue)`,
  // Shapes.
  'circle(10px at 5px 6px)', 'circle()', 'ellipse(10px 20%)', 'inset(1px 2px round 3px)', 'polygon(0 0, 10px 0, 5px 50%)', 'polygon(evenodd, 0 0, 10px 0, 5px 5px)', 'path("M 0 0 L 10 10")', 'rect(1px 20px 30px 2px)', 'xywh(1px 2px 30px 40px)', 'shape(from 0 0, line to 10px 10px, close)', 'ray(45deg closest-side)', 'rect(1px, 20px, 30px, auto)', 'circle(10px) border-box',
  // Transformations.
  'translate(10px, 20%)', 'translateX(5px)', 'translate(10px)', 'scale(2)', 'scale(1.5, .5)', 'scale(50%)', 'rotate(30deg)', 'skewX(10deg)', 'skew(10deg, 5deg)', 'matrix(1, 0, 0, 1, 5, 6)', 'translate3d(1px, 2px, 3px)', 'rotateY(20deg)', 'rotate3d(1, 1, 0, 45deg)', 'perspective(100px)', 'scale(1.5) rotate(10deg)', 'matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1)', 'x 45deg', '1 1 0 45deg',
  // Filters.
  'blur(2px)', 'blur()', 'brightness(1.5)', 'contrast(50%)', 'drop-shadow(1px 2px 3px red)', 'grayscale(1)', 'grayscale(150%)', 'hue-rotate(45deg)', 'invert(.3)', 'opacity(50%)', 'saturate(2)', 'sepia(.4)', 'blur(1px) brightness(2)', 'url("#f")',
  // Easings, transitions, animations.
  'cubic-bezier(.1, .2, .3, .4)', 'steps(3, start)', 'steps(4)', 'linear(0, .5 20%, 1)', 'linear(0, .25, 1)', 'ease, linear', 'opacity 1s ease-in 2s', 'opacity 1s, width 2s', 'x 1s linear 2s 3 alternate both paused', 'a, b', '1s, 200ms', 'opacity, width',
  // Lists.
  '10px 20px', '10px 20%', '1px 2px 3px', '1px 2px 3px 4px', '1 2', '1 2 3 4', '2 1 10px', '1 1 0', '50% 50%', '24% 10px', '5px / 10px', '5px 10px / 15px', '10px, 20px', 'auto 10px', '10px auto', 'auto auto', 'auto none', '10px 10px', 'left top', 'right 10px bottom 20px', 'top', 'center center', 'bottom right', 'start end', 'first baseline', 'last baseline', 'safe center', 'unsafe end', 'space-between center', 'legacy left',
  'cover, contain', 'no-repeat repeat', 'repeat no-repeat, space', 'border-box, content-box', 'multiply, screen', 'hidden auto', 'clip visible', 'scroll', 'inline-size style', 'x mandatory', 'both proximity', 'start none',
  '1 / 2', '16 / 9', 'auto 16 / 9', 'span 2', '2 / span 3', 'span 2 / 4', 'a', 'a / b', 'a 2', '1 / 2 / 3 / 4', '100px 1fr', '1fr 2fr', 'minmax(10px, 1fr)', 'minmax(10px, 1fr) auto', 'repeat(2, 10px)', 'repeat(auto-fill, 50px)', 'repeat(2, [x] 10px [y])', '[a] 10px [b c] 20px [d]', 'fit-content(50px)', 'subgrid', '"a b" "c d"', '"a a" 10px / 20px 1fr', '10px / 20px', 'row dense', 'column', 'auto-flow / 1fr 1fr', 'masonry',
  // Strings and names.
  '"a"', '"a" "b"', '"\\201C" "\\201D"', 'attr(data-c)', '"a" / "b"', 'counter(a)', 'counters(a, ".")', 'a b', 'a 1 b -2', '--nom', '--a, --b', 'foo', '"wght" 700', '"wght" 700, "slnt" 5', '"liga" 0', '"liga" on, "kern"', '"fr"', 'Arial, "Segoe UI", sans-serif', '"A B", serif', 'serif', 'system-ui',
  // Borders, shadows, lines.
  '1px solid red', 'red solid', 'thick double', 'solid dashed', '2px 3px red', '1px 1px 2px red', '1px 2px 3px 4px red', 'inset 1px 1px red', 'red 1px 1px inset', '1px 1px, 2px 2px red', '0 0 5px', 'underline', 'underline wavy red', 'underline overline', 'underline dotted 2px', 'under left', 'filled circle', '"x"', 'dot red', 'circle inside', `inside ${image} square`,
  // Shorthands.
  'italic 700 12px/1.5 serif', 'small-caps 12px a, b', 'bold 1em "A"', 'caption', `${image} no-repeat center / cover red`, `${image} left 5px top 6px / 10px 20px repeat-x fixed content-box`, 'linear-gradient(red, blue), blue', `${image} 10 / 5px / 2px round`, `linear-gradient(red, blue) 30% fill`, `${image} 30 stretch`, 'none 2 / 3px', '10px 1fr / auto-flow', 'row wrap', 'row-reverse wrap-reverse', '2 200px', 'path("M 0 0 L 10 10") 20% 45deg', 'a / inline-size', 'layout paint', 'size', 'strict', 'strict paint', 'transform, opacity', 'contents, scroll-position', 'pan-x pan-y', 'light dark', 'only light', 'pointer', `${image} 2 2, pointer`, 'from-font', 'ex-height .5', '3 drop', '6 3 2', 'none none', 'normal normal', 'stable both-edges', 'markers', 'fill stroke', 'exact',
];
const MOTS = '-webkit-box -webkit-fill-available -webkit-fit-content -webkit-flex -webkit-focus-ring-color -webkit-grab -webkit-grabbing -webkit-inline-box -webkit-inline-flex -webkit-isolate -webkit-match-parent -webkit-max-content -webkit-min-content -webkit-right a3 a4 a5 above absolute accumulate add after after-white-space alias all all-petite-caps all-scroll all-small-caps allow-discrete allow-keywords alpha alphabetic alternate alternate-reverse always anchor-center anchored anchors-visible antialiased anywhere around auto auto-add auto-flow auto-phrase avoid avoid-column avoid-page b4 b5 backwards balance bar base-select baseline before between bevel bidi-override black blink block block-end block-start blue bold bolder border border-area border-box both both-edges bottom bounding-box break-all break-spaces break-word button cap cap-height capitalize caption cell center central ch-width chain checkbox circle clamp clear clip clone close-quote col-resize collapse color color-burn color-dodge column column-over-row column-reverse common-ligatures compact condensed consistent constrained contain content content-box contents context-menu contextual copy cover crisp-edges crispedges crosshair currentcolor dark darken dashed default dense destination-atop destination-in destination-out destination-over diagonal-fractions difference digits disc discretionary-ligatures distribute dot dotted double double-circle drag drop e-resize each-line ease ease-in ease-in-out ease-out economy element ellipsis embed emoji end entry entry-crossing evenodd ew-resize ex ex-height exact exclude exclusion exit exit-crossing expanded extra-condensed extra-expanded fill fill-box filled first fit-content fixed flat flex flex-end flex-flow flex-start flex-visual flip-block flip-inline flip-start flip-x flip-y flow flow-root forwards from-font from-image full-width grab grabbing grammar-error green grid grid-columns grid-order grid-rows groove grow half-border-box hanging hard-light help hidden hide historical-forms historical-ligatures horizontal horizontal-tb hue ic-height ic-width icon ideographic inert infinite inline inline-block inline-end inline-flex inline-grid inline-size inline-start inline-table inset inside inter-character inter-word intersect intersection isolate isolate-override italic jis-b4 jis-b5 jis04 jis78 jis83 jis90 justify keep-all landscape large larger last layout ledger left legacy legal letter light lighten lighter line-through linear linearrgb lining-nums links list-item listbox literal-punctuation local loose lowercase lr lr-tb ltr luminance luminosity mandatory manipulation manual margin-box markers match-source math math-auto mathematical max-content medium menu menulist menulist-button message-box meter middle min-content mixed most-block-size most-height most-inline-size most-width move multiply n-resize ne-resize nearest nesw-resize no-autospace no-clip no-close-quote no-common-ligatures no-contextual no-discretionary-ligatures no-drop no-historical-ligatures no-limit no-open-quote no-overflow no-repeat non-scaling-stroke none nonzero normal not-allowed notch nowrap ns-resize numeric-only nw-resize nwse-resize oblique off oldstyle-nums on open open-quote optimizelegibility optimizespeed ordinal outset outside over overlap-join overlay overline padding padding-box page paint pan-x pan-y paused per-line per-line-all petite-caps pinch-zoom pixelated plaintext plus-lighter pointer portrait pre pre-line pre-wrap preserve preserve-3d preserve-breaks preserve-parent-color pretty progress progress-bar proportional-nums proportional-width proximity radio raise read-write read-write-plaintext-only recto red relative repeat repeat-x repeat-y replace reverse ridge right rl rl-tb rotate-left rotate-right round row row-over-column row-resize row-reverse rtl ruby ruby-text running s-resize safe saturation scale-down scoop screen scroll scroll-state se-resize searchfield self-block-end self-block-start self-end self-inline-end self-inline-start self-start self-x-end self-x-start self-y-end self-y-start semi-condensed semi-expanded separate sesame show shrink sideways sideways-lr sideways-right sideways-rl simplified size slashed-zero slice slider-vertical small small-caps small-caption smaller smooth soft-light solid source-atop source-in source-order source-out source-over space space-all space-around space-between space-evenly space-first spaces span-all span-block-end span-block-start span-bottom span-end span-inline-end span-inline-start span-left span-right span-self-block-end span-self-block-start span-self-end span-self-inline-end span-self-inline-start span-self-start span-self-x-end span-self-x-start span-self-y-end span-self-y-start span-start span-top span-x-end span-x-start span-y-end span-y-start spell-out spelling-error square squircle srgb stable stacked-fractions standard start static status-bar step-end step-start sticky stretch strict stroke stroke-box style sub subgrid subpixel-antialiased subtract super sw-resize table table-caption table-cell table-column table-column-group table-footer-group table-header-group table-row table-row-group tabs tabular-nums tb tb-rl text text-bottom text-top textarea textfield thick thin titling-caps top traditional transparent triangle trim-both trim-end trim-start ultra-condensed ultra-expanded under underline underscore unicase unicode unsafe uppercase upright verso vertical vertical-lr vertical-rl vertical-text view-box visible visual w-resize wait wavy weight white wrap wrap-reverse x x-end x-large x-small x-start xor xx-large xx-small xxx-large y y-end y-start yellow z zoom-in zoom-out'.split(' ');
window.VALEURS = { LOT, MOTS }; window.OUTILS = { proche: (...a) => proche(...a) }; // (Written back too: written.js.)
// The viewport's units: the window has not the same size here and in the reference. Compared to their value in pixels.
const fenetre = (v) => { const m = /^(\d+)([sld]?)v(w|h|i|b|min|max)$/.exec(v); if (!m) return null; const w = innerWidth, h = innerHeight; return `${+(m[1] / 100 * { w, i: w, h, b: h, min: Math.min(w, h), max: Math.max(w, h) }[m[3]]).toFixed(4)}px`; };
const PIXELS = LOT.map(fenetre);
const appui = (p) => (/border.*width|border-image|mask-box/.test(p) ? 'border-style:solid;' : p === 'outline-width' || p === 'outline-offset' ? 'outline-style:solid;' : /rule.*width/.test(p) ? 'column-rule-style:solid;row-rule-style:solid;' : /^(top|left|right|bottom|inset.*)$/.test(p) ? 'position:relative;' : '');
const empreinte = (() => { let h = 7; for (const c of LOT.join('|') + MOTS.join('|')) h = (Math.imul(h, 31) + c.codePointAt(0)) >>> 0; return LOT.length + ':' + h.toString(36); })();

// ---- The bench: boxes all alike, each alone in its frame. ----
const PAR_LOT = 96;
const feuille = document.createElement('style');
feuille.textContent = '#g-banc{position:absolute;left:-6000px;top:0;width:400px;height:300px;container-type:size;font:20px/1.5 "Segoe UI";color:rgb(10,20,30);--l:12px;--n:2;--c:rgb(1, 2, 3);--vide:;text-align:left}#g-banc>div{position:absolute;left:0;top:0;width:400px;height:300px}';
document.head.append(feuille);
const banc = document.createElement('div'); banc.id = 'g-banc'; const cases = [];
for (let i = 0; i < PAR_LOT; i++) { const cadre = document.createElement('div'), e = document.createElement('div'); e.dataset.l = '7px'; e.dataset.n = '3'; e.dataset.c = 'texte'; e.textContent = 'x'; cadre.append(e); banc.append(cadre); cases.push(e); }
document.body.append(banc);
// The computed values of `p` for each declaration.
function lire(p, declarations) { const out = []; for (let i = 0; i < declarations.length; i += PAR_LOT) { const part = declarations.slice(i, i + PAR_LOT); part.forEach((d, k) => cases[k].setAttribute('style', d)); part.forEach((_, k) => out.push(getComputedStyle(cases[k]).getPropertyValue(p))); } return out; }

// ---- The reference, made in Edge. ----
window.genererReference = () => {
  const noms = new Set(getComputedStyle(document.documentElement)), textes = [], place = new Map(), props = {}, couleurs = {}, sans = [];
  const tiret = (n) => n.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^(webkit|moz|ms)-/, '-$1-');
  for (const k in document.body.style) if (typeof document.body.style[k] === 'string' && !/^(cssText|cssFloat)$/.test(k)) noms.add(tiret(k));
  const id = (t) => { let n = place.get(t); if (n === undefined) { place.set(t, n = textes.length); textes.push(t); } return n; };
  const toile = document.createElement('canvas').getContext('2d', { willReadFrequently: true }); toile.canvas.width = toile.canvas.height = 1;
  const note = (t) => { for (const c of t.match(/\b(?:oklch|oklab|lab|lch|color|hwb|hsl)\([^()]*\)/g) || []) if (!(c in couleurs)) { toile.fillStyle = '#010203'; toile.fillStyle = c; toile.clearRect(0, 0, 1, 1); toile.fillRect(0, 0, 1, 1); const [r, g, b, a] = toile.getImageData(0, 0, 1, 1).data; couleurs[c] = a === 255 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${+(a / 255).toFixed(3)})`; } };
  let couples = 0, pris = 0;
  for (const p of [...noms].sort()) {
    if (p === 'all' || p.startsWith('--') || !CSS.supports(p, 'initial')) continue;
    const base = appui(p), initial = lire(p, [base])[0];
    const seuls = MOTS.filter((m) => !LOT.includes(m) && CSS.supports(p, m)), oui = LOT.map((v) => CSS.supports(p, v)), valeurs = [...LOT, ...seuls];
    const nus = lire(p, valeurs.map((v) => `${base}${p}:${v}`));
    const large = /^(inherit|initial|unset|revert|revert-layer)$|var\(|env\(|attr\(|if\(|--double|v(w|h|i|b|min|max)$/;
    const t = nus.findIndex((x, i) => x !== '' && x !== initial && !large.test(valeurs[i]) && (i >= LOT.length || oui[i]));
    if (t < 0 && initial === '') { sans.push(p); continue; }
    const devant = `${base}${t < 0 ? '' : `${p}:${valeurs[t]};`}`, vus = lire(p, [devant, ...valeurs.map((v) => `${devant}${p}:${v}`)]), temoin = vus.shift();
    const pixels = lire(p, PIXELS.map((v) => `${devant}${v ? `${p}:${v}` : ''}`));
    let code = [], refus = 0; const pousse = () => { if (refus) code.push('~' + (refus > 1 ? refus : '')); refus = 0; };
    LOT.forEach((v, i) => { couples++; if (!oui[i]) return void refus++; pousse(); pris++; if (PIXELS[i]) return void code.push(vus[i] === pixels[i] ? '=' : '?'); note(vus[i]); code.push(id(vus[i]).toString(36)); }); pousse();
    props[p] = [id(initial), t < 0 ? '' : valeurs[t], id(temoin), code.join(' '), seuls.join(' '), seuls.map((m, i) => { note(vus[LOT.length + i]); return id(vus[LOT.length + i]).toString(36); }).join(' ')]; couples += seuls.length; pris += seuls.length;
  }
  return { agent: navigator.userAgent, empreinte, taille: [innerWidth, innerHeight], couples, pris, sans, textes, couleurs, props };
};

// ---- The comparison. ----
const REF = window.EDGE_GEN || null, nombres = /-?\d*\.?\d+(?:e-?\d+)?/g;
const proche = (x, y, marge) => { if (x === y) return true; const a = (x.match(nombres) || []).map(Number), b = (y.match(nombres) || []).map(Number); return a.length === b.length && x.replace(nombres, '#') === y.replace(nombres, '#') && a.every((n, i) => Math.abs(n - b[i]) <= Math.max(marge, Math.abs(n) * 0.004)); };
// (A color written in another space, but the same on the screen.)
const enRgb = (t) => t.replace(/\b(?:oklch|oklab|lab|lch|color|hwb|hsl)\([^()]*\)/g, (c) => REF.couleurs[c] || (() => { const m = /^color\(srgb ([\d.e-]+) ([\d.e-]+) ([\d.e-]+)(?: \/ ([\d.]+))?\)$/.exec(c); if (!m) return c; const v = m.slice(1, 4).map((n) => Math.round(n * 255)).join(', '); return m[4] === undefined ? `rgb(${v})` : `rgba(${v}, ${m[4]})`; })());
const autrement = (x, y) => { const a = enRgb(x), b = enRgb(y); return (a !== x || b !== y) && proche(a, b, 1.01); };
// bon (good), ecrit (same color, written otherwise), trou (another value), refuse (Edge takes it, not us), trop (the other way round), gris (refused by both), absent (a property unknown here).
const ETATS = ['bon', 'ecrit', 'trou', 'refuse', 'absent', 'trop', 'gris'], LETTRE = { bon: 'b', ecrit: 'e', trou: 't', refuse: 'r', absent: 'a', trop: 'p', gris: 'g' };
const TITRES = { bon: 'good', ecrit: 'same color, written otherwise', trou: 'another value', refuse: 'wrongly refused', absent: 'property missing', trop: 'wrongly accepted', gris: 'refused by both' };
const total = Object.fromEntries(ETATS.map((e) => [e, 0])), resultats = new Map(); // property -> { valeurs, etats, ici, edge }
function propriete(p) {
  const [initial, temoin, idTemoin, code, seuls, ids] = REF.props[p], valeurs = [...LOT, ...(seuls ? seuls.split(' ') : [])], attendu = [];
  for (const c of code.split(' ')) { if (c[0] === '~') { for (let n = +c.slice(1) || 1; n; n--) attendu.push(null); } else attendu.push(c === '=' || c === '?' ? c : REF.textes[parseInt(c, 36)]); }
  if (ids) for (const c of ids.split(' ')) attendu.push(REF.textes[parseInt(c, 36)]);
  const devant = `${appui(p)}${temoin ? `${p}:${temoin};` : ''}`, vus = lire(p, [appui(p), devant, ...valeurs.map((v) => `${devant}${p}:${v}`)]), nu = vus.shift(), ici = vus.shift(), pixels = lire(p, PIXELS.map((v) => (v ? `${devant}${p}:${v}` : '')));
  const compte = Object.fromEntries(ETATS.map((e) => [e, 0])), r = { compte, etats: '', valeurs, ici: vus, edge: attendu, temoin, initial: REF.textes[initial], temoinEdge: REF.textes[idTemoin], temoinIci: ici };
  valeurs.forEach((v, i) => {
    const x = vus[i]; let y = attendu[i], e;
    if (y === '=') y = attendu[i] = pixels[i]; else if (y === '?') y = attendu[i] = null;
    if (y === null) e = x === ici || (x === '' && nu === '') ? 'gris' : 'trop';
    else if (proche(x, y, 0.021)) e = 'bon';
    else if (nu === '' && ici === '' && x === '') e = 'absent';
    else if (autrement(x, y)) e = 'ecrit';
    else e = x === ici && ici !== y ? 'refuse' : 'trou';
    compte[e]++; total[e]++; r.etats += LETTRE[e];
  });
  resultats.set(p, r); return r;
}

// ---- The page. ----
const COULEUR = { b: 'var(--bon)', e: '#8fc3a5', t: 'var(--trou)', r: '#8e1f3b', a: 'var(--absent)', p: '#7a5cd0', g: 'var(--rien)' };
const zone = document.getElementById('g-zone');
const mauvais = (c) => c.trou + c.refuse + c.absent;
function ouvrir(d, p) {
  if (d.dataset.fait) return; d.dataset.fait = '1'; const r = resultats.get(p); if (!r) { delete d.dataset.fait; return; }
  const g = document.createElement('div'); g.className = 'g-cases'; r.valeurs.forEach((v, i) => { const c = document.createElement('i'); c.style.background = COULEUR[r.etats[i]]; c.dataset.i = i; g.append(c); }); d.append(g);
  const faux = r.valeurs.map((v, i) => i).filter((i) => 'trape'.includes(r.etats[i]) && r.etats[i] !== 'e'); if (!faux.length) return;
  const t = document.createElement('table'); t.className = 'g-table'; t.innerHTML = '<thead><tr><th>value written</th><th>here</th><th>Edge</th></tr></thead>'; const b = document.createElement('tbody');
  for (const i of faux.slice(0, 200)) { const l = document.createElement('tr'); for (const [k, x] of [r.valeurs[i], r.ici[i], r.edge[i] === null ? '(refused)' : r.edge[i]].entries()) { const c = document.createElement('td'); c.textContent = x || '(empty)'; if (!k) c.style.borderLeft = `4px solid ${COULEUR[r.etats[i]]}`; l.append(c); } b.append(l); } t.append(b); d.append(t);
}
function carte(p, r) {
  const d = document.createElement('details'); d.dataset.p = p; const c = r.compte, n = mauvais(c); d.className = n ? 'g-faux' : c.trop ? 'g-trop' : 'g-ok'; const s = document.createElement('summary'), juste = c.bon + c.ecrit, sur = juste + n;
  s.innerHTML = `<b></b><span class="g-barre"><u style="width:${sur ? 100 * juste / sur : 100}%"></u></span><span>${juste} / ${sur}</span>${n ? `<em>${n} wrong</em>` : ''}${c.trop ? `<em class="g-t">${c.trop} too many</em>` : ''}`; s.firstChild.textContent = p; d.append(s);
  d.addEventListener('toggle', () => { if (d.open) ouvrir(d, p); }); liste.append(d);
}
let liste, bilanG, noms = [], fait = 0, debut = 0;
function dire() { const juste = total.bon + total.ecrit, sur = juste + mauvais(total); bilanG.innerHTML = `<div><b>${sur ? Math.floor(1000 * juste / sur) / 10 : 0} %</b><span>right</span></div>` + ETATS.map((e) => `<div><b style="color:${e === 'gris' ? 'var(--doux)' : COULEUR[LETTRE[e]]}">${total[e]}</b><span>${TITRES[e]}</span></div>`).join('') + `<div><b>${fait < noms.length ? `${fait} / ${noms.length}` : ((performance.now() - debut) / 1000).toFixed(0) + ' s'}</b><span>${fait < noms.length ? 'properties, running' : `${noms.length} properties`}</span></div>`; }
function tour() {
  const fin = performance.now() + (location.hash.includes('vite') ? 400 : 12);
  while (fait < noms.length && performance.now() < fin) { const p = noms[fait++]; carte(p, propriete(p)); }
  dire(); if (fait < noms.length) return void requestAnimationFrame(tour);
  window.generateur = JSON.stringify({ total, ms: Math.round(performance.now() - debut), agent: navigator.userAgent, props: Object.fromEntries([...resultats].map(([p, r]) => [p, { compte: r.compte, faux: [...r.etats].map((e, i) => ('trap'.includes(e) || e === 'e' ? [e, r.valeurs[i], r.ici[i], r.edge[i]] : null)).filter(Boolean) }])) });
  document.documentElement.dataset.genere = '1'; window.lancerSuite();
}
window.lancerGenerateur = () => {
  if (REF && !window.familles) return void window.lancerFamilles({ proche, autrement }).then(window.lancerGenerateur);
  if (!REF) { zone.innerHTML = '<h2>Generator</h2><p>The reference (edge-gen.js) is missing: run reference.py.</p>'; window.generateur = '{}'; return; }
  zone.innerHTML = `<h2>Generator<small>${Object.keys(REF.props).length} properties of Edge × ${LOT.length} common values and their keywords: ${REF.couples} cases, ${REF.pris} of them taken by Edge</small></h2>${REF.empreinte === empreinte ? '' : '<p class="g-vieux">The reference is older than the set of values: run reference.py again.</p>'}<div id="g-bilan" class="bilan"></div><p class="g-outils"><label><input type="checkbox" id="g-seuls" checked> Show only the holes</label> <input id="g-filtre" type="search" placeholder="filter: a property, a value"></p><div id="g-liste" class="g-trous"></div>`;
  liste = document.getElementById('g-liste'); bilanG = document.getElementById('g-bilan'); const seul = /g:([\w-]+)/.exec(location.hash); noms = Object.keys(REF.props).filter((p) => !seul || p.includes(seul[1])); debut = performance.now();
  document.getElementById('g-seuls').addEventListener('change', (e) => liste.classList.toggle('g-trous', e.target.checked));
  document.getElementById('g-filtre').addEventListener('input', (e) => { const q = e.target.value.trim().toLowerCase(); for (const d of liste.children) { const p = d.dataset.p, r = resultats.get(p); d.hidden = !!q && !p.includes(q) && !r.valeurs.some((v, i) => 'trap'.includes(r.etats[i]) && v.toLowerCase().includes(q)); } });
  const boite = document.getElementById('detail');
  liste.addEventListener('mouseover', (e) => { const i = e.target.dataset && e.target.dataset.i, d = i !== undefined && e.target.closest('details'); boite.style.display = d ? 'block' : 'none'; if (!d) return; const p = d.dataset.p, r = resultats.get(p); boite.textContent = `${p}: ${r.valeurs[i]}\n(after ${p}: ${r.temoin || 'nothing'})\n\nhere  ${r.ici[i] || '(empty)'}\nEdge  ${r.edge[i] === null ? `refused, stays ${r.temoinEdge}` : r.edge[i]}`; });
  tour();
};
})();
