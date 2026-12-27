// The frame's side of shell/parts/edit.js, which finds it as `window.ribbit` once the frame is loaded: the editor is a Froglet
// program (small.fletx, built as small.js).
import { call } from './small.js';

let page = null; // what the page gave: { change, leave }
globalThis.froglet = { send(channel, text) {
  if (channel !== 'ribbit') return;
  const { op, ...said } = JSON.parse(text);
  if (op === 'change') page.change(said.name, said.text);
  if (op === 'copy') navigator.clipboard?.writeText(said.text).catch(() => {});
} };
const tell = (op, value = {}) => call('receive', op, JSON.stringify(value));

// Escape gives the keyboard back to the page, when no suggestion and no search of Ribbit's waits for it.
let free = false;
const busy = '[data-popup]:not([hidden]), input:focus';
addEventListener('keydown', (e) => { if (e.key === 'Escape') free = !e.isComposing && !document.querySelector(busy); }, true);
addEventListener('keydown', (e) => { if (e.key === 'Escape' && free && !e.defaultPrevented) page?.leave(); });

window.ribbit = {
  /** The editor measures its font once: it is not built before the font is there (or late). */
  ready: Promise.race([document.fonts.load('14px "JetBrains Mono"').catch(() => {}), new Promise((ok) => setTimeout(ok, 1500))]),
  open({ change, leave, ...given }) {
    page = { change, leave };
    document.documentElement.lang = given.locale;
    tell('open', { ...given, platform: /Mac|iPhone|iPad/.test(navigator.platform) ? 'mac' : /Win/.test(navigator.platform) ? 'win' : 'linux' });
  },
  tell,
};
