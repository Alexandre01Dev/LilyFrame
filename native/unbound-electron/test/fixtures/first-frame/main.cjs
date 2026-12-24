'use strict';
// A view's page whose window says how it shows it while the page lays its first frame out (test/first-frame.test.cjs):
// what the window is told of the page's process (`viewRemote`) is held back until that process has begun its first turn
// (its start's stages, FROGLIGHT_TRACE_START=1), and the page is long enough to be laid out still when it is said.
// Printed: `FIRSTFRAME <json>`: the page's stages from there to its scripts' start (or for 40 s), in order; the app quits then.
const { app, BrowserWindow, WebContentsView } = require('electron');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'first-frame-'));
process.on('exit', () => fs.rmSync(folder, { recursive: true, force: true }));
app.setPath('userData', path.join(folder, 'user-data'));

const rows = Array.from({ length: 6000 }, (_, i) => `<tr><td>${i}<td>row of text ${i}<td><b>${i * 7}</b></tr>`).join('');
fs.writeFileSync(path.join(folder, 'long.html'), `<!doctype html><title>long</title><table>${rows}</table><script>document.title = 'started';</script>`);

fs.writeFileSync(path.join(folder, 'window.html'), '<!doctype html><title>window</title>');

const stages = [];
let own = 0;
let tell = null;
const write = process.stderr.write.bind(process.stderr);
const report = () => {
  process.stdout.write(`FIRSTFRAME ${JSON.stringify(stages)}\n`);
  app.quit();
};
process.stderr.write = (text, ...rest) => {
  for (const [, id, stage] of String(text).matchAll(/^\[window (\d+)\] start: (first poll finished|frame \d+ laid out|frame \d+ drawn|scripts started)/gm)) {
    if (Number(id) === own || stages.includes('scripts started')) continue;
    stages.push(stage);
    if (stage === 'first poll finished' && tell) {
      stages.push('told');
      tell();
    }
    if (stage === 'scripts started') setImmediate(report);
  }
  return write(text, ...rest);
};

app.whenReady().then(async () => {
  setTimeout(report, 40000).unref();
  const win = new BrowserWindow({ width: 800, height: 600 });
  own = win.id;
  await win.loadFile(path.join(folder, 'window.html'));
  const view = new WebContentsView();
  win.contentView.addChildView(view);
  view.setBounds({ x: 0, y: 0, width: 800, height: 600 });
  const show = win._showRemote;
  win._showRemote = (host) => {
    if (host._link) tell = () => show.call(win, host);
  };
  view.webContents.loadFile(path.join(folder, 'long.html'));
});
