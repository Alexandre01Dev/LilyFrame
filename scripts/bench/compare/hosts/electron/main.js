// The smallest Electron application: one window on the page it is given. Its size is the page's, as in every host here.
const { app, BrowserWindow } = require('electron')
const { PAGE, PROFILE, SIZE = '480x360', HIDDEN } = process.env, [width, height] = SIZE.split('x').map(Number)
if (PROFILE) app.setPath('userData', PROFILE)
app.whenReady().then(() => {
  const win = new BrowserWindow({ width, height, useContentSize: true, show: HIDDEN !== '1' })
  win.on('page-title-updated', (_, title) => { if (/^(BENCH|Lantern: used)/.test(title)) console.log(title) })
  win.once('ready-to-show', () => console.log('READY', `Electron ${process.versions.electron}, Chromium ${process.versions.chrome}`))
  win.loadFile(PAGE)
  // (In front, as the other hosts come: Chromium stops drawing a window that another one covers.)
  if (HIDDEN !== '1') app.focus({ steal: true })
})
app.on('window-all-closed', () => app.quit())
