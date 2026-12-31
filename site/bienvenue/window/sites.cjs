// The pages of the web that float in the scene « sites » (source/sites.fletx): each is a real one, in a view of its own. The page says where each stands, on the
// channel « sites », and this puts it there; what the views learn goes back the same way. The profile is a folder of this run alone, removed at the end, or at the next start after a crash;
// nothing a site asks for is granted.
// The page asks (channel « sites », JSON): stand, go, back, ahead, again, whole, shut, away; and star, { do: 'star', url }: opens our page on GitHub, https://github.com/<name>[/<project>] and nothing else, in the visitor's own browser.
const { app, ipcMain, shell, View, WebContentsView, session } = require('electron')
const { mkdtempSync, readdirSync, rmSync } = require('node:fs')
const { tmpdir } = require('node:os')
const { join } = require('node:path')

// A folder is named with the number of the process it belongs to: one whose process ended without a word (a crash) goes at the next start.
const MINE = 'lilyframe-visit-'
const away = (folder) => { try { rmSync(folder, { recursive: true, force: true }) } catch {} }
const alive = (pid) => { try { process.kill(pid, 0); return true } catch (e) { return e.code === 'EPERM' } }
for (const name of readdirSync(tmpdir())) if (name.startsWith(MINE) && !alive(+name.slice(MINE.length).split('-')[0])) away(join(tmpdir(), name))

const isWeb = (url) => /^https?:\/\//i.test(url)
// Our page on GitHub opens in the visitor's own browser. Only an address of this form does, and only our own page can ask (below): no page of the web is heard on this channel.
const isOurs = (url) => /^https:\/\/github\.com\/[\w.-]+(\/[\w.-]+)?\/?$/.test(url)

exports.sites = (win) => {
  const views = new Map(), folder = mkdtempSync(join(tmpdir(), `${MINE}${process.pid}-`))
  let profile = null, order = ''
  const own = () => {
    if (profile) return profile
    profile = session.fromPath(folder)
    profile.setPermissionRequestHandler((contents, what, answer) => answer(false))
    profile.setPermissionCheckHandler(() => false)
    profile.on('will-download', (event) => event.preventDefault())
    profile.setCompileCache?.({ folder: join(folder, 'compiled') })
    return profile
  }
  const forget = () => away(folder)
  const tell = (what) => { if (!win.isDestroyed()) win.webContents.send('sites', JSON.stringify(what)) }

  const made = (id, url) => {
    const view = new WebContentsView({ webPreferences: { session: own(), sandbox: true } }), page = view.webContents
    // Where it has been, and where it is in that: the way back and the way on.
    const been = [], it = { view, was: '', at: -1, been, steps: false }
    const says = (more) => {
      const now = page.getURL()
      if (isWeb(now) && now !== been[it.at]) { if (it.steps) been[it.at] = now; else { been.length = ++it.at; been.push(now) } }
      if (more.busy === false) it.steps = false
      tell({ id, url: now, title: page.getTitle(), back: it.at > 0, ahead: it.at < been.length - 1, ...more })
    }
    view.setVisible(false)
    page.setWindowOpenHandler(({ url: next }) => { if (isWeb(next)) page.loadURL(next); return { action: 'deny' } })
    page.on('will-navigate', (event, next) => { if (!isWeb(next)) event.preventDefault() })
    page.on('did-start-navigation', (event, next, same, main) => { if (main && !same) says({ busy: true }) })
    page.on('compiled', ({ from, reused, total, ms }) => says({ compiled: { from, reused, total, ms } }))
    page.on('did-finish-load', () => says({ busy: false }))
    page.on('did-fail-load', (event, code, why, address, main) => { if (main && code !== -3) says({ busy: false, failed: String(why || code), url: address || page.getURL() }) })
    page.on('page-title-updated', () => says({}))
    page.on('focus', () => says({ focus: true }))
    win.contentView.addChildView(view)
    page.loadURL(url).catch(() => {})
    views.set(id, it)
  }
  const step = (id, by) => { const it = views.get(id), next = it?.been[it.at + by]; if (!next) return; it.at += by; it.steps = true; it.view.webContents.loadURL(next).catch(() => {}) }
  const shut = (id) => { const one = views.get(id); if (!one) return; views.delete(id); win.contentView.removeChildView(one.view); one.view.webContents.close() }

  const does = {
    // Where they stand, the furthest first: { list: [{ id, url, x, y, w, h, turn (16 numbers, or none: it faces us and takes the hand), seen, round }] }
    stand: ({ list }) => {
      for (const one of list) if (!views.has(one.id) && isWeb(one.url)) made(one.id, one.url)
      const there = list.filter(({ id }) => views.has(id)), now = there.map(({ id }) => id).join()
      if (now !== order) { order = now; there.forEach(({ id }, n) => win.contentView.addChildView(views.get(id).view, n)) }
      for (const { id, x, y, w, h, turn, seen, round } of there) {
        const it = views.get(id), { view } = it, was = JSON.stringify([x, y, w, h, turn, seen, round])
        if (was === it.was) continue
        it.was = was
        view.setBounds({ x, y, width: Math.max(1, w), height: Math.max(1, h) })
        view.setTransform(turn ?? null, { opacity: seen })
        view.setBorderRadius(round)
        view.setVisible(seen > 0.01)
      }
    },
    go: ({ id, url }) => { const it = views.get(id); if (it && isWeb(url)) { it.steps = false; it.view.webContents.loadURL(url).catch(() => {}); it.view.webContents.focus() } }, // (the keys are the page's from then on)
    back: ({ id }) => step(id, -1),
    ahead: ({ id }) => step(id, 1),
    again: ({ id }) => views.get(id)?.view.webContents.reload(),
    // (all of the address, as a press in it asks)
    whole: () => { for (const type of ['keyDown', 'keyUp']) win.webContents.sendInputEvent({ type, keyCode: 'A', modifiers: [process.platform === 'darwin' ? 'meta' : 'control'] }) },
    star: ({ url }) => { if (isOurs(url)) shell.openExternal(url).catch(() => {}) },
    shut: ({ id }) => shut(id),
    away: () => { for (const id of [...views.keys()]) shut(id); order = '' },
  }
  ipcMain.on('sites', (event, text) => { if (event.sender !== win.webContents) return; const { do: what, ...given } = JSON.parse(text); does[what]?.(given) })
  win.on('closed', () => { views.clear(); forget() })
  // (Once more at the very end: the cookies are written once more as the process ends, and brought the folder back.)
  app.on('will-quit', () => { forget(); process.once('exit', forget) })
}
