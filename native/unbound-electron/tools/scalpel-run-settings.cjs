'use strict';
// The settings of an experimental unbound run (tools/scalpel-unbound.cjs), chosen on scalpel's confirmation screen
// before it starts: FrogLight's options for every window of the app (given through UNBOUND_ELECTRON_FROGLIGHT_ARGS),
// and unbound-electron's for its main process (its environment). Each setting starts at `default`, which passes
// nothing: the windows and the main process then do as they do without scalpel. What a choice passes is said beside
// it, the flag or the variable, so that a porting session can be run again by hand.
//
// Settings are plain data: { values: { <id>: <value> } (the ones not at their default), userAgent: '<the user's own
// user agent>', extra: '<more FrogLight arguments>' }. The texts are English, translated where they are drawn
// (tools/scalpel-strings.cjs); an option's `name` is a name, kept as it is (a scroll bar's system, a renderer, a locale).
//
// The user agent is the user's to type, or scalpel's --user-agent to give: no value is offered for it here, nor
// anywhere in scalpel. Empty, the run says what it is (LilyFrame's own user agent).

const RENDERERS = { darwin: ['metal', 'opengl'], win32: ['d3d12', 'd3d11', 'vulkan', 'opengl'], linux: ['vulkan', 'opengl'] };
const RENDERER_NAMES = { metal: 'Metal', opengl: 'OpenGL', vulkan: 'Vulkan', d3d11: 'Direct3D 11', d3d12: 'Direct3D 12' };

const DEFAULT = { value: 'default', label: 'default' };
const ON_OFF = [DEFAULT, { value: 'on', label: 'on' }, { value: 'off', label: 'off' }];

const GROUPS = [
  { id: 'windows', title: 'Its windows (FrogLight)', about: 'For every window of the app, through UNBOUND_ELECTRON_FROGLIGHT_ARGS.' },
  { id: 'main', title: 'Its main process (unbound-electron)', about: 'In its environment.' },
];

