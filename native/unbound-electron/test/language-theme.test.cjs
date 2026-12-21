'use strict';
// The user's language and theme, and the ones an app chooses for its pages.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const LIB = path.join(__dirname, '..', 'lib', 'electron');
/** What `script` prints, run alone with `env` and `args`. */
const run = (script, env = {}, args = []) => {
  const { UNBOUND_ELECTRON_LOCALE: _l, UNBOUND_ELECTRON_DARK: _d, ...rest } = process.env;
  return JSON.parse(execFileSync(process.execPath, ['-e', `const LIB = ${JSON.stringify(LIB)}; ${script}`, '--', ...args], { env: { ...rest, ...env }, encoding: 'utf8' }));
};
const SAID = "const { app } = require(LIB + '/app.cjs'); console.log(JSON.stringify([app.getLocale(), app.getSystemLocale(), app.getPreferredSystemLanguages(), app.getLocaleCountryCode()]))";

test('the language of the user, then the one chosen', () => {
  assert.deepEqual(run(SAID, { UNBOUND_ELECTRON_LOCALE: 'fr_BE.UTF-8' }), ['fr-BE', 'fr-BE', ['fr-BE'], 'BE']);
  assert.deepEqual(run(SAID, { UNBOUND_ELECTRON_LOCALE: 'fr-BE' }, ['--lang=nl']).slice(0, 2), ['nl', 'fr-BE']);
  assert.deepEqual(run(`const { app: a } = require(LIB + '/app.cjs'); a.setLocale('de-CH'); ${SAID}`, { UNBOUND_ELECTRON_LOCALE: 'fr-BE' }).slice(0, 2), ['de-CH', 'fr-BE']);
  assert.deepEqual(run(`const { app: a } = require(LIB + '/app.cjs'); a.setLocale('de-CH'); a.setLocale(null); ${SAID}`, { UNBOUND_ELECTRON_LOCALE: 'fr-BE' }).slice(0, 2), ['fr-BE', 'fr-BE']);
  // What names no language is no choice.
  assert.deepEqual(run(`const { app: a } = require(LIB + '/app.cjs'); a.setLocale('"><script>'); ${SAID}`, { UNBOUND_ELECTRON_LOCALE: 'fr-BE' })[0], 'fr-BE');
});

test("macOS's own list of languages", { skip: process.platform !== 'darwin' }, () => {
  const system = execFileSync('/usr/bin/defaults', ['read', '-g', 'AppleLanguages'], { encoding: 'utf8' }).match(/[A-Za-z][\w-]*/g);
  assert.deepEqual(run(SAID)[2], system);
});

test('a theme chosen reaches every page, open or to come', () => {
  assert.deepEqual(run(`
    const { nativeTheme, _themeChanged } = require(LIB + '/system.cjs');
    const { _windows, _pageHosts } = require(LIB + '/windows.cjs');
    const said = [];
    _windows.set(1, { _command: (c) => said.push(['window', c]) });
    _pageHosts.add({ _command: (c) => said.push(['page', c]) });
    let updates = 0;
    nativeTheme.on('updated', () => updates++);
    nativeTheme.themeSource = 'light';
    nativeTheme.themeSource = 'light';
    _themeChanged(true); // (the system's, while another is chosen: nothing)
    const chosen = [nativeTheme.shouldUseDarkColors, updates];
    nativeTheme.themeSource = 'system';
    const system = nativeTheme.shouldUseDarkColors;
    _themeChanged(true); // (as it is)
    _themeChanged(false);
    console.log(JSON.stringify({ said, chosen, system, after: [nativeTheme.shouldUseDarkColors, updates] }));
    process.exit(0);`, { UNBOUND_ELECTRON_DARK: '1' }), {
    said: ['light', 'system'].flatMap((scheme) => ['window', 'page'].map((to) => [to, { op: 'setColorScheme', scheme }])),
    chosen: [false, 1],
    system: true,
    after: [false, 3],
  });
});
