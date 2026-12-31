'use strict';
// An app that wants to be alone on its profile (SINGLE_PROFILE), without a window: says whether it is (`LOCK true`), then each
// other start it hears (`SECOND {json}`). It ends when told no, when it has heard `quit`, or relaunches itself at `relaunch`.
const { app } = require('electron');

app.setPath('userData', process.env.SINGLE_PROFILE);
const say = (line) => process.stdout.write(`${line}\n`);
const alone = app.requestSingleInstanceLock({ from: process.env.SINGLE_NAME, when: [1, { two: 'é' }] });
say(`LOCK ${alone} ${app.hasSingleInstanceLock()} ${process.pid}`);
if (process.env.SINGLE_LOG) require('node:fs').appendFileSync(process.env.SINGLE_LOG, `${process.env.SINGLE_NAME} ${alone}\n`);
if (!alone) app.quit();
app.on('second-instance', (e, argv, cwd, data) => {
  say(`SECOND ${JSON.stringify({ argv: argv.slice(-2), cwd, data, ready: app.isReady() })}`);
  if (argv.includes('quit')) app.quit();
  if (argv.includes('relaunch')) {
    process.env.SINGLE_NAME = 'again';
    app.relaunch({ args: process.argv.slice(1).filter((a) => a !== 'first') });
    app.quit();
  }
});
if (process.env.SINGLE_NAME === 'again') setTimeout(() => app.quit(), 600);
