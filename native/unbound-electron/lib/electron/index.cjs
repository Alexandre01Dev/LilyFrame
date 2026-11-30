'use strict';
// The `electron` module of an app's main process, as `require('electron')` gives it (register.cjs resolves the name
// here, and makes the module an `import` gets from its keys). Each module is loaded when first used, as Electron's
// getters are. The names are those of Electron's main process (lib/browser/api/module-list.ts and the common list:
// nativeImage, shell), MessagePortMain besides; test/register.test.cjs holds Electron's list.

const modules = {
  app: () => require('./app.cjs').app,
  autoUpdater: () => require('./system.cjs').autoUpdater,
  BaseWindow: () => require('./windows.cjs').BrowserWindow,
  BrowserView: () => require('./windows.cjs').BrowserView || class BrowserView {},
  BrowserWindow: () => require('./windows.cjs').BrowserWindow,
  clipboard: () => require('./system.cjs').clipboard,
  ClipboardItem: () => require('./system.cjs').ClipboardItem,
  contentTracing: () => require('./system.cjs').contentTracing,
  crashReporter: () => require('./system.cjs').crashReporter,
  desktopCapturer: () => require('./system.cjs').desktopCapturer,
  dialog: () => require('./dialog.cjs').dialog,
  globalShortcut: () => require('./system.cjs').globalShortcut,
  ImageView: () => require('./system.cjs').ImageView,
  inAppPurchase: () => require('./system.cjs').inAppPurchase,
  ipcMain: () => require('./ipc.cjs').ipcMain,
  Menu: () => require('./menu.cjs').Menu,
  MenuItem: () => require('./menu.cjs').MenuItem,
  MessageChannelMain: () => require('./ports.cjs').MessageChannelMain,
  MessagePortMain: () => require('./ports.cjs').MessagePortMain,
  nativeImage: () => require('./system.cjs').nativeImage,
  nativeTheme: () => require('./system.cjs').nativeTheme,
  net: () => require('./system.cjs').net,
  netLog: () => require('./protocol.cjs').session.defaultSession.netLog,
  Notification: () => require('./system.cjs').Notification,
  powerMonitor: () => require('./system.cjs').powerMonitor,
  powerSaveBlocker: () => require('./system.cjs').powerSaveBlocker,
  protocol: () => require('./protocol.cjs').protocol,
  pushNotifications: () => require('./system.cjs').pushNotifications,
  safeStorage: () => require('./system.cjs').safeStorage,
  screen: () => require('./system.cjs').screen,
  ServiceWorkerMain: () => require('./system.cjs').ServiceWorkerMain,
  session: () => require('./protocol.cjs').session,
  sharedTexture: () => require('./system.cjs').sharedTexture,
  ShareMenu: () => require('./system.cjs').ShareMenu,
  shell: () => require('./system.cjs').shell,
  systemPreferences: () => require('./system.cjs').systemPreferences,
  TouchBar: () => require('./system.cjs').TouchBar,
  Tray: () => require('./system.cjs').Tray,
  utilityProcess: () => require('./utility.cjs').utilityProcess,
  View: () => require('./system.cjs').View,
  webContents: () => require('./windows.cjs').webContents,
  WebContentsView: () => require('./system.cjs').WebContentsView,
  webFrameMain: () => ({ fromId: () => null, fromFrameToken: () => null }),
};

const electron = {};
for (const [name, load] of Object.entries(modules)) {
  let value;
  let loaded = false;
  Object.defineProperty(electron, name, {
    enumerable: true,
    get() {
      if (!loaded) {
        value = load();
        loaded = true;
      }
      return value;
    },
  });
}

module.exports = electron;
module.exports.names = Object.keys(modules);
Object.defineProperty(module.exports, 'names', { enumerable: false });
