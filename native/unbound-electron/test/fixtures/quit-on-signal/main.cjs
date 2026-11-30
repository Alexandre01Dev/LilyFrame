'use strict';
// An app that says how it quits: test/quit-on-signal.test.cjs sends it SIGTERM. QUIT_FIXTURE_PREVENT=1 prevents the quit.
const { app } = require('electron');
const say = (line) => process.stdout.write(`${line}\n`);
app.on('before-quit', (e) => {
  say('before-quit');
  if (process.env.QUIT_FIXTURE_PREVENT === '1') e.preventDefault();
});
app.on('will-quit', () => say('will-quit'));
app.on('quit', () => say('quit'));
process.on('exit', (code) => say(`exit ${code}`));
app.whenReady().then(() => say('ready'));
