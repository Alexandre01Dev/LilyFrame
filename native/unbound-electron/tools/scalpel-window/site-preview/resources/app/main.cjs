'use strict';

const { BlockList, isIP } = require('node:net');

const reserved = new Set('localhost local internal lan home arpa test invalid example onion corp intranet private alt'.split(' '));

// Check the original spelling first. URL would silently discard controls, :443 and dot segments.
function previewURL(input) {
  if (typeof input !== 'string' || input.length > 2048 || !input.startsWith('https://') || /[^A-Za-z0-9._~/-]/.test(input.slice(8))) return null;
  const [host, ...parts] = input.slice(8).split('/');
  const labels = host.toLowerCase().split('.');
  const top = labels.at(-1);
  if (host.length > 253 || labels.length < 2 || !/^[a-z]{2,63}$/.test(top) || reserved.has(top)) return null;
  if (labels.some((s) => !/^[a-z0-9-]{1,63}$/.test(s) || s.startsWith('-') || s.endsWith('-') || s.startsWith('xn--'))) return null;
  if (parts.some((s, i) => s.startsWith('.') || (i < parts.length - 1 && (!s || s.includes('.'))))) return null;
  const last = parts.at(-1) || '';
  if (last.includes('.') && !/^[^.]+\.html?$/i.test(last)) return null;
  return new URL(input).href;
}

// Reject a mixed public/private DNS answer too. The transport does its own lookup afterwards.
const excluded = new BlockList();
for (const cidr of [
  '0.0.0.0/8', '10.0.0.0/8', '100.64.0.0/10', '127.0.0.0/8', '169.254.0.0/16', '172.16.0.0/12',
  '192.0.0.0/24', '192.0.2.0/24', '192.88.99.0/24', '192.168.0.0/16', '198.18.0.0/15',
  '198.51.100.0/24', '203.0.113.0/24', '224.0.0.0/3',
  '2001::/23', '2001:db8::/32', '2002::/16', '3fff::/20',
]) {
  const [address, bits] = cidr.split('/');
  excluded.addSubnet(address, Number(bits), isIP(address) === 6 ? 'ipv6' : 'ipv4');
}

function publicAddress({ address }) {
  if (isIP(address) === 4) return !excluded.check(address);
  return isIP(address) === 6 && /^[23][0-9a-f]{3}:/i.test(address) && !excluded.check(address, 'ipv6');
}

function restrict(ses, page) {
  const prefix = page.origin + '/';
  const assets = new Set(['stylesheet', 'script', 'font', 'image']);
  ses.setPermissionCheckHandler(() => false);
  ses.setPermissionRequestHandler((_contents, _permission, answer) => answer(false));
  ses.on('will-download', (event) => event.preventDefault());
  ses.webRequest.onBeforeRequest(({ url, resourceType, method }, answer) => {
    const allowed = resourceType === 'mainFrame' ? url === page.href : assets.has(resourceType) && url.startsWith(prefix);
    answer({ cancel: method !== 'GET' || !allowed });
  });
  ses.webRequest.onHeadersReceived(({ responseHeaders, resourceType }, answer) => {
    let html = false;
    for (const [name, values] of Object.entries(responseHeaders || {})) {
      if (/^content-disposition$/i.test(name) && /\battachment\b/i.test(String(values))) return answer({ cancel: true });
      if (/^content-type$/i.test(name)) html = /^\s*text\/html\s*(;|$)/i.test(String(values));
    }
    answer({ cancel: resourceType === 'mainFrame' && !html });
  });
}

async function start({ app, BrowserWindow, Menu, session }, env) {
  const url = previewURL(env.SCALPEL_PREVIEW_URL);
  delete env.SCALPEL_PREVIEW_URL;
  delete env.UNBOUND_ELECTRON_FROGLIGHT_ARGS;
  if (!url) return app.exit(2);
  const page = new URL(url);
  app.on('window-all-closed', () => app.quit());
  Menu.setApplicationMenu(null);
  await app.whenReady();
  const ses = session.fromPartition('scalpel-site-preview', { cache: false });
  if (ses.isPersistent()) return app.exit(2);
  const { endpoints } = await ses.resolveHost(page.hostname);
  if (!endpoints.length || !endpoints.every(publicAddress)) return app.exit(2);
  restrict(ses, page);
  const win = new BrowserWindow({
    width: 1100, height: 760, title: page.hostname, autoHideMenuBar: true,
    webPreferences: {
      session: ses, sandbox: true, contextIsolation: true, nodeIntegration: false,
      webSecurity: true, webviewTag: false, devTools: false,
    },
  });
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  for (const event of ['will-frame-navigate', 'will-navigate', 'will-redirect', 'will-attach-webview']) {
    win.webContents.on(event, (e) => e.preventDefault());
  }
  await win.loadURL(page.href);
}

// unbound-electron requires the main module after registering the browser process.
if (process.type === 'browser') {
  const electron = require('electron');
  start(electron, process.env).catch(() => {
    process.stderr.write('Scalpel: site preview unavailable.\n');
    electron.app.exit(1);
  });
}

module.exports = { previewURL, start };
