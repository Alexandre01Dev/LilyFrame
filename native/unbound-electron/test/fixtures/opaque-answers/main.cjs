// The page OPAQUE_ANSWERS_PAGE names (test/opaque-answers.test.cjs's servers), in a window whose session is signed in to
// the other site, OPAQUE_ANSWERS_OTHER, by a cookie: prints what the page says once its title says it is done, `OPAQUE {json}`, and quits.
const { app, BrowserWindow, session } = require('electron');

app.whenReady().then(async () => {
  const url = process.env.OPAQUE_ANSWERS_OTHER;
  await session.defaultSession.cookies.set({ url, name: 'who', value: 'the-user', sameSite: 'no_restriction', secure: true });
  const win = new BrowserWindow({ width: 800, height: 600, show: false });
  const end = (said) => {
    process.stdout.write(`OPAQUE ${JSON.stringify(said)}\n`, () => app.exit(0));
  };
  const look = setInterval(async () => {
    if (!win.webContents.getTitle().startsWith('done ')) return;
    clearInterval(look);
    const said = await win.webContents.executeJavaScript('window.said || ""');
    end(said ? JSON.parse(said) : { error: win.webContents.getTitle() });
  }, 100);
  win.loadURL(process.env.OPAQUE_ANSWERS_PAGE).catch((e) => end({ error: e.message }));
  setTimeout(() => end({ error: `not ended: ${win.webContents.getTitle()}` }), 70000).unref();
});
app.on('window-all-closed', () => app.quit());
