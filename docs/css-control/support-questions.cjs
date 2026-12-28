'use strict';
// Makes support-questions.js: for each entry of MDN's table of CSS (data.json of @mdn/browser-compat-data, CC0), the
// question support.html asks a browser, where one can be asked. An entry without a question stays "not tested".
//   node support-questions.cjs <data.json>
// A question: [path, kind, ...]. Kinds: p `CSS.supports(property, value)`; s a selector (and what it must not be); r a rule
// that is kept, with these words in it; m a media feature (known: it is true or its contrary is); c `CSS.supports(text)`;
// v a value computed, in a property that shows it; e an `env()` the browser knows.
const fs = require('node:fs'), path = require('node:path');
const css = JSON.parse(fs.readFileSync(process.argv[2], 'utf8')).css;
const Q = [], sub = (o) => Object.keys(o).filter((k) => k !== '__compat');
const img = 'url("a.png")', grad = 'linear-gradient(red, blue)';
const ask = (at, ...q) => Q.push([at, ...q]);

// ---- Properties: `initial`; their values, by their names where the name is the value. ----
const PHRASES = {
  first_baseline: 'first baseline', last_baseline: 'last baseline',
  multiple_backgrounds: { background: `${img}, ${img}`, 'background-attachment': 'fixed, scroll', 'background-image': `${img}, ${img}`, 'background-position': '0 0, 1px 1px', 'background-repeat': 'repeat, no-repeat', 'background-size': '1px, 2px', 'background-clip': 'border-box, padding-box', 'background-origin': 'border-box, padding-box' },
  'side-relative_values': { 'background-position': 'right 3px top 4px', 'background-position-x': 'right 3px', 'background-position-y': 'bottom 3px' },
  'fit-content_function': 'fit-content(10px)', elliptical_corners: '3px 4px', '4_values_for_4_corners': '1px 2px 3px 4px', elliptical_borders: '1px 2px / 3px 4px',
  optional_border_image_slice: img, multiple_shadows: '1px 1px red, 2px 2px blue', spread_radius: '1px 1px 1px 1px red', basic_shape: 'circle(3px)',
  multiple_colors: 'red, blue', auto_none: 'auto none', alt_text: '"a" / "b"', content_replacement: img, url_positioning_syntax: `${img} 3 4, auto`,
  'multi-keyword_values': 'inline flow-root', 'dynamic-range-limit-mix_values': 'dynamic-range-limit-mix(standard 50%, no-limit 50%)',
  'font-width_keyword_values': 'condensed 12px serif', 'palette-mix_function': 'palette-mix(in lch, normal, dark)', rem_values: '2rem',
  css_fonts_shorthand: 'small-caps slashed-zero', character_variant: 'character-variant(a)', multiple_mask_images: `${img}, ${img}`,
  multiple_keywords: 'hidden auto', x_y_z_angle: 'x 10deg', 'includes_color-and-style': 'underline dotted red', includes_thickness: 'underline 3px',
  two_value_syntax: 'clip ellipsis', three_value_syntax: '1px 2px 3px', shorthand_values: 'preserve nowrap', negative_values: '-1',
  svg_images: 'url("a.svg")', svg_masks: 'url("#m")', IDENT_value: 'foo', 'writing-mode_relative_values': 'block-start',
};
// Values whose names are not written as they are.
const NAMED = {
  length: '3px', percentage: '3%', percentages: '3%', number: '3', integer: '3', string: '"a"', url: img, uri: img, image: grad, gradient: grad,
  color: 'red', time: '1s', angle: '3deg', ratio: '1 / 2', counter: 'counter(a)', counters: 'counters(a, ".")', 'custom-ident': 'foo',
  'dashed-ident': '--foo', flex: '1fr',
};
const EITHER = new Set(['string', 'number', 'image', 'color', 'flex', 'url']); // (A word too, in some properties.)
const TRACKS = { 'fit-content': 'fit-content(3px)', minmax: 'minmax(1px, 2px)', repeat: 'repeat(2, 1px)', animation: null };
const JUMP = { jump: 'steps(2, jump-end)' };
const BY = { // property: { value's name: what is written }
  'grid-template-columns': TRACKS, 'grid-template-rows': TRACKS, 'grid-auto-columns': TRACKS, 'grid-auto-rows': TRACKS,
  'font-variant-alternates': { annotation: 'annotation(a)', ornaments: 'ornaments(a)', styleset: 'styleset(a)', stylistic: 'stylistic(a)', swash: 'swash(a)' },
  'text-indent': { 'each-line': '3px each-line', hanging: '3px hanging' },
  'offset-path': { path: 'path("M0 0L1 1")', ray: 'ray(3deg)', url: 'url("#a")' }, 'clip-path': { path: 'path("M0 0L1 1")', fill: null },
  'counter-reset': { reversed: 'reversed(a)' }, 'list-style-type': { symbols: 'symbols("a" "b")' }, 'animation-timeline': { scroll: 'scroll()', view: 'view()' },
  content: { element: null }, 'text-combine-upright': { digits: 'digits 2' }, 'animation-timing-function': JUMP, 'transition-timing-function': JUMP,
  'shape-outside': { circle: 'circle(3px)', gradient: grad, image: img, inset: 'inset(1px)', path: 'path("M0 0L1 1")', polygon: 'polygon(0 0, 1px 0, 0 1px)' },
  'text-box-edge': { cap: 'cap alphabetic', ex: 'ex alphabetic', alphabetic: 'cap alphabetic' },
  'text-box': { cap: 'trim-both cap alphabetic', ex: 'trim-both ex alphabetic', alphabetic: 'trim-both cap alphabetic' },
  background: { 'background-clip': 'red content-box', 'background-origin': 'red content-box', 'background-size': `${img} center / 3px` }, 'background-image': { gradients: grad },
  'background-repeat': { '2-value': 'repeat no-repeat' }, 'border-image': { fill: `${img} 3 fill` }, 'box-shadow': { inset: '1px 1px red inset' }, 'color-scheme': { only: 'only light' }, 'column-rule-color': { repeat: 'repeat(2, red)' },
  columns: { 'column-height': '2 / 3px' }, 'font-size-adjust': { 'two-values': 'cap-height .5' }, 'font-style': { 'oblique-angle': 'oblique 10deg' }, transform: { '3d': 'translateZ(3px)' }, 'text-emphasis-position': { left: 'over left', right: 'over right' },
  'text-fit': { consistent: 'grow consistent', 'per-line': 'grow per-line', 'per-line-all': 'grow per-line-all', percentage: 'grow 120%' }, 'position-try-fallbacks': { 'position-area': 'top' }, 'text-overflow': { string: '"a"' },
  filter: { blur: 'blur(1px)', brightness: 'brightness(1)', contrast: 'contrast(1)', 'drop-shadow': 'drop-shadow(1px 1px red)', grayscale: 'grayscale(1)', 'hue-rotate': 'hue-rotate(3deg)', invert: 'invert(1)', opacity: 'opacity(1)', saturate: 'saturate(1)', sepia: 'sepia(1)' },
};
Object.assign(BY['shape-outside'], { rect: 'rect(1px 2px 3px 4px)', xywh: 'xywh(1px 2px 3px 4px)' });
// Functions and words that go with another, in whatever property they are named.
const WITH = { anchor: 'anchor(start)', 'anchor-size': 'anchor-size(width)', safe: 'safe center', unsafe: 'unsafe center', 'image-set': `image-set(${img} 1x)` };
const WIDE = /^(is_|animation$|animatable)/;
for (const p in css.properties) {
  if (p === 'custom-property') { ask(`properties.${p}`, 'v', '--k: 7; order: var(--k)', 'order', '7'); continue; }
  ask(`properties.${p}`, 'p', p, 'initial');
  for (const k of sub(css.properties[p])) {
    const at = `properties.${p}.${k}`, own = BY[p] && k in BY[p] ? BY[p][k] : undefined;
    if (own === null || WIDE.test(k)) continue;
    let value = own;
    if (value === undefined && k in PHRASES) value = typeof PHRASES[k] === 'string' ? PHRASES[k] : PHRASES[k][p];
    if (value === undefined && k in WITH) value = WITH[k];
    if (value === undefined && k in NAMED) { ask(at, 'p', p, NAMED[k], ...(EITHER.has(k) ? [k] : [])); continue; }
    if (value === undefined && !k.includes('_')) value = k;
    if (value !== undefined) ask(at, 'p', p, value);
  }
}