const SETTINGS = [
  {
    id: 'net',
    group: 'windows',
    label: 'Network',
    flag: '--net',
    about: "What the page's scripts may reach. By default an Electron renderer's: every origin and the local network. The web: every origin but the local network. Its files: only its own.",
    options: [DEFAULT, { value: '*', label: 'the web' }, { value: 'site', label: 'its files' }, { value: 'off', label: 'none' }],
    args: (v) => ['--net', v],
  },
  {
    id: 'pageZoom',
    group: 'windows',
    label: 'Page zoom',
    flag: '--page-zoom',
    about: 'Whether the page zooms at all: ⌘ or Ctrl with + − 0, Ctrl and the wheel, the pinch. On by default.',
    options: ON_OFF,
    args: (v) => ['--page-zoom', v],
  },
  {
    id: 'pinchZoom',
    group: 'windows',
    label: 'Trackpad pinch',
    flag: '--pinch-zoom',
    about: "The pinch magnifies the page as a browser's does, its layout kept; the page hears it first, as a wheel with Ctrl held. On by default.",
    options: ON_OFF,
    args: (v) => ['--pinch-zoom', v],
  },
  {
    id: 'wheelZoom',
    group: 'windows',
    label: 'Ctrl + wheel',
    flag: '--wheel-zoom',
    about: "Ctrl and the wheel zoom the page; off, as in an Electron app's window, only the keys do. On by default.",
    options: ON_OFF,
    args: (v) => ['--wheel-zoom', v],
  },
  {
    id: 'zoom',
    group: 'windows',
    label: 'Zoom at start',
    flag: '--zoom',
    about: 'The zoom each window opens at, before the app sets its own. 100% by default.',
    options: [DEFAULT, ...[75, 90, 110, 125, 150, 200].map((n) => ({ value: String(n), name: `${n}%` }))],
    args: (v) => ['--zoom', v],
  },
  {
    id: 'wheel',
    group: 'windows',
    label: 'Scrolling',
    flag: '--wheel',
    about: "How a wheel's notch scrolls: smooth, as Chromium does, or at once. FrogLight's by default.",
    options: [DEFAULT, { value: 'chromium', label: 'smooth' }, { value: 'instant', label: 'at once' }],
    args: (v) => ['--wheel', v],
  },
  {
    id: 'scrollbar',
    group: 'windows',
    label: 'Scroll bars',
    flag: '--scrollbar',
    about: "Whose scroll bars the page draws. FrogLight's by default.",
    options: [DEFAULT, ...[['macos', 'macOS'], ['chrome', 'Chrome'], ['win11', 'Windows 11'], ['win10', 'Windows 10'], ['linux', 'Linux']].map(([value, name]) => ({ value, name }))],
    args: (v) => ['--scrollbar', v],
  },
  {
    id: 'appearance',
    group: 'windows',
    label: 'Appearance',
    flag: '--color-scheme',
    variable: 'UNBOUND_ELECTRON_DARK',
    about: "Light or dark, for the page (prefers-color-scheme) and for the app (nativeTheme). The system's by default.",
    options: [DEFAULT, { value: 'light', label: 'light' }, { value: 'dark', label: 'dark' }],
    args: (v) => ['--color-scheme', v],
    env: (v) => ({ UNBOUND_ELECTRON_DARK: v === 'dark' ? '1' : '0' }),
  },
  {
    id: 'renderer',
    group: 'windows',
    label: 'Renderer',
    flag: '--renderer',
    about: "The GPU interface FrogLight draws with. The system's best by default.",
    options: [DEFAULT, ...(RENDERERS[process.platform] || RENDERERS.linux).map((value) => ({ value, name: RENDERER_NAMES[value] }))],
    args: (v) => ['--renderer', v],
  },
  {
    id: 'folders',
    group: 'windows',
    label: 'Folders',
    flag: '--folder-access',
    about: "What the page's file access reaches. By default the folders granted and those picked in a dialog; or the whole home folder, desktop VS Code's (the run's home is its scratch folder).",
    options: [DEFAULT, { value: 'user', label: 'the whole home' }],
    args: (v) => ['--folder-access', v],
  },
  {
    id: 'clipboard',
    group: 'windows',
    label: 'Page clipboard',
    flag: '--grant',
    about: "Whether the page's own scripts may write or read the clipboard (navigator.clipboard). Neither by default: the app's main process has its own.",
    options: [DEFAULT, { value: 'write', label: 'writes' }, { value: 'read-write', label: 'reads and writes' }],
    args: (v) => ['--grant', v === 'write' ? 'clipboard-write' : 'clipboard-read,clipboard-write'],
  },
  {
    id: 'jsFlags',
    group: 'main',
    label: 'V8 young generation',
    variable: 'UNBOUND_ELECTRON_JS_FLAGS',
    about: "The V8 flags of the main process and the utility processes. By default a young generation of 1 MB a semi-space, for memory; V8's own allocates faster, in more memory.",
    options: [DEFAULT, { value: 'v8', label: "V8's own" }],
    env: () => ({ UNBOUND_ELECTRON_JS_FLAGS: '' }),
  },
  {
    id: 'threads',
    group: 'main',
    label: 'Utility processes',
    variable: 'UNBOUND_ELECTRON_UTILITY_THREADS',
    about: "Utility processes as threads of the main process, a Node saved for each. By default processes of their own, as Electron's.",
    options: [DEFAULT, { value: 'threads', label: 'threads' }],
    env: () => ({ UNBOUND_ELECTRON_UTILITY_THREADS: '1' }),
  },
  {
    id: 'locale',
    group: 'main',
    label: 'Locale',
    variable: 'UNBOUND_ELECTRON_LOCALE',
    about: "What app.getLocale() answers. The system's by default.",
    options: [DEFAULT, ...['en-US', 'fr-FR', 'de-DE', 'es-ES', 'pt-BR', 'ja-JP'].map((value) => ({ value, name: value }))],
    env: (v) => ({ UNBOUND_ELECTRON_LOCALE: v }),
  },
  {
    id: 'output',
    group: 'main',
    label: 'Output',
    variable: 'UNBOUND_ELECTRON_QUIET',
    about: 'What the run writes in its log: everything by default, or only its windows\' errors.',
    options: [DEFAULT, { value: 'quiet', label: 'errors only' }],
    env: () => ({ UNBOUND_ELECTRON_QUIET: '1' }),
  },
];

const EXTRA_MAX = 400;
const EXTRA = {
  id: 'extra',
  group: 'windows',
  label: 'More FrogLight arguments',
  variable: 'UNBOUND_ELECTRON_FROGLIGHT_ARGS',
  about: "Any other of FrogLight's options, for every window, after the ones above: split on spaces, or a JSON array of strings for one with a space in it.",
  max: EXTRA_MAX,
};
const USER_AGENT = {
  id: 'userAgent',
  group: 'main',
  label: 'User agent',
  variable: 'UNBOUND_ELECTRON_USER_AGENT',
  about: "The user agent app.userAgentFallback, the app's sessions and its pages start from, in place of LilyFrame's own; the app may still add to it. Empty: LilyFrame's own user agent.",
  placeholder: "empty: LilyFrame's own user agent",
  max: 400,
};
/** The typed settings, each kept under its id, in the order ↑ and ↓ reach them after the ones above. */
const TEXTS = [USER_AGENT, EXTRA];

