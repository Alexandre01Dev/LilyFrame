// A CommonJS main script that requires `electron` as Electron apps do (test/register.test.cjs).
const { app, BrowserWindow } = require('electron');
process.stdout.write(JSON.stringify({ app: typeof app, BrowserWindow: typeof BrowserWindow, name: app.getName() }));
process.exit(0);