// ---- Selectors: `CSS.supports('selector(…)')`. ----
const ARG = {
  'active-view-transition-type': '(a)', dir: '(ltr)', has: '(a)', headingfunction: '(1)', highlight: '(a)', 'host-context': '(a)', hostfunction: '(a)', is: '(a)',
  lang: '(en)', not: '(a)', 'nth-child': '(1)', 'nth-last-child': '(1)', 'nth-last-of-type': '(1)', 'nth-of-type': '(1)', part: '(a)', picker: '(select)',
  'scroll-button': '(*)', slotted: '(a)', state: '(a)', 'view-transition-group': '(*)', 'view-transition-group-children': '(*)', 'view-transition-image-pair': '(*)',
  'view-transition-new': '(*)', 'view-transition-old': '(*)', where: '(a)',
};
const PLAIN = {
  attribute: '[a]', child: 'a > b', class: '.a', column: '::column', descendant: 'a b', id: '#a', list: null, namespace: null, nesting: '&',
  first: null, left: null, right: null, 'next-sibling': 'a + b', 'subsequent-sibling': 'a ~ b', type: 'a', universal: '*',
};
const PARTS = {
  'attribute.case_insensitive_modifier': '[a="b" i]', 'attribute.case_sensitive_modifier': '[a="b" s]', 'lang.argument_list': ':lang(en, fr)', 'lang.wildcards': ':lang("*-CH")',
  'not.selector_list': ':not(a, b)', 'nth-child.of_syntax': ':nth-child(1 of a)', 'nth-last-child.of_syntax': ':nth-last-child(1 of a)',
  'column.nested_scroll-marker': '::column::scroll-marker', 'before.nested_marker': '::before::marker', 'after.nested_marker': '::after::marker', 'cue.selector_argument': '::cue(a)',
};
for (const s in css.selectors) {
  const c = css.selectors[s].__compat || {}, words = [c.mdn_url, c.description, ...[].concat(c.spec_url || [])].join(' ');
  const name = s.replace(/function$/, '');
  const pseudoElement = new RegExp(`::${name}\\b`).test(words) || (/^-(moz|webkit)-/.test(s) && !/first-node|last-node|only-whitespace|window-inactive/.test(s));
  const written = name + (ARG[s] || '');
  if (s in PLAIN) { if (PLAIN[s]) ask(`selectors.${s}`, 's', PLAIN[s]); }
  else ask(`selectors.${s}`, 's', (pseudoElement ? '::' : ':') + written, ...(pseudoElement ? [] : ['::' + written]));
  for (const k of sub(css.selectors[s])) {
    if (PARTS[`${s}.${k}`]) ask(`selectors.${s}.${k}`, 's', PARTS[`${s}.${k}`]);
    else if (s === 'scroll-button') ask(`selectors.${s}.${k}`, 's', `::scroll-button(${k === 'star' ? '*' : k})`);
  }
}

