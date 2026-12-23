'use strict';
// Says `ready`, waits for its output to be closed (the test's end of the pipes), throws once, and writes how many errors
// nobody caught there were a second later.
const fs = require('node:fs');
const { app } = require('electron');

let errors = 0;
process.on('uncaughtExceptionMonitor', () => errors++);
app.whenReady().then(() => {
  process.stdout.write('ready\n');
  setTimeout(() => {
    process.stdout.write('nobody reads this\n');
    setTimeout(() => {
      fs.writeFileSync(process.env.CLOSED_OUTPUT_RESULT, String(errors));
      process.exit(0);
    }, 1000);
    throw new Error('thrown with nobody to read it');
  }, 300);
});
