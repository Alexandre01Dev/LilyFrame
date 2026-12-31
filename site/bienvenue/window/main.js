// Opens the visit in a window that has nothing of the system's: no title bar, no buttons. The page draws them (source/bar.fletx) and says what it wants, « close », on the channel « window ».
// VISIT=<folder>: the visit built as native code (it is given leave to run) or for the web.
const { app, BrowserWindow, ipcMain } = require('electron')
const { existsSync } = require('node:fs')
const { join } = require('node:path')

const visit = process.env.VISIT ?? join(__dirname, '../built'), native = existsSync(join(visit, 'app.html'))
// (FrogLight shows a page as it last was while it opens: the visit always begins with its film, and leaves no picture of itself behind)
process.env.FROGLIGHT_STARTUP_SNAPSHOT ??= '0'
app.whenReady().then(() => {
  // (for this window alone, which shows our own page: never for a page of the web)
  if (native) process.env.UNBOUND_ELECTRON_FROGLIGHT_ARGS = JSON.stringify(['--grant', 'froglet-native'])
  const win = new BrowserWindow({ width: 1280, height: 800, minWidth: 420, minHeight: 420, frame: false, backgroundColor: '#07161B', webPreferences: { devTools: true } })
  const does = { close: () => win.close(), minimize: () => win.minimize(), zoom: () => win.isMaximized() ? win.unmaximize() : win.maximize() }
  does.maximize = does.zoom
  // (our own page alone: F12, or the key drawn in its second scene, opens LilyFrame's inspector on it)
  does.inspector = () => win.webContents.toggleDevTools()
  ipcMain.on('window', (event, what) => { if (event.sender === win.webContents) does[what.startsWith('{') ? JSON.parse(what).do : what]?.() })
  win.webContents.on('page-title-updated', (event, title) => { if (title.startsWith('window:')) does[title.slice(7)]?.() })
  if (native) require('./sites.cjs').sites(win)
  win.loadFile(join(visit, native ? 'app.html' : 'index.html'), { search: 'window' + (native ? '&sites' : '&title') + '&lang=' + (process.env.VISIT_LANG ?? 'en') + (process.platform === 'darwin' ? '&mac' : '') + (process.env.VISIT_MORE ?? '') })
})
app.on('window-all-closed', () => app.quit())