// ---- Rules and their descriptors. ----
for (const k of ['first', 'left', 'right']) ask(`selectors.${k}`, 'r', `@page :${k} { margin: 1px; }`, `:${k}`);
const RED = '{ a { color: red } }';
const RULES = {
  container: `@container (width > 1px) ${RED}`, 'counter-style': '@counter-style a { system: cyclic; symbols: "a"; }', 'custom-media': '@custom-media --a (width > 1px);',
  document: `@document url("a") ${RED}`, 'font-face': '@font-face { font-family: a; src: url("a"); }', 'font-feature-values': '@font-feature-values a { @styleset { b: 1; } }',
  'font-palette-values': '@font-palette-values --a { font-family: b; }', function: '@function --a() { result: 1px; }', import: '@import url("data:text/css,");',
  keyframes: '@keyframes a { from { color: red } }', layer: `@layer a ${RED}`, media: `@media print ${RED}`, namespace: '@namespace a url("b");', page: '@page { margin: 1px; }',
  'position-try': '@position-try --a { left: 1px; }', property: '@property --a { syntax: "*"; inherits: false; }', scope: '@scope (a) { b { color: red } }',
  'starting-style': `@starting-style ${RED}`, supports: `@supports (color: red) ${RED}`, 'view-transition': '@view-transition { navigation: auto; }',
  mixin: '@mixin --a() { @result { color: red } }', private: '@private { --a: 1 }',
};
const COUNTER = { 'additive-symbols': '3 "a", 2 "b"', fallback: 'disc', negative: '"-"', pad: '3 "0"', prefix: '"a"', range: '1 3', 'speak-as': 'numbers', suffix: '"b"', symbols: '"a" "b"', system: 'cyclic' };
const FACE = {
  'ascent-override': '90%', 'descent-override': '90%', 'font-display': 'swap', 'font-family': 'a', 'font-feature-settings': '"liga" 0', 'font-stretch': 'condensed', 'font-style': 'italic',
  'font-variant': 'small-caps', 'font-variation-settings': '"wght" 3', 'font-weight': 'bold', 'font-width': 'condensed', 'line-gap-override': '90%', 'size-adjust': '90%', src: 'url("a")', 'unicode-range': 'U+26',
};
const PALETTE = { 'base-palette': '1', 'font-family': 'b', 'override-colors': '0 red' };
const NAMED_FEATURE = { selector: 'selector(a)', 'font-format': 'font-format(woff2)', 'font-tech': 'font-tech(color-COLRv0)', 'at-rule': 'at-rule(@media)', 'named-feature': 'named-feature(anchor-position-follows-transforms)' };
const descriptor = {
  media(a, k, o) {
    if (!k.includes('_') && !['calc', 'nested-queries'].includes(k)) ask(a, 'm', /-(min|max)-/.test(k) ? `(${k}: 1)` : `(${k})`);
    if (!k.includes('_')) for (const v of sub(o)) if (!v.includes('_')) ask(`${a}.${v}`, 'm', `(${k}: ${v})`);
  },
  'counter-style'(a, k) { if (COUNTER[k]) ask(a, 'r', `@counter-style a { system: ${k === 'additive-symbols' ? 'additive' : 'cyclic'}; ${k === 'symbols' || k === 'additive-symbols' ? '' : 'symbols: "a"; '}${k}: ${COUNTER[k]}; }`, k + ':'); },
  'font-face'(a, k) { if (FACE[k]) ask(a, 'r', `@font-face { font-family: a; src: url("a"); ${k}: ${FACE[k]}; }`, k + ':'); },
  'font-feature-values'(a, k) { ask(a, 'r', `@font-feature-values a { @${k} { b: 1; } }`, '@' + k); },
  'font-palette-values'(a, k) { ask(a, 'r', `@font-palette-values --a { font-family: b; ${k}: ${PALETTE[k]}; }`, k + ':'); },
  page(a, k, o) {
    if (/^(top|bottom|left|right)-/.test(k)) ask(a, 'r', `@page { @${k} { content: "a"; } }`, '@' + k);
    else if (k === 'size' || k === 'page-orientation') {
      ask(a, 'r', `@page { ${k}: ${k === 'size' ? 'a4' : 'rotate-left'}; }`, k + ':');
      for (const v of sub(o)) if (!v.includes('_')) ask(`${a}.${v}`, 'r', `@page { ${k}: ${v}; }`, k + ':');
    }
  },
  property(a, k) { ask(a, 'r', '@property --a { syntax: "<length>"; inherits: true; initial-value: 1px; }', k + ':'); },
  import(a, k) { ask(a, 'r', `@import url("data:text/css,") ${k === 'layer' ? 'layer(a)' : 'supports(color: red)'};`, k + '('); },
  'view-transition'(a, k) { ask(a, 'r', `@view-transition { ${k}: ${k === 'types' ? 'a' : 'auto'}; }`, k + ':'); },
  function(a) { ask(a, 'v', 'order: --f()', 'order', '7'); },
  supports(a, k) { ask(a, 'c', NAMED_FEATURE[k]); },
  container(a, k) { if (k === 'style_queries_for_custom_properties') ask(a, 'v', '@style', 'order', '7'); },
};
for (const r in css['at-rules']) {
  if (RULES[r]) ask(`at-rules.${r}`, 'r', RULES[r], '@' + r);
  for (const k of sub(css['at-rules'][r])) if (descriptor[r]) descriptor[r](`at-rules.${r}.${k}`, k, css['at-rules'][r][k]);
}
ask('at-rules.media.calc', 'm', '(min-width: calc(1px + 1px))');
ask('at-rules.media.nested-queries', 'v', '@nested', 'order', '7');
ask('at-rules.media.range_syntax', 'm', '(width >= 1px)');
ask('at-rules.media.or_syntax', 'm', '((width) or (height))');

