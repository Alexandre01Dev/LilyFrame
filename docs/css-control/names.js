// The names features.py lists, asked of the browser itself: `known` says whether it reads one, `applied` whether a rule with it
// colours the element a script has put in that state. window.names is the answer, as text.
(async () => {
'use strict';
const words = (text) => text.trim().split(/\s+/);
const PSEUDO_CLASSES = words(`active active-view-transition active-view-transition-type(a) any-link autofill blank buffering checked closed current default defined dir(ltr) disabled empty enabled
  first-child first-of-type focus focus-visible focus-within fullscreen future has(a) has-slotted heading heading(1) host host(a) host-context(a) hover in-range indeterminate interest-source interest-target invalid is(a) lang(en)
  last-child last-of-type link local-link matches(a) modal muted not(a) nth-child(2) nth-child(2_of_a) nth-last-child(2) nth-last-of-type(2) nth-of-type(2) only-child only-of-type open optional out-of-range past paused
  picture-in-picture placeholder-shown playing popover-open read-only read-write required root scope seeking stalled state(a) target target-after target-before target-current target-within user-invalid user-valid valid visited volume-locked
  where(a) window-inactive xr-overlay -webkit-any(a) -webkit-any-link -webkit-autofill -webkit-drag -webkit-full-screen -moz-any-link -moz-focusring`).map((n) => ':' + n.replace(/_/g, ' '));
const PSEUDO_ELEMENTS = words(`after backdrop before checkmark column cue cue(a) details-content file-selector-button first-letter first-line grammar-error highlight(a) marker part(a) picker(select) picker-icon placeholder
  scroll-button(left) scroll-marker scroll-marker-group search-text selection slotted(a) spelling-error target-text view-transition view-transition-group(a) view-transition-group-children(a) view-transition-image-pair(a)
  view-transition-new(a) view-transition-old(a) -webkit-scrollbar -webkit-scrollbar-thumb -webkit-scrollbar-track -webkit-scrollbar-button -webkit-scrollbar-corner -webkit-scrollbar-track-piece -webkit-resizer -webkit-input-placeholder
  -webkit-search-cancel-button -webkit-slider-thumb -webkit-slider-runnable-track -webkit-inner-spin-button -webkit-outer-spin-button -webkit-calendar-picker-indicator -webkit-color-swatch -webkit-color-swatch-wrapper
  -webkit-details-marker -webkit-meter-bar -webkit-progress-bar -webkit-progress-value -webkit-file-upload-button -webkit-datetime-edit -webkit-media-controls -moz-selection -moz-range-thumb`).map((n) => '::' + n);
const AT_RULES = { '@charset': '', '@color-profile': '@color-profile --a { src: url(a) }', '@container': '@container (width > 1px) { a { color: red } }', '@counter-style': '@counter-style a { system: cyclic; symbols: x }', '@custom-media': '@custom-media --a (width > 1px);',
  '@font-face': '@font-face { font-family: a; src: local(a) }', '@font-feature-values': '@font-feature-values a { @styleset { b: 1 } }', '@font-palette-values': '@font-palette-values --a { font-family: a; base-palette: 1 }', '@function': '@function --a() { result: 1px }',
  '@import': '@import url("data:text/css,");', '@keyframes': '@keyframes a { to { color: red } }', '@layer': '@layer a;', '@media': '@media print { a { color: red } }', '@mixin': '@mixin --a() { @result { color: red } }', '@namespace': '@namespace a url(b);',
  '@page': '@page { margin: 1cm }', '@position-try': '@position-try --a { left: 0 }', '@property': '@property --a { syntax: "*"; inherits: false }', '@scope': '@scope (a) { b { color: red } }', '@starting-style': '@starting-style { a { color: red } }',
  '@supports': '@supports (color: red) { a { color: red } }', '@view-transition': '@view-transition { navigation: auto }' };
const MEDIA = words(`any-hover any-pointer aspect-ratio color color-gamut color-index device-aspect-ratio device-height device-posture device-width display-mode display-state dynamic-range environment-blending forced-colors grid height
  horizontal-viewport-segments hover inverted-colors monochrome nav-controls orientation overflow-block overflow-inline pointer prefers-color-scheme prefers-contrast prefers-reduced-data prefers-reduced-motion prefers-reduced-transparency
  resizable resolution scan scripting update vertical-viewport-segments video-color-gamut video-dynamic-range width -webkit-animation -webkit-device-pixel-ratio -webkit-max-device-pixel-ratio -webkit-min-device-pixel-ratio -webkit-transform-2d
  -webkit-transform-3d -webkit-transition`);
const known = {}, applied = {};
const own = document.getElementById('own').sheet, zone = document.getElementById('zone');
const kept = (rule) => { try { own.insertRule(rule, own.cssRules.length); const there = own.cssRules[own.cssRules.length - 1]; const name = there.cssText; own.deleteRule(own.cssRules.length - 1); return !!name; } catch { return false; } };
for (const n of [...PSEUDO_CLASSES, ...PSEUDO_ELEMENTS]) known[n] = kept(`${n} { color: red }`) && CSS.supports(`selector(${n})`);
for (const [n, rule] of Object.entries(AT_RULES)) if (rule) {
  const style = document.createElement('style'); let is = false;
  try { style.textContent = rule; document.head.append(style); is = style.sheet.cssRules.length === 1; } catch { is = false; }
  style.remove(); known[n] = is;
}
// (One it does not know is neither true nor false: its contrary is not true either.)
for (const n of MEDIA) known[`(${n})`] = matchMedia(`(${n})`).matches || matchMedia(`not (${n})`).matches || matchMedia(`(${n}: 1)`).matches || matchMedia(`not (${n}: 1)`).matches;
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const green = 'rgb(0, 128, 0)';
const state = async (name, html, selector, act = () => {}) => {
  zone.innerHTML = `<style>#zone .t { color: rgb(1, 2, 3) } #zone ${selector} { color: ${green} }</style>${html}`;
  const t = zone.querySelector('.t'); let said;
  try { await act(t); await wait(60); said = getComputedStyle(t).color === green; } catch (error) { said = 'error ' + error.message; }
  applied[name] = said;
};
await state(':target', '<i class="t" id="here">x</i>', '.t:target', () => { location.hash = 'here'; });
await state(':target-within', '<i class="t"><b id="there">x</b></i>', '.t:target-within', () => { location.hash = 'there'; });
await state(':state()', '<x-names-a class="t">x</x-names-a>', '.t:state(on)', (t) => { customElements.get('x-names-a') || customElements.define('x-names-a', class extends HTMLElement { constructor() { super(); this.inside = this.attachInternals(); } }); customElements.upgrade(t); t.inside.states.add('on'); });
await state(':muted', '<video class="t"></video>', '.t:muted', (t) => { t.muted = true; });
await state(':paused', '<video class="t"></video>', '.t:paused');
await state(':focus', '<input class="t">', '.t:focus', (t) => { t.focus(); });
await state(':focus-visible', '<input class="t">', '.t:focus-visible', (t) => { t.focus(); });
await state(':focus-within', '<div class="t"><input></div>', '.t:focus-within', (t) => { t.firstChild.focus(); });
await state(':popover-open', '<div class="t" popover>x</div>', '.t:popover-open', (t) => { t.showPopover(); });
await state(':modal', '<dialog class="t">x</dialog>', '.t:modal', (t) => { t.showModal(); });
await state(':open', '<details class="t"><summary>x</summary></details>', '.t:open', (t) => { t.open = true; });
await state(':indeterminate', '<input type="checkbox" class="t">', '.t:indeterminate', (t) => { t.indeterminate = true; });
await state(':checked', '<input type="checkbox" class="t">', '.t:checked', (t) => { t.checked = true; });
// (A field is told wrong once the person has left it: a script says so by submitting the form.)
await state(':user-invalid', '<form><input class="t" required></form>', '.t:user-invalid', (t) => { t.form.requestSubmit(); });
await state(':user-valid', '<form onsubmit="return false"><input class="t" required value="v"></form>', '.t:user-valid', (t) => { t.form.requestSubmit(); });
await state(':heading', '<h2 class="t">x</h2>', '.t:heading');
zone.textContent = ''; history.replaceState(null, '', location.pathname + location.search);
window.names = JSON.stringify({ agent: navigator.userAgent, known, applied });
if (location.search === '?say') fetch('/said', { method: 'POST', body: window.names });
})();
