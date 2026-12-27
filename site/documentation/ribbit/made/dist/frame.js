// The frame's side of ../ribbit-ide.js, which finds it as `window.ribbit` once the frame is loaded. The workbench is a
// Froglet program (ide.fletx, built as ide.js); this file gives it what only a page's script can: the clipboard, links,
// the storage of its settings, the page's compiler and `frog`, and word that the reader wants to leave.
import { call } from './ide.js';
import { Preview } from '../preview.js';

const STORE = 'ribbit';
const tellIt = (op, value = {}) => call('receive', op, JSON.stringify(value));
let page = null; // what the page gave: { compile, frog, runner, leave, colours }
let files = {}; // the files as they are now
let given = {}; // and as the page gave them
let had = {}; // what the page gave with them, that the workbench is built for
let home = '/projet'; // their folder on the disk of the command line
let kept = read();

// ---- What the workbench says (tell, in talk.flet)

globalThis.froglet = { send(channel, text) { if (channel === 'ribbit') { const m = JSON.parse(text); said[m.op]?.(m); } } };
const said = {
  change({ path, text }) { files[path] = text; check(); },
  copy({ text }) { navigator.clipboard?.writeText(text).catch(() => {}); },
  link({ url }) { if (/^https?:/.test(url)) open(url, '_blank', 'noopener'); },
  settings({ text }) { keep({ settings: text }); },
  keys({ text }) { keep({ keys: text }); },
  theme() { queueMicrotask(colours); },
  view({ on }) { shows(on); keep({ view: on }); },
  again() { view?.again(); },
  frog,
  line({ text = null }) { page.frog.send?.(text); },
  stop({ id }) { if (running.has(id)) { running.get(id).abort(); page.frog.stop?.(); } running.delete(id); },
};

function read() { try { return JSON.parse(localStorage.getItem(STORE)) ?? {}; } catch { return {}; } }
function keep(what) { Object.assign(kept, what); try { localStorage.setItem(STORE, JSON.stringify(kept)); } catch { /* a page that may not store */ } }

function colours() {
  const root = document.querySelector('[data-theme]');
  if (!root || !page) return;
  const style = getComputedStyle(root);
  page.colours({ ground: style.getPropertyValue('--lf-window').trim() || style.backgroundColor, ink: style.color, dark: root.dataset.theme === 'dark' });
}

// ---- The compiler: the problems of the files, a moment after the last change

let clock = 0, turn = 0;
let problems = []; // what the compiler has against the files
let answer = null, sources = {}; // its last answer, and what it read
function check(wait = 250) {
  clearTimeout(clock);
  if (page?.compile) clock = setTimeout(async () => {
    const mine = ++turn;
    let found;
    // What `frog build` writes is not for the compiler to read.
    const read = Object.fromEntries(Object.entries(files).filter(([path]) => !path.startsWith('build/')));
    try { found = await page.compile(read); } catch (error) {
      console.warn('Ribbit: no compiler, brackets only.', error);
      if (mine !== turn) return;
      if (view) tellIt('drawn', { state: 'wrong', message: String(error?.message ?? error) });
      else page.compile = null;
      return;
    }
    if (mine !== turn || found.cancelled) return;
    [problems, answer, sources] = [found.problems, found, read];
    tellIt('problems', { problems });
    draw();
  }, wait);
}

// ---- What the code draws, in the panel of the Preview extension (ide.fletx, addPreview)

let view = null; // while the panel is there

function shows(on) {
  view?.close();
  view = null;
  if (!on || !page) return;
  view = new Preview(document.querySelector('[data-preview-stage]'), {
    locale: document.documentElement.lang,
    onShown() { tellIt('drawn', { state: 'shown' }); },
    onNothing() { tellIt('drawn', { state: 'nothing' }); },
    // What stops the page is a problem of the code, like those of the compiler.
    onWrong(problem) { tellIt('drawn', { state: 'wrong', ...problem }); if (problem.file) tellIt('problems', { problems: [...problems, problem] }); },
    onOpen(name) { page.runner.page = name; draw(); },
    onEscape() { window.focus(); tellIt('focus'); },
  });
  tellIt('drawn', { state: 'loading' });
  draw();
}

function draw() {
  if (!view || !answer) return;
  const wrong = answer.problems.find(({ severity }) => severity !== 'warning');
  if (!answer.ok) return tellIt('drawn', { state: 'wrong', ...wrong, message: [wrong?.message, wrong?.help].filter(Boolean).join(' ') });
  try { view.draw(page.runner(answer, sources)); } catch (error) { console.error(error); tellIt('drawn', { state: 'wrong', message: String(error?.message ?? error) }); }
}

// ---- The terminal: `frog` is the page's

const running = new Map(); // the commands under way, by id
const red = (text) => text.replace(/[^\n]+/g, '\x1b[31m$&\x1b[0m');

/** `frog` as the page gave it: the function itself, frog-cli.js's module, or a function that loads that module. */
async function command(args, options) {
  if (typeof page.frog === 'function') {
    const answer = await page.frog(args, options);
    if (typeof answer?.frog !== 'function') return answer;
    page.frog = answer;
  }
  return page.frog.frog(args, options);
}