// ---- Functions, units and other types: in a property that takes them. ----
const T = css.types, X = (at, p, v) => ask(`types.${at}`, 'p', p, v), V = (at, v, seen) => ask(`types.${at}`, 'v', `order: ${v}`, 'order', seen);
const each = (list, f) => { for (const [k, v] of Object.entries(list)) f(k, v); };
each({
  abs: 'abs(-1)', acos: 'cos(acos(1))', asin: 'sin(asin(1))', atan: 'tan(atan(1))', atan2: 'tan(atan2(1, 1))', cos: 'cos(0)', exp: 'exp(0)', hypot: 'hypot(3, 4)', log: 'log(2)', max: 'max(1, 2)', min: 'min(1, 2)',
  mod: 'mod(3, 2)', pow: 'pow(2, 2)', rem: 'rem(3, 2)', round: 'round(1.5, 1)', sign: 'sign(-1)', sin: 'sin(1)', sqrt: 'sqrt(4)', tan: 'tan(1)', clamp: 'clamp(1, 2, 3)', progress: 'progress(1, 0, 2)',
  'sibling-count': 'sibling-count()', 'sibling-index': 'sibling-index()', 'calc-keyword': 'pi', 'calc-keyword.NaN': 'NaN', 'calc-keyword.e': 'e', 'calc-keyword.infinity': 'infinity', 'calc-keyword.pi': 'pi',
  'calc.nested': 'calc(1 + 2)', 'calc.typed_division_produces_unitless_number': '(4px / 2px)', 'sign.typed_division_produces_unitless_number': 'sign(4px / 2px)', 'progress.no-clamp': 'progress(3 no-clamp, 0, 2)',
}, (k, v) => X(k, 'width', `calc(1px * ${v})`));
each({
  'mod.mixed_type_parameters': 'mod(10%, 3px)', 'rem.mixed_type_parameters': 'rem(10%, 3px)', 'round.mixed_type_parameters': 'round(10%, 3px)', calc: 'calc(1px + 2px)', 'calc-size': 'calc-size(auto, size)',
  'calc-mix': 'calc-mix(50%, 1px, 2px)', 'anchor-size': 'anchor-size(width)', random: 'random(1px, 2px)', 'random-item': 'random-item(auto, 1px, 2px)', 'random.auto': 'random(auto, 1px, 2px)',
  'random.dashed-ident': 'random(--a, 1px, 2px)', 'random.element-scoped': 'random(element-scoped, 1px, 2px)', 'random.fixed': 'random(fixed .5, 1px, 2px)', 'random.step': 'random(1px, 9px, 2px)',
  length: '1px', 'length-percentage': 'calc(1px + 1%)', percentage: '1%', dimension: '1px',
}, (k, v) => X(k, 'width', v));
const GROUPS = { container_query_length_units: '1cqw', viewport_percentage_units_dynamic: '1dvw', viewport_percentage_units_large: '1lvw', viewport_percentage_units_small: '1svw' };
for (const u of sub(T.length)) X(`length.${u}`, 'width', GROUPS[u] || `1${u}`);
for (const u of sub(T.angle)) X(`angle.${u}`, 'rotate', `1${u}`);
for (const k of sub(T['text-edge'])) X(`text-edge.${k}`, 'text-box-edge', k === 'cap' || k === 'ex' ? `${k} alphabetic` : k);
for (const k of sub(T.global_keywords)) X(`global_keywords.${k}`, 'width', k);
for (const [at, p, v] of [
  ['calc.number_values', 'order', 'calc(1 + 2)'], ['calc.color_component', 'color', 'rgb(calc(1 + 2) 2 3)'], ['calc.gradient_color_stops', 'background-image', 'linear-gradient(red calc(1px + 1%), blue)'],
  ['anchor', 'left', 'anchor(left)'], ['anchor-size.inset_margin', 'margin-left', 'anchor-size(width)'], ['angle', 'rotate', '3deg'], ['angle-percentage', 'background-image', 'conic-gradient(red 3deg, blue 30%)'],
  ['number', 'opacity', '.5'], ['number.scientific_notation', 'opacity', '1e-1'], ['integer', 'order', '1'], ['time', 'transition-duration', '1s'], ['string', 'quotes', '"a" "b"'], ['flex', 'grid-template-columns', '1fr'],
  ['ratio', 'aspect-ratio', '1 / 2'], ['ratio.number_value', 'aspect-ratio', '2'], ['ident', 'animation-name', 'a'], ['image', 'background-image', img], ['url', 'background-image', img], ['line-style', 'border-top-style', 'dashed'],
  ['line-width', 'border-top-width', 'thin'], ['blend-mode', 'mix-blend-mode', 'multiply'], ['overflow', 'overflow', 'hidden'], ['overflow.clip', 'overflow', 'clip'], ['overflow.overlay', 'overflow', 'overlay'], ['text-edge', 'text-box-edge', 'text'],
  ['position', 'object-position', '1px 2px'], ['position.keyword_value_syntax', 'object-position', 'left top'], ['position.four_value_syntax', 'object-position', 'left 1px top 2px'],
  ['ray', 'offset-path', 'ray(3deg)'], ['ray.position', 'offset-path', 'ray(3deg at 1px 1px)'], ['ray.size', 'offset-path', 'ray(3deg sides)'], ['corner-shape-value', 'corner-shape', 'scoop'],
  ['corner-shape-value.superellipse', 'corner-shape', 'superellipse(1)'], ['superellipse', 'corner-shape', 'superellipse(1)'], ['attr', 'content', 'attr(a)'], ['counter', 'content', 'counter(a)'], ['counters', 'content', 'counters(a, ".")'],
  ['dynamic-range-limit-mix', 'dynamic-range-limit', PHRASES['dynamic-range-limit-mix_values']], ['easing-function', 'transition-timing-function', 'ease'],
  ['easing-function.cubic-bezier', 'transition-timing-function', 'cubic-bezier(.1, .2, .3, .4)'], ['easing-function.linear-function', 'transition-timing-function', 'linear(0, .5, 1)'], ['easing-function.steps', 'transition-timing-function', 'steps(3)'],
  ['filter-function', 'filter', 'blur(1px)'], ['gradient', 'background-image', grad], ['transform-function', 'transform', 'scale(2)'], ['basic-shape', 'clip-path', 'inset(1px)'], ['basic-shape.polygon.round', 'clip-path', 'polygon(round 1px, 0 0, 1px 0, 0 1px)'],
  ['image.cross-fade', 'background-image', `cross-fade(${img}, ${img}, 50%)`], ['image.element', 'background-image', 'element(#a)'], ['image.filter', 'background-image', `filter(${img}, blur(1px))`],
  ['image.image-set', 'background-image', `image-set(${img} 1x)`], ['image.paint', 'background-image', 'paint(a)'], ['shape', 'clip', 'rect(1px, 2px, 3px, 4px)'], ['shape.rect', 'clip', 'rect(1px, 2px, 3px, 4px)'],
  ['url.cross-origin', 'background-image', 'url("a" cross-origin(anonymous))'], ['url.integrity', 'background-image', 'url("a" integrity("sha384-a"))'], ['url.referrer-policy', 'background-image', 'url("a" referrer-policy(no-referrer))'], ['color', 'color', 'red'],
]) X(at, p, v);
for (const u of sub(T.resolution)) ask(`types.resolution.${u}`, 'm', `(min-resolution: 1${u})`);
ask('types.resolution', 'm', '(min-resolution: 1dpi)');
each({ circle: 'circle(3px)', ellipse: 'ellipse(1px 2px)', inset: 'inset(1px)', path: 'path("M0 0L1 1")', polygon: 'polygon(0 0, 1px 0, 0 1px)', rect: 'rect(1px 2px 3px 4px)', shape: 'shape(from 0 0, line to 1px 1px)', xywh: 'xywh(1px 2px 3px 4px)' }, (k, v) => X(`basic-shape.${k}`, 'clip-path', v));
for (const k of ['closest-corner', 'farthest-corner', 'closest-side', 'farthest-side']) X(`basic-shape.circle.${k}`, 'clip-path', `circle(${k})`);
for (const k of ['bevel', 'notch', 'round', 'scoop', 'square', 'squircle']) X(`corner-shape-value.${k}`, 'corner-shape', k);
each({
  color: 'color(display-p3 1 0 0)', 'color-mix': 'color-mix(in srgb, red, blue)', 'contrast-color': 'contrast-color(red)', currentcolor: 'currentcolor', hsl: 'hsl(1 2% 3%)', hsla: 'hsla(1, 2%, 3%, 1)', hwb: 'hwb(1 2% 3%)', lab: 'lab(1 2 3)', lch: 'lch(1 2 3)',
  'light-dark': 'light-dark(red, blue)', 'named-color': 'rebeccapurple', oklab: 'oklab(1 0 0)', oklch: 'oklch(1 0 0)', rgb: 'rgb(1 2 3)', rgb_hexadecimal_notation: '#123', 'system-color': 'canvastext', transparent: 'transparent', alpha: 'alpha(from red / .5)', from_currentcolor: 'rgb(from currentcolor r g b)',
}, (k, v) => X(`color.${k}`, 'color', v));
const CHANNELS = { rgb: 'r g b', hsl: 'h s l', hwb: 'h w b', lab: 'l a b', lch: 'l c h', oklab: 'l a b', oklch: 'l c h', color: 'srgb r g b' };
const MIXED = { rgb: 'rgb(1 20% 3)', hsl: 'hsl(1 20 3%)', hwb: 'hwb(1 20 3%)', lab: 'lab(1% 2 3%)', lch: 'lch(1% 2 3)', oklab: 'oklab(1% .2 3%)', oklch: 'oklch(1% .2 3)' };
for (const k of sub(T.color)) for (const j of sub(T.color[k])) {
  const v = {
    relative_syntax: CHANNELS[k] && `${k}(from red ${CHANNELS[k]})`, alpha_parameter: { rgb: 'rgb(1, 2, 3, .5)', hsl: 'hsl(1, 2%, 3%, .5)' }[k], space_separated_parameters: { rgb: 'rgb(1 2 3)', hsl: 'hsl(1 2% 3%)' }[k],
    alpha_hexadecimal_notation: '#1234', float_values: 'rgb(1.5 2.5 3.5)', mixed_type_parameters: MIXED[k],
  }[j];
  if (v) X(`color.${k}.${j}`, 'color', v);
}
each({ blur: '1px', brightness: '1', contrast: '1', 'drop-shadow': '1px 1px red', grayscale: '1', 'hue-rotate': '3deg', invert: '1', opacity: '1', saturate: '1', sepia: '1' }, (k, v) => X(`filter-function.${k}`, 'filter', `${k}(${v})`));
for (const k of sub(T.gradient)) {
  X(`gradient.${k}`, 'background-image', `${k}(red, blue)`);
  for (const j of sub(T.gradient[k])) {
    const v = {
      doubleposition: 'red 1% 2%, blue', hue_interpolation_method: 'in hsl longer hue, red, blue', interpolation_color_space: 'in oklch, red, blue', interpolation_hints: 'red, 20%, blue', single_color_stop: 'red',
      unitless_0_angle: /conic/.test(k) ? 'from 0, red, blue' : '0, red, blue', to: 'to right, red, blue', at: 'circle at 1px 1px, red, blue',
    }[j];
    if (v) X(`gradient.${k}.${j}`, 'background-image', `${k}(${v})`);
  }
}
each({
  matrix: '1, 0, 0, 1, 0, 0', matrix3d: '1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1', perspective: '3px', rotate: '3deg', rotate3d: '1, 1, 1, 3deg', rotateX: '3deg', rotateY: '3deg', rotateZ: '3deg', scale: '2', scale3d: '1, 2, 3', scaleX: '2', scaleY: '2',
  scaleZ: '2', skew: '3deg', skewX: '3deg', skewY: '3deg', translate: '3px', translate3d: '1px, 2px, 3px', translateX: '3px', translateY: '3px', translateZ: '3px',
}, (k, v) => X(`transform-function.${k}`, 'transform', `${k}(${v})`));
// (A value with one of these is always taken: what it gives is read.)
each({
  var: 'var(--n)', 'var.nested_references': 'var(--no, var(--n))', 'attr.type_function': 'attr(data-n type(<number>))', 'attr.fallback': 'attr(data-no type(<number>), 7)', if: 'if(else: 7)', 'if.style': 'if(style(--n: 7): 7; else: 3)',
  inherit: 'inherit(--up)', 'dashed-function': '--f()', env: 'env(no, 7)', 'env.nested_references': 'env(no, var(--n))',
}, (k, v) => V(k, v, '7'));
for (const k of sub(T.env)) if (!k.includes('_')) ask(`types.env.${k}`, 'e', k);

const seen = new Set(), all = Q.filter(([at]) => !seen.has(at) && seen.add(at));
fs.writeFileSync(path.join(__dirname, 'support-questions.js'), "// Made by support-questions.cjs from MDN's table of CSS.\nwindow.QUESTIONS = " + JSON.stringify(all) + ';\n');
let entries = 0;
const walk = (o) => { for (const k in o) if (k === '__compat') entries++; else if (o[k] && typeof o[k] === 'object') walk(o[k]); };
walk(css);
const lost = all.filter(([at]) => !at.split('.').reduce((o, k) => o && o[k], css));
console.log(entries, 'entries,', all.length, 'questions,', lost.length, 'of no entry', lost.slice(0, 20).map((q) => q[0]).join(' '));