/** A typed setting's text as it is kept, cut to its length; the user agent's on one line (it goes in a header). */
function textOf(id, given) {
  if (typeof given !== 'string') return '';
  const text = id === USER_AGENT.id ? given.replace(/[\u0000-\u001f\u007f]/g, '') : given;
  return text.slice(0, (id === USER_AGENT.id ? USER_AGENT : EXTRA).max);
}

const byId = new Map(SETTINGS.map((s) => [s.id, s]));

/** Settings as given (a saved file's, say) made sound: known ids, known values, a string of arguments. */
function normalize(given) {
  const values = {};
  const g = given && typeof given === 'object' ? given : {};
  for (const [id, value] of Object.entries(g.values && typeof g.values === 'object' ? g.values : {})) {
    const setting = byId.get(id);
    if (setting && value !== 'default' && setting.options.some((o) => o.value === value)) values[id] = value;
  }
  return { values, userAgent: textOf(USER_AGENT.id, g.userAgent), extra: textOf(EXTRA.id, g.extra) };
}

const valueOf = (settings, id) => (settings && settings.values && settings.values[id]) || 'default';

/** A setting set to `value` (its default taking it out of `values`). */
function withValue(settings, id, value) {
  const setting = byId.get(id);
  if (!setting || !setting.options.some((o) => o.value === value)) return settings;
  const values = { ...settings.values };
  if (value === 'default') delete values[id];
  else values[id] = value;
  return { ...settings, values };
}

/** A setting moved to its next option (`step` 1) or its previous one (-1), wrapping round. */
function stepped(settings, id, step) {
  const setting = byId.get(id);
  if (!setting) return settings;
  const at = setting.options.findIndex((o) => o.value === valueOf(settings, id));
  const n = setting.options.length;
  return withValue(settings, id, setting.options[(((at + step) % n) + n) % n].value);
}

/**
 * The more FrogLight arguments, as UNBOUND_ELECTRON_FROGLIGHT_ARGS reads them (lib/froglight.cjs's extraArgs): split on
 * spaces, or a JSON array of strings when it starts with `[`. { args } or { problem }.
 */
function extraArgs(text) {
  const value = String(text || '');
  if (value.trimStart().startsWith('[')) {
    let list;
    try {
      list = JSON.parse(value);
    } catch {
      return { args: [], problem: 'not a JSON array of strings' };
    }
    if (!Array.isArray(list) || !list.every((a) => typeof a === 'string')) return { args: [], problem: 'not a JSON array of strings' };
    return { args: list };
  }
  return { args: value.split(/\s+/).filter(Boolean) };
}

/**
 * What a run's settings pass: { args } FrogLight's, for every window; { env } the main process's variables (a value
 * may be empty: set, and empty, but never the user agent: an empty one is not passed at all); { problem } when the more
 * arguments do not read.
 */
function runOf(settings) {
  const args = [];
  const env = {};
  for (const setting of SETTINGS) {
    const value = valueOf(settings, setting.id);
    if (value === 'default') continue;
    if (setting.args) args.push(...setting.args(value));
    if (setting.env) Object.assign(env, setting.env(value));
  }
  const userAgent = textOf(USER_AGENT.id, settings && settings.userAgent).trim();
  if (userAgent) env[USER_AGENT.variable] = userAgent;
  const extra = extraArgs(settings && settings.extra);
  args.push(...extra.args);
  return { args, env, problem: extra.problem || null };
}

/** A run's settings said in one line: its flags, then its variables (a value with a space quoted). */
function describe(run) {
  const quote = (v) => (v === '' ? "''" : /[\s'"]/.test(v) ? JSON.stringify(v) : v);
  return [...run.args.map(quote), ...Object.entries(run.env).map(([k, v]) => `${k}=${quote(v)}`)].join(' ');
}

/**
 * What FrogLight said when it refused its arguments: a window's output, `froglight: <problem>` then the usage of its
 * options (`usage: froglight <page.lfb> [--size …`). Its other usage, given no page, follows no problem.
 */
function refusal(lines) {
  for (let i = 0; i < lines.length; i++) {
    if (!/usage: froglight \S+ \[--/.test(lines[i])) continue;
    const said = /froglight: (.+)$/.exec(lines[i - 1] || '');
    return said ? said[1].trim() : 'its arguments';
  }
  return null;
}

module.exports = { GROUPS, SETTINGS, EXTRA, EXTRA_MAX, USER_AGENT, TEXTS, textOf, normalize, valueOf, withValue, stepped, extraArgs, runOf, describe, refusal };