// The command line has a disk, on which the files of the workbench are in a folder of the project's name.
async function frog({ id, args, cwd }) {
  const stop = new AbortController(), here = home + (cwd && '/' + cwd);
  running.set(id, stop);
  const mine = () => running.get(id) === stop;
  const write = (text, { error = false } = {}) => { if (mine() && text) { wrote = true; tellIt('frog', { id, out: error ? red(String(text)) : String(text) }); } };
  let code = 1, wrote = false;
  const changed = [];
  try {
    const end = await command(args, {
      files: Object.fromEntries(Object.entries(files).map(([path, text]) => [`${home}/${path}`, text])),
      cwd: here, signal: stop.signal, onOut: write, onWait: () => { if (mine()) tellIt('frog', { id, asks: true }); },
    }) ?? {};
    if (!wrote) { write(end.out ?? end.stdout); write(end.stderr, { error: true }); }
    code = end.code ?? 0;
    for (const [name, text] of Object.entries(end.files ?? {})) {
      const full = name.startsWith('/') ? name : `${here}/${name}`, path = full.slice(home.length + 1);
      if (full.startsWith(home + '/') && typeof text === 'string' && files[path] !== text) changed.push({ path, text });
    }
  } catch (error) { write(`frog: ${error?.message ?? error}\n`, { error: true }); }
  if (!mine()) return;
  running.delete(id);
  for (const { path, text } of changed) files[path] = text;
  tellIt('frog', { id, ended: true, code, files: changed });
  if (changed.length) check(0);
}

// ---- The keyboard

// Escape leaves only when Ribbit has no use for it: a suggestion, a list, a search, a pane being carried, a field, the
// terminal, then the settings come first. The first listener sees the key before Ribbit, the second after it (what
// Ribbit takes is prevented, or never gets there).
let free = false, field = null;
const busy = '[data-popup]:not([hidden]), [data-carry="true"], [data-sizing="true"]';
addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { field = inField(); free = !e.repeat && !e.isComposing && !document.querySelector(busy); }
  // The browser would save, print or open a page: these keys are Ribbit's here, wherever the focus is.
  if ((e.metaKey || e.ctrlKey) && !e.altKey && ['s', 'p', 'o'].includes(e.key.toLowerCase())) e.preventDefault();
}, true);
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || !free || e.defaultPrevented) return;
  if (field) { if (field === document.activeElement) field.blur(); } else if (!call('back')) page?.leave();
});

/** The field that has the focus, other than the text of the editor. */
function inField() {
  const at = document.activeElement;
  return at?.matches('input, select, textarea') && !at.closest('[data-code-view]') ? at : null;
}

// What a box opens with (the word to find, the name to change) is selected: typing takes its place.
addEventListener('focusin', (e) => { if (e.target.matches('[data-code-view] input')) e.target.select(); });

// A file dropped on a page replaces it: not this one.
for (const type of ['dragover', 'drop']) addEventListener(type, (e) => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); e.dataTransfer.dropEffect = 'none'; } });

// ---- What the page calls

const still = matchMedia('(prefers-reduced-motion: reduce)');
const quiet = () => document.documentElement.setAttribute('data-lily-platform', still.matches ? 'reduced-motion' : '');
still.addEventListener('change', quiet);
quiet();

let narrow = false, low = false, built = false;
const NARROW = 640, LOW = 460;
addEventListener('resize', () => {
  if (!built || innerWidth === 0 || ((innerWidth < NARROW) === narrow && (innerHeight < LOW) === low)) return;
  [narrow, low] = [innerWidth < NARROW, innerHeight < LOW];
  tellIt('narrow', { narrow, low });
});

window.ribbit = {
  /** The editor measures its font once: the workbench is not built before the font is there (or late). */
  ready: Promise.race([document.fonts.load('14px "JetBrains Mono"').catch(() => {}), new Promise((ok) => setTimeout(ok, 1500))]),
  /** Whether these files can go in the workbench that is there: it can take a new text, not lose a file, nor get a panel or
   *  the theme of another page. */
  takes: (other, { runner, frog, theme = '' }) => !built || (Object.keys(files).join('\n') === Object.keys(other).join('\n') && !!runner === had.runner && !!frog === had.frog && theme === had.theme),
  open(theirs, { active, project, locale, compile, frog, runner, view: shown = true, theme = '', leave, colours: paint }) {
    // Files that no compiler reads have nothing against them.
    if (runner) compile ??= async () => ({ ok: true, module: null, problems: [] });
    page = { compile, frog, runner, leave, colours: paint };
    [problems, answer] = [[], null];
    had = { runner: !!runner, frog: !!frog, theme };
    given = { ...theirs };
    files = { ...theirs };
    home = '/' + (project.replace(/[^\p{L}\p{N}_.-]+/gu, '-') || 'projet');
    [narrow, low] = [innerWidth < NARROW, false];
    document.documentElement.lang = locale;
    tellIt('open', {
      files: Object.entries(given).map(([path, text]) => ({ path, text })), active, project, home, locale, narrow, frog: !!frog, theme, draws: !!runner, view: kept.view ?? shown,
      touch: matchMedia('(hover: none) and (pointer: coarse)').matches,
      platform: /Mac|iPhone|iPad/.test(navigator.platform) ? 'mac' : /Win/.test(navigator.platform) ? 'win' : 'linux', ...kept,
    });
    // The panel that was there the last time has the files of this time.
    if (built && document.querySelector('[data-preview-stage]')) shows(true);
    built = true;
    colours();
    check(0);
  },
  focus() { window.focus(); tellIt('focus'); },
  /** Whether the reader has changed something. */
  changed: () => Object.keys(files).some((path) => files[path] !== given[path]),
  /** The files, as the reader leaves them. */
  close() { clearTimeout(clock); turn++; view?.clear(); tellIt('close'); return { ...files }; },
};
