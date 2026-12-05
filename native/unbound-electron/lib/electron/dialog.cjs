'use strict';
// dialog: the system's file dialogs, shown by a window's FrogLight (desktop.rs, modal to it, as Electron's are with a
// parent window), and message boxes.
//
// A file dialog goes to the window given, else the focused one, else any window with a page; with none, the system's
// own command (macOS: osascript; Linux: zenity; Windows: PowerShell). Message boxes are that command's too.
//
// Not as in Electron (docs/electron-compat.md): `filters` are not applied (any file can be chosen), there is no
// `securityScopedBookmarks`, and a message box has at most the three buttons macOS's alert has (the others are left out).
//
// For tests: UNBOUND_ELECTRON_TEST_DIALOG (read by the window's FrogLight: the paths a file dialog answers, separated by
// the platform's path delimiter, `cancel` for a cancelled one) and UNBOUND_ELECTRON_TEST_MESSAGEBOX (the button index a
// message box answers) answer without showing anything.

const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');
const { systemCommand } = require('../system-command.cjs');

const lazy = {
  get windows() {
    return require('./windows.cjs');
  },
};

/** Electron's (window?, options) arguments. */
function split(a, b) {
  if (a && typeof a === 'object' && typeof a._dialog === 'function') return [a, b || {}];
  return [null, a || {}];
}

function dialogWindow(win) {
  const { BrowserWindow } = lazy.windows;
  const candidates = [win, BrowserWindow.getFocusedWindow(), ...BrowserWindow.getAllWindows()];
  return candidates.find((w) => w && !w.isDestroyed() && w._child) || null;
}

function openOptions(options) {
  const props = new Set(options.properties || ['openFile']);
  return {
    files: props.has('openFile') || !props.has('openDirectory'),
    folders: props.has('openDirectory'),
    multiple: props.has('multiSelections'),
    title: options.title || undefined,
    button: options.buttonLabel || undefined,
    defaultPath: options.defaultPath || undefined,
  };
}

function testPaths(kind) {
  const value = process.env.UNBOUND_ELECTRON_TEST_DIALOG;
  if (value === undefined) return undefined;
  if (value === 'cancel' || value === '') return [];
  const list = value.split(path.delimiter).filter(Boolean);
  return kind === 'save' ? list.slice(0, 1) : list;
}

// ---- The system's commands, with no window ----

/** The system's command `name` (by its absolute path, never through PATH) run with `args`: one not found has failed. */
function command(name, args) {
  const file = systemCommand(name);
  if (!file) return { status: null, stdout: '', stderr: '' };
  return spawnSync(file, args, { encoding: 'utf8' });
}

function osascript(script) {
  const r = spawnSync('/usr/bin/osascript', ['-e', script], { encoding: 'utf8' });
  if (r.status !== 0) return null;
  return r.stdout.replace(/\n$/, '');
}
const asText = (s) => `"${String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"`;

function commandOpen(o) {
  if (process.platform === 'darwin') {
    const what = o.folders && !o.files ? 'folder' : 'file';
    const parts = [`choose ${what}`];
    if (o.title) parts.push(`with prompt ${asText(o.title)}`);
    if (o.defaultPath) parts.push(`default location POSIX file ${asText(o.defaultPath)}`);
    if (o.multiple) parts.push('with multiple selections allowed');
    const out = osascript(`set r to ${parts.join(' ')}\nif class of r is list then\nset t to ""\nrepeat with f in r\nset t to t & POSIX path of f & linefeed\nend repeat\nreturn t\nelse\nreturn POSIX path of r\nend if`);
    return out === null ? [] : out.split('\n').filter(Boolean).map((p) => (p.length > 1 ? p.replace(/\/$/, '') : p));
  }
  if (process.platform === 'linux') {
    const args = ['--file-selection'];
    if (o.folders && !o.files) args.push('--directory');
    if (o.multiple) args.push('--multiple', '--separator=\n');
    if (o.title) args.push(`--title=${o.title}`);
    if (o.defaultPath) args.push(`--filename=${o.defaultPath}`);
    const r = command('zenity', args);
    return r.status === 0 ? r.stdout.split('\n').filter(Boolean) : [];
  }
  if (process.platform === 'win32') {
    const ps = o.folders && !o.files
      ? `Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }`
      : `Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Multiselect = $${o.multiple ? 'true' : 'false'}; if ($d.ShowDialog() -eq 'OK') { $d.FileNames -join [Environment]::NewLine }`;
    const r = command('powershell.exe', ['-NoProfile', '-STA', '-Command', ps]);
    return r.status === 0 ? r.stdout.split(/\r?\n/).filter(Boolean) : [];
  }
  return [];
}

