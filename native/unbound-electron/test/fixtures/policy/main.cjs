'use strict';
// What the policies of site.cjs's pages would refuse, as the trace tells it on this process's stderr.
const { app, BrowserWindow } = require('electron');
const { site } = require('./site.cjs');

const lines = [];
const write = process.stderr.write.bind(process.stderr);
process.stderr.write = (text, ...rest) => {
  lines.push(...String(text).split('\n').filter((line) => line.startsWith('unbound-electron: policy ')));
  return write(text, ...rest);
};
app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 500, height: 500, show: false });
  const told = () => lines.splice(0).map((line) => /-> (\S*\/)(\w+)(?: \(sent on\))?: (\S+)/.exec(line)).map((m) => `${m[3]} ${m[3] === 'frame-src' && m[1].includes('localhost') ? 'elsewhere' : m[2]}`);
  const found = await (await site('content-security-policy')).run((url) => win.loadURL(url).catch(() => {}), told);
  process.stdout.write(`POLICY ${JSON.stringify(found)}\n`, () => app.exit(0));
});
app.on('window-all-closed', () => {});
