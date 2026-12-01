'use strict';
// A WebContentsView's page kept alive as in Electron (test/views-alive.test.cjs): the counter view's page is loaded in
// no window, put in one, moved to another and back, and counts on through it all (the same page, the same count); the
// busy view's page blocks its script for two seconds when pressed, and the counter's page goes on ticking and hearing
// presses meanwhile; the busy view's contents are zoomed (setZoomFactor, its own and not the counter's); a plain View's
// colour is drawn over the busy view. The window has no system title bar, so the views' `-webkit-app-region: drag` bars
// are the window's to drag. Printed: `VIEWSALIVE <json>` VIEWS_ALIVE_REPORT_MS after the app is ready; the app quits
// VIEWS_ALIVE_QUIT_MS after. userData in a temporary folder: the test's (VIEWS_ALIVE_USER_DATA), or one made here.
const { app, BrowserWindow, WebContentsView, View, ipcMain } = require('electron');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const userData = process.env.VIEWS_ALIVE_USER_DATA || fs.mkdtempSync(path.join(os.tmpdir(), 'views-alive-'));
if (!process.env.VIEWS_ALIVE_USER_DATA) process.on('exit', () => fs.rmSync(userData, { recursive: true, force: true }));
app.setPath('userData', userData);

const started = Date.now();
const report = { ready: [], ticks: [], pointer: [], wheel: [], blocked: [], size: [], steps: [], pids: {}, zoom: {} };
const at = () => Date.now() - started;

app.whenReady().then(() => {
  const one = new BrowserWindow({ width: 820, height: 540, title: 'Views alive', backgroundColor: '#e7e5e4', titleBarStyle: 'hidden' });
  one.loadFile(path.join(__dirname, 'window.html'));
  const make = () => new WebContentsView({ webPreferences: { preload: path.join(__dirname, 'preload.cjs') } });
  const counter = make();
  const busy = make();
  one.contentView.addChildView(busy);
  busy.setBounds({ x: 416, y: 56, width: 392, height: 472 });
  // A plain View over the busy view's foot: its colour drawn above that page.
  const strip = new View();
  strip.setBackgroundColor('#16a34a');
  one.contentView.addChildView(strip);
  strip.setBounds({ x: 416, y: 488, width: 392, height: 40 });
  const step = (name) => report.steps.push({ name, t: Date.now(), at: at(), pid: counter.webContents.getProcessId() });

  for (const channel of ['ready', 'tick', 'pointer', 'wheel', 'blocked', 'size']) {
    ipcMain.on(`alive:${channel}`, (_e, info) => {
      if (channel === 'tick' && info.role === 'busy') return;
      report[channel === 'tick' ? 'ticks' : channel].push(channel === 'tick' ? { count: info.count, t: info.t, born: info.born } : info);
    });
  }
  // The counter's page loaded in no window (a page host of its own), then put in the window, moved to another, and
  // back.
  let first = true;
  ipcMain.on('alive:ready', (_e, info) => {
    if (info.role !== 'counter' || !first) return;
    first = false;
    step('loaded in no window');
    setTimeout(() => {
      one.contentView.addChildView(counter);
      counter.setBounds({ x: 12, y: 56, width: 392, height: 472 });
      step('put in the window');
      setTimeout(() => {
        const two = new BrowserWindow({ width: 600, height: 500, title: 'Another window', titleBarStyle: 'hidden' });
        two.contentView.addChildView(counter);
        counter.setBounds({ x: 20, y: 20, width: 392, height: 300 });
        step('moved to another window');
        setTimeout(() => {
          one.contentView.addChildView(counter);
          counter.setBounds({ x: 12, y: 56, width: 392, height: 472 });
          step('moved back');
          setTimeout(() => two.destroy(), 300);
          // The busy view's contents zoomed: its own zoom, not the counter's.
          setTimeout(() => {
            busy.webContents.setZoomFactor(1.5);
            step('busy zoomed');
          }, 400);
        }, 900);
      }, 900);
    }, 500);
  });
  counter.webContents.loadFile(path.join(__dirname, 'page.html'), { query: { role: 'counter' } });
  busy.webContents.loadFile(path.join(__dirname, 'page.html'), { query: { role: 'busy' } });

  setTimeout(() => {
    report.pids = { counter: counter.webContents.getProcessId(), busy: busy.webContents.getProcessId(), window: one.webContents.getProcessId() };
    report.zoom = { counter: counter.webContents.getZoomLevel(), busy: busy.webContents.getZoomFactor() };
    process.stdout.write(`VIEWSALIVE ${JSON.stringify(report)}\n`);
  }, Number(process.env.VIEWS_ALIVE_REPORT_MS || 14000));
  setTimeout(() => app.quit(), Number(process.env.VIEWS_ALIVE_QUIT_MS || 18000));
});

app.on('window-all-closed', () => app.quit());