function commandSave(o) {
  if (process.platform === 'darwin') {
    const parts = ['choose file name'];
    if (o.title) parts.push(`with prompt ${asText(o.title)}`);
    if (o.defaultPath) {
      parts.push(`default name ${asText(path.basename(o.defaultPath))}`);
      parts.push(`default location POSIX file ${asText(path.dirname(o.defaultPath))}`);
    }
    const out = osascript(`POSIX path of (${parts.join(' ')})`);
    return out ? [out] : [];
  }
  if (process.platform === 'linux') {
    const args = ['--file-selection', '--save', '--confirm-overwrite'];
    if (o.title) args.push(`--title=${o.title}`);
    if (o.defaultPath) args.push(`--filename=${o.defaultPath}`);
    const r = command('zenity', args);
    return r.status === 0 ? r.stdout.split('\n').filter(Boolean).slice(0, 1) : [];
  }
  if (process.platform === 'win32') {
    const ps = `Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.SaveFileDialog; if ($d.ShowDialog() -eq 'OK') { $d.FileName }`;
    const r = command('powershell.exe', ['-NoProfile', '-STA', '-Command', ps]);
    return r.status === 0 ? r.stdout.split(/\r?\n/).filter(Boolean).slice(0, 1) : [];
  }
  return [];
}

async function choose(kind, win, options) {
  const test = testPaths(kind);
  const o = openOptions(options);
  const target = dialogWindow(win);
  if (target) {
    try {
      return await target._dialog(kind, o);
    } catch (e) {
      if (test !== undefined) return test;
      process.stderr.write(`unbound-electron: ${e.message}; the system's command instead\n`);
    }
  } else if (test !== undefined) {
    return test;
  }
  return kind === 'save' ? commandSave(o) : commandOpen(o);
}

// ---- Message boxes ----

function messageBoxButtons(options) {
  const buttons = (options.buttons && options.buttons.length ? options.buttons : ['OK']).map(String);
  return buttons.slice(0, 3);
}

function messageBoxSync(options) {
  const buttons = messageBoxButtons(options);
  if (process.env.UNBOUND_ELECTRON_TEST_MESSAGEBOX !== undefined) {
    return { response: Number(process.env.UNBOUND_ELECTRON_TEST_MESSAGEBOX) || 0, checkboxChecked: !!options.checkboxChecked };
  }
  const message = String(options.message || '');
  const detail = String(options.detail || '');
  const cancelId = Number.isInteger(options.cancelId) ? options.cancelId : buttons.findIndex((b) => /^(cancel|no)$/i.test(b));
  const defaultId = Number.isInteger(options.defaultId) ? options.defaultId : 0;
  if (process.platform === 'darwin') {
    const kind = options.type === 'error' ? 'critical' : options.type === 'warning' ? 'warning' : 'informational';
    const parts = [`display alert ${asText(message || options.title || '')}`];
    if (detail) parts.push(`message ${asText(detail)}`);
    parts.push(`as ${kind}`);
    parts.push(`buttons {${buttons.map(asText).join(', ')}}`);
    if (defaultId >= 0 && defaultId < buttons.length) parts.push(`default button ${asText(buttons[defaultId])}`);
    if (cancelId >= 0 && cancelId < buttons.length) parts.push(`cancel button ${asText(buttons[cancelId])}`);
    const out = osascript(`button returned of (${parts.join(' ')})`);
    if (out === null) return { response: cancelId >= 0 ? cancelId : 0, checkboxChecked: !!options.checkboxChecked };
    const i = buttons.indexOf(out);
    return { response: i >= 0 ? i : 0, checkboxChecked: !!options.checkboxChecked };
  }
  if (process.platform === 'linux') {
    const args = ['--question', `--text=${message}${detail ? `\n\n${detail}` : ''}`, `--ok-label=${buttons[0]}`];
    if (buttons[1]) args.push(`--cancel-label=${buttons[1]}`);
    if (buttons[2]) args.push(`--extra-button=${buttons[2]}`);
    const r = command('zenity', args);
    const extra = r.stdout && r.stdout.trim() === buttons[2] ? 2 : null;
    return { response: extra ?? (r.status === 0 ? 0 : buttons.length > 1 ? 1 : 0), checkboxChecked: !!options.checkboxChecked };
  }
  if (process.platform === 'win32') {
    const kind = buttons.length >= 3 ? 'YesNoCancel' : buttons.length === 2 ? 'OKCancel' : 'OK';
    const ps = `Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.MessageBox]::Show(${JSON.stringify(detail)}, ${JSON.stringify(message)}, '${kind}')`;
    const r = command('powershell.exe', ['-NoProfile', '-Command', ps]);
    const answer = (r.stdout || '').trim();
    const order = { OK: 0, Yes: 0, Cancel: buttons.length - 1, No: 1 };
    return { response: order[answer] ?? 0, checkboxChecked: !!options.checkboxChecked };
  }
  return { response: 0, checkboxChecked: !!options.checkboxChecked };
}

function messageBox(options) {
  // (The same command, not blocking this process: osascript in a child.)
  if (process.env.UNBOUND_ELECTRON_TEST_MESSAGEBOX !== undefined || process.platform !== 'darwin') {
    return Promise.resolve(messageBoxSync(options));
  }
  return new Promise((resolve) => {
    const child = spawn(process.execPath, ['-e', `process.stdout.write(JSON.stringify(require(${JSON.stringify(__filename)})._messageBoxSync(${JSON.stringify(options)})))`], {
      stdio: ['ignore', 'pipe', 'inherit'],
    });
    let out = '';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (t) => (out += t));
    child.on('exit', () => {
      try {
        resolve(JSON.parse(out));
      } catch {
        resolve({ response: 0, checkboxChecked: false });
      }
    });
  });
}

const dialog = {
  async showOpenDialog(a, b) {
    const [win, options] = split(a, b);
    const filePaths = await choose('open', win, options);
    return { canceled: filePaths.length === 0, filePaths, bookmarks: [] };
  },
  showOpenDialogSync(a, b) {
    const [, options] = split(a, b);
    const test = testPaths('open');
    const paths = test !== undefined ? test : commandOpen(openOptions(options));
    return paths.length ? paths : undefined;
  },
  async showSaveDialog(a, b) {
    const [win, options] = split(a, b);
    const [filePath] = await choose('save', win, options);
    return { canceled: !filePath, filePath: filePath || '', bookmark: undefined };
  },
  showSaveDialogSync(a, b) {
    const [, options] = split(a, b);
    const test = testPaths('save');
    const [filePath] = test !== undefined ? test : commandSave(openOptions(options));
    return filePath || undefined;
  },
  showMessageBox(a, b) {
    const [, options] = split(a, b);
    return messageBox(options);
  },
  showMessageBoxSync(a, b) {
    const [, options] = split(a, b);
    return messageBoxSync(options).response;
  },
  showErrorBox(title, content) {
    if (process.env.UNBOUND_ELECTRON_TEST_MESSAGEBOX !== undefined) {
      process.stderr.write(`[error box] ${title}: ${content}\n`);
      return;
    }
    messageBoxSync({ type: 'error', message: String(title), detail: String(content), buttons: ['OK'] });
  },
  showCertificateTrustDialog() {
    return Promise.resolve();
  },
};

module.exports = { dialog, _messageBoxSync: messageBoxSync };
