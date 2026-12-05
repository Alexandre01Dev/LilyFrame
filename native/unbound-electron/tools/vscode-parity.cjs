#!/usr/bin/env node
'use strict';
// VsCompiled's web edition (LilyFrame: lilyframe/workbench.html in FrogLight) against its desktop edition (VS Code's
// desktop bundle on unbound-electron), one scenario run on each, one table printed:
//
//   node tools/vscode-parity.cjs [--only web|desktop] [--out <folder>] [--keep]
//
// The scenario, as a person would do it (FrogLight's scripted keys, nothing injected into either edition):
//   colours        hello.ts and hello.py opened (Quick Open): their text in more than one token colour (the editor's
//                  region of a shot: hues seen in enough pixels), not all `mtk1`;
//   terminal       a terminal created (Command Palette), `echo` typed into it, its output written to a file by the shell;
//   search         the Extensions view searched for "yaml": the gallery's results (their Install buttons in the view);
//   install        a VSIX packed here (no download, outside the folder as a downloaded one) installed with "Install
//                  from VSIX…": the extension activates and writes a file into the folder. The desktop's dialog is the
//                  system's, answered; the web edition's is VS Code's own (its simple file dialog, in the page), so its
//                  path is typed there and accepted with Enter, as a person would;
//   Save As        hello.ts saved as another file through the system's dialog, answered: that file, the same text;
//   Open Recent    File: Open Recent (⌃R, VS Code's Quick Pick on both) filtered by the folder's name: the folder or
//                  its files opened earlier, the match highlighted in a row (the desktop's File > Open Recent submenu,
//                  from FrogLight's FROGLIGHT_TRACE_MENU, said beside it).
// Two runs on each edition (a run's dialogs all get the same answer): the first for colours, terminal, search and
// install, the second for Save As and Open Recent (which then lists what the first opened).
//
// Two of the web edition's own limits show in the table as they are (VsCompiled's web edition, not this runtime): VS
// Code's browser build keeps file: folders out of its recent list ("Nothing opened recently": its workspacesService
// filters them), and its in-page open dialog lists each folder the typed path passes through, one of which a limited
// folder access refuses (EACCES): it then calls the path missing (a VSIX inside the opened folder too).
//
// Everything is scratch: the folder opened, each edition's data (the desktop's UNBOUND_VSCODE_DATA, the web's HOME and
// so its ~/.vscompiled), the shell's history; never ~/.vscompiled, ~/.vscode-oss nor the user's VS Code. The search
// reaches open-vsx.org (no download: an install from the gallery is not part of it). The shots are kept in --out.
//
// Environment: VSCOMPILED (VsCompiled's tree, ~/RiderProjects/VsCompiled), UNBOUND_VSCODE_ROOT (the desktop's bundled
// app root, vscode-desktop.sh's --min one), FROG_ENGINE; FrogLight and the JS bridge are this tree's.

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');
const { systemCommand, commandDirs } = require('../lib/system-command.cjs');

const HERE = path.join(__dirname, '..');
const NATIVE = path.join(HERE, '..');

// ---- What a run's output says (pure: test/vscode-parity.test.cjs) ----

/** A BMP's pixels as FrogLight captures it (24 or 32 bits a pixel, bottom-up or top-down): {width, height, at(x, y)}. */
function readBmp(buffer) {
  if (buffer.toString('latin1', 0, 2) !== 'BM') throw new Error('not a BMP');
  const offset = buffer.readUInt32LE(10);
  const width = buffer.readInt32LE(18);
  const rawHeight = buffer.readInt32LE(22);
  const height = Math.abs(rawHeight);
  const bytes = buffer.readUInt16LE(28) / 8;
  if (bytes !== 3 && bytes !== 4) throw new Error(`a BMP of ${bytes * 8} bits a pixel`);
  const stride = Math.ceil((width * bytes) / 4) * 4;
  const at = (x, y) => {
    const row = rawHeight > 0 ? height - 1 - y : y;
    const p = offset + row * stride + x * bytes;
    return [buffer[p + 2], buffer[p + 1], buffer[p]];
  };
  return { width, height, at };
}

/** Hue (0-360) and saturation (0-1) of an RGB colour; null hue for a grey. */
function hueOf([r, g, b]) {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const s = max === 0 ? 0 : (max - min) / max;
  if (max - min < 1) return { h: null, s, v: max };
  const d = max - min;
  let h;
  if (max === r) h = ((g - b) / d) % 6;
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s, v: max };
}

/**
 * The token colours in a region of a picture (fractions of its size: [x0, y0, x1, y1]): the hue buckets (30° each)
 * whose saturated, bright enough pixels make up at least `min` of the region's; text in one colour (all `mtk1`) shows
 * none. Every second pixel is read.
 */
function tokenHues(bmp, region, { min = 0.0004 } = {}) {
  const [x0, y0, x1, y1] = [region[0] * bmp.width, region[1] * bmp.height, region[2] * bmp.width, region[3] * bmp.height].map(Math.round);
  const buckets = new Array(12).fill(0);
  let seen = 0;
  for (let y = y0; y < y1; y += 2) {
    for (let x = x0; x < x1; x += 2) {
      seen++;
      const { h, s, v } = hueOf(bmp.at(x, y));
      if (h !== null && s >= 0.35 && v >= 90) buckets[Math.floor(h / 30) % 12]++;
    }
  }
  return buckets.map((n, i) => ({ hue: i * 30, share: n / seen })).filter((b) => b.share >= min);
}

/** The pixels of a region near a colour (each channel within `tolerance`), as a share of the region's. */
function colourShare(bmp, region, rgb, tolerance = 40) {
  const [x0, y0, x1, y1] = [region[0] * bmp.width, region[1] * bmp.height, region[2] * bmp.width, region[3] * bmp.height].map(Math.round);
  let near = 0;
  let seen = 0;
  for (let y = y0; y < y1; y += 2) {
    for (let x = x0; x < x1; x += 2) {
      seen++;
      const c = bmp.at(x, y);
      if (Math.abs(c[0] - rgb[0]) <= tolerance && Math.abs(c[1] - rgb[1]) <= tolerance && Math.abs(c[2] - rgb[2]) <= tolerance) near++;
    }
  }
  return seen ? near / seen : 0;
}

/**
 * The items of a submenu in FrogLight's menu outline (FROGLIGHT_TRACE_MENU: `menu bar:` then one item a line, two
 * spaces a level, a key after a tab, `(off)` when disabled), its last print; `path` its titles (`['File', 'Open Recent']`).
 */
function submenuItems(output, titles) {
  const prints = output.split(/^(?:\[window \d+\] )?menu bar:$/m);
  if (prints.length < 2) return null;
  const lines = prints[prints.length - 1]
    .split('\n')
    .map((l) => l.replace(/^\[window \d+\] /, ''))
    .filter((l) => l.trim() && /^ *\S/.test(l));
  let depth = -1;
  let start = 0;
  for (const title of titles) {
    const i = lines.findIndex((l, k) => k >= start && indentOf(l) === depth + 1 && l.trim().split('\t')[0].replace(/ \(off\)$/, '') === title);
    if (i < 0) return null;
    depth++;
    start = i + 1;
  }
  const items = [];
  for (let k = start; k < lines.length && indentOf(lines[k]) > depth; k++) {
    if (indentOf(lines[k]) === depth + 1) items.push(lines[k].trim().split('\t')[0]);
  }
  return items;
}

function indentOf(line) {
  return Math.floor((line.length - line.trimStart().length) / 2);
}

/** The table: one row a check, a column an edition (each cell `ok`/`FAIL`/`-` and what was seen). */
function table(rows, editions) {
  const cells = rows.map((r) => [r.check, ...editions.map((e) => cell(r[e]))]);
  const head = ['check', ...editions];
  const widths = head.map((h, i) => Math.max(h.length, ...cells.map((c) => c[i].length)));
  const line = (c) => c.map((v, i) => v.padEnd(widths[i])).join('  ').trimEnd();
  return [line(head), line(widths.map((w) => '-'.repeat(w))), ...cells.map(line)].join('\n');
}

/** Why the probe did not activate, as a run's output tells it. */
function installFailure(output) {
  if (/SimpleFileDialog/.test(output)) return /EACCES/.test(output) ? 'in-page dialog: EACCES on the folder above the VSIX' : 'in-page dialog, not accepted';
  return /answered/.test(output) ? 'dialog answered, not activated' : 'not activated';
}

function cell(result) {
  if (!result) return '-';
  return `${result.ok ? 'ok' : 'FAIL'}${result.detail ? ` (${result.detail})` : ''}`;
}

// ---- The scratch inputs ----

const HELLO_TS = `// A TypeScript file: keywords, strings, numbers, types and comments in their own colours.
interface Greeting {
  name: string;
  times: number;
}

export function greet({ name, times }: Greeting): string[] {
  const lines: string[] = [];
  for (let i = 0; i < times; i++) {
    lines.push(\`Hello, \${name}! (\${i + 1})\`);
  }
  return lines;
}

console.log(greet({ name: 'parity', times: 3 }).join('\\n'));
`;

const HELLO_PY = `# A Python file: keywords, strings, numbers, decorators and comments in their own colours.
from dataclasses import dataclass


@dataclass
class Greeting:
    name: str
    times: int = 3

    def lines(self) -> list[str]:
        return [f"Hello, {self.name}! ({i + 1})" for i in range(self.times)]


if __name__ == "__main__":
    print("\\n".join(Greeting("parity").lines()))
`;

const SETTINGS = (history) => ({
  // (The same theme on both: the checks read its colours. The web edition's default is a light one.)
  'workbench.colorTheme': 'Default Dark Modern',
  'update.mode': 'none',
  'telemetry.telemetryLevel': 'off',
  'extensions.autoCheckUpdates': false,
  'extensions.autoUpdate': false,
  'workbench.enableExperiments': false,
  'workbench.startupEditor': 'none',
  'workbench.secondarySideBar.defaultVisibility': 'hidden',
  'workbench.tips.enabled': false,
  'chat.disableAIFeatures': true,
  'security.workspace.trust.enabled': false,
  // (The system's shell, as found: a profile of another program is a question the web edition asks first. The scratch
  // HOME holds an empty .zshrc, so the shell reads none of the user's and asks nothing.)
  'terminal.integrated.env.osx': { HISTFILE: history },
  'terminal.integrated.env.linux': { HISTFILE: history },
  'terminal.integrated.suggest.enabled': false,
  'terminal.integrated.shellIntegration.enabled': false,
});

/** The probe extension's files: activated on startup (and so right after its install), it writes a file in the folder. */
const PROBE = {
  'extension/package.json': JSON.stringify(
    {
      name: 'parity-probe',
      displayName: 'Parity probe',
      publisher: 'unbound-parity',
      version: '0.0.1',
      engines: { vscode: '^1.80.0' },
      activationEvents: ['*'],
      main: './extension.js',
    },
    null,
    2,
  ),
  'extension/extension.js':
    "const vscode = require('vscode');\n" +
    'exports.activate = async () => {\n' +
    '  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];\n' +
    "  if (folder) await vscode.workspace.fs.writeFile(vscode.Uri.joinPath(folder.uri, 'parity-activated.txt'), new TextEncoder().encode('activated\\n'));\n" +
    '};\n',
  'extension.vsixmanifest': `<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="parity-probe" Version="0.0.1" Publisher="unbound-parity" />
    <DisplayName>Parity probe</DisplayName>
    <Description xml:space="preserve">Writes a file into the folder when it activates.</Description>
    <Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="^1.80.0" /></Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code" /></Installation>
  <Dependencies />
  <Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" /></Assets>
</PackageManifest>
`,
  '[Content_Types].xml':
    '<?xml version="1.0" encoding="utf-8"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">' +
    '<Default Extension=".json" ContentType="application/json" /><Default Extension=".js" ContentType="application/javascript" />' +
    '<Default Extension=".vsixmanifest" ContentType="text/xml" /></Types>\n',
};

/** The probe packed as a VSIX (a zip: the system's `zip`) at `file`. */
function packProbe(file) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-probe-'));
  try {
    for (const [name, text] of Object.entries(PROBE)) {
      fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
      fs.writeFileSync(path.join(dir, name), text);
    }
    fs.rmSync(file, { force: true });
    const zip = systemCommand('zip');
    if (!zip) throw new Error(`zip: not found in ${commandDirs().join(', ')}`);
    const r = spawnSync(zip, ['-q', '-r', '-X', file, '.'], { cwd: dir, encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`zip: ${r.stderr || r.error}`);
    return file;
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

// ---- The runs ----

const STARTUP_MS = Number(process.env.PARITY_STARTUP_MS || 16000);

function quickOpen(file, settle) {
  return ['--chord', 'cmd+p', '--wait', '1200', '--type-text', file, '--wait', '1200', '--key', 'enter', '--wait', String(settle)];
}

function palette(command, settle) {
  return ['--chord', 'cmd+shift+p', '--wait', '1200', '--type-text', command, '--wait', '1500', '--key', 'enter', '--wait', String(settle)];
}

/**
 * The first run's steps: colours, terminal, search, install, each with its shot. `typedVsix`: the VSIX's path, typed
 * into an open dialog drawn in the page (the web edition's), which no system dialog answer reaches.
 */
function firstSteps(shots, termFile, typedVsix) {
  return [
    '--wait', String(STARTUP_MS),
    ...quickOpen('hello.ts', 4000), '--shot', shots.ts,
    ...quickOpen('hello.py', 5000), '--shot', shots.py,
    ...palette('Terminal: Create New Terminal', 4000),
    '--type-text', ` echo parity-terminal-ok | tee ${termFile}`, '--wait', '400', '--key', 'enter', '--wait', '2500', '--shot', shots.terminal,
    '--chord', 'cmd+shift+x', '--wait', '2500', '--type-text', 'yaml', '--wait', '8000', '--shot', shots.search,
    ...palette('Extensions: Install from VSIX', 3000),
    ...(typedVsix ? ['--chord', 'cmd+a', '--type-text', typedVsix, '--wait', '1500', '--key', 'enter'] : []),
    '--wait', '7000', '--shot', shots.install,
  ];
}

/** The second run's steps: Save As (its dialog answered), then Open Recent filtered by the folder's name. */
function secondSteps(shots, folderName) {
  return [
    '--wait', String(STARTUP_MS),
    ...quickOpen('hello.ts', 3000), '--chord', 'cmd+shift+s', '--wait', '5000', '--shot', shots.saveAs,
    '--chord', 'ctrl+r', '--wait', '2000', '--type-text', folderName, '--wait', '2000', '--shot', shots.recent, '--wait', '500',
  ];
}

function loadAverage() {
  return os.loadavg().map((l) => l.toFixed(1)).join(' ');
}

/** One run: `command` started in its own process group, stopped once its capture is written (or at its limit). */
function run({ command, args, env, capture, limitSeconds, log, unique }) {
  return new Promise((resolve) => {
    const started = Date.now();
    const child = spawn(command, args, { env, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    let output = '';
    child.stdout.on('data', (d) => (output += d));
    child.stderr.on('data', (d) => (output += d));
    let done = false;
    const stop = (why) => {
      if (done) return;
      done = true;
      clearInterval(poll);
      try {
        process.kill(-child.pid, 'SIGTERM');
      } catch {}
      setTimeout(() => {
        try {
          process.kill(-child.pid, 'SIGKILL');
        } catch {}
        // (What left the group, a utility process of the desktop's: its command line names this run's scratch folder.)
        const pkill = systemCommand('pkill');
        if (pkill) spawnSync(pkill, ['-KILL', '-f', unique]);
        fs.writeFileSync(log, output);
        resolve({ output, why, seconds: (Date.now() - started) / 1000 });
      }, 1500);
    };
    const poll = setInterval(() => {
      if (fs.existsSync(capture)) setTimeout(() => stop('captured'), 1000);
      else if (Date.now() - started > (limitSeconds + 20) * 1000) stop('timed out');
    }, 500);
    child.on('exit', () => setTimeout(() => stop('exited'), 1500));
  });
}

/** How each edition is started: its command, arguments and environment for a run with these FrogLight steps. */
function editions(opts) {
  const froglight = path.join(NATIVE, 'froglight', 'target', 'release', process.platform === 'win32' ? 'froglight.exe' : 'froglight');
  const { bridgePath, enginePath } = require('../lib/froglight.cjs');
  const bridge = bridgePath();
  const engine = process.env.FROG_ENGINE || enginePath();
  const vsc = opts.vsc;
  const base = (home) => ({ ...process.env, HOME: home, FROG_JSBRIDGE: bridge, ...(engine ? { FROG_ENGINE: engine } : {}), LFJS_MEMORY_MB: '0', LFJS_BUDGET_MS: '0', FROGLIGHT_TRACE_MENU: '1' });
  return {
    web: {
      inPageOpenDialog: true,
      prepare(dir) {
        const data = path.join(dir, 'home', '.vscompiled');
        fs.mkdirSync(path.join(data, 'data', 'User'), { recursive: true });
        fs.writeFileSync(path.join(dir, 'home', '.zshrc'), '');
        return path.join(data, 'data', 'User', 'settings.json');
      },
      start(dir, folder, steps, answer, end) {
        const site = path.join(vsc, 'lilyframe');
        const home = path.join(dir, 'home');
        const data = path.join(home, '.vscompiled');
        const code = [site, ...['extensions', 'node_modules'].filter((s) => fs.existsSync(path.join(site, s))).map((s) => path.join(site, s))].join(';');
        const plugin = ['dylib', 'so'].map((x) => path.join(site, 'plugins', 'vscode-exthost', 'target', 'release', `libvscompiled_exthost.${x}`)).find((f) => fs.existsSync(f));
        // (lilyframe/launch.sh's arguments, its network included; the folder access limited, the page not resident.)
        const net = 'https://open-vsx.org,https://openvsx.eclipsecontent.org,https://raw.githubusercontent.com,https://*.githubusercontent.com,maxResponseBytes=536870912';
        return {
          command: froglight,
          args: [
            '--site', site, '--page', `workbench.html?folder=file://${folder}`, '--size', '1300x820', '--app',
            '--pinch-zoom', 'off', '--wheel-zoom', 'off', '--grant', `fs-read=${code},fs=${folder};${data},pty,clipboard-read,clipboard-write`,
            '--folder-access', 'limited', ...(plugin ? ['--plugin', `vscode_exthost=${plugin}`] : []), '--net', net,
            ...steps, ...end,
          ],
          env: { ...base(home), LILYFRAME_DIALOG_ANSWER: answer },
        };
      },
    },
    desktop: {
      prepare(dir) {
        const user = path.join(dir, 'data', 'user-data', 'User');
        fs.mkdirSync(user, { recursive: true });
        fs.mkdirSync(path.join(dir, 'home'), { recursive: true });
        fs.writeFileSync(path.join(dir, 'home', '.zshrc'), '');
        return path.join(user, 'settings.json');
      },
      start(dir, folder, steps, answer, end) {
        return {
          command: 'bash',
          args: [path.join(HERE, 'tools', 'vscode-desktop.sh'), 'run', '--disable-telemetry', folder],
          env: {
            ...base(path.join(dir, 'home')),
            UNBOUND_VSCODE_ROOT: opts.desktopRoot,
            UNBOUND_VSCODE_DATA: path.join(dir, 'data'),
            UNBOUND_ELECTRON_FROGLIGHT_ARGS: JSON.stringify(['--size', '1300x820', ...steps, ...end]),
            UNBOUND_ELECTRON_TEST_DIALOG: answer,
          },
        };
      },
    },
  };
}

// The regions of a 1300x820 window's picture (fractions, so at any scale): the editor's text, the sidebar's view.
const EDITOR = [0.27, 0.07, 0.9, 0.55];
const SIDEBAR = [0.035, 0.08, 0.245, 0.95];
const INSTALL_BLUE = [0, 120, 212]; // (the Install buttons: Dark Modern's button.background)
const QUICK_PICK = [0.25, 0.04, 0.75, 0.5];
const MATCH_BLUE = [42, 170, 255]; // (a Quick Pick row's matched letters: Dark Modern's list.highlightForeground)

async function parity(opts) {
  const out = opts.out;
  fs.mkdirSync(out, { recursive: true });
  const all = editions(opts);
  const names = opts.only ? [opts.only] : ['web', 'desktop'];
  const rows = ['colours .ts', 'colours .py', 'terminal echo', 'extensions search', 'install (VSIX)', 'Save As', 'Open Recent'].map((check) => ({ check }));
  const row = (check) => rows.find((r) => r.check === check);
  const loads = [];
  for (const name of names) {
    const edition = all[name];
    // (A short name: VS Code's IPC socket in the desktop's user data folder must stay within 103 bytes.)
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), `vp-${name}-`));
    const folderName = `parity${name}`;
    const folder = path.join(dir, folderName);
    fs.mkdirSync(folder);
    fs.writeFileSync(path.join(folder, 'hello.ts'), HELLO_TS);
    fs.writeFileSync(path.join(folder, 'hello.py'), HELLO_PY);
    fs.writeFileSync(edition.prepare(dir), JSON.stringify(SETTINGS(path.join(dir, 'history')), null, 2));
    const vsix = packProbe(path.join(dir, 'parity-probe.vsix'));
    const shot = (s) => path.join(out, `${name}-${s}.bmp`);
    const shots = { ts: shot('ts'), py: shot('py'), terminal: shot('terminal'), search: shot('search'), install: shot('install'), saveAs: shot('save-as'), recent: shot('recent') };
    for (const f of [...Object.values(shots), shot('end-1'), shot('end-2')]) fs.rmSync(f, { force: true });
    const termFile = path.join(dir, 'terminal.txt');
    const savedAs = path.join(folder, 'saved-as.ts');
    const limit = Math.round(STARTUP_MS / 1000) + 90;

    loads.push(`${name}: ${loadAverage()}`);
    const first = edition.start(dir, folder, firstSteps(shots, termFile, edition.inPageOpenDialog ? vsix : null), vsix, ['--capture', shot('end-1'), '--exit-after', String(limit)]);
    const a = await run({ ...first, capture: shot('end-1'), limitSeconds: limit, log: path.join(out, `${name}-1.log`), unique: dir });
    const second = edition.start(dir, folder, secondSteps(shots, folderName), savedAs, ['--capture', shot('end-2'), '--exit-after', String(limit)]);
    const b = await run({ ...second, capture: shot('end-2'), limitSeconds: limit, log: path.join(out, `${name}-2.log`), unique: dir });

    const picture = (file) => (fs.existsSync(file) ? readBmp(fs.readFileSync(file)) : null);
    for (const [check, file] of [['colours .ts', shots.ts], ['colours .py', shots.py]]) {
      const bmp = picture(file);
      const hues = bmp ? tokenHues(bmp, EDITOR) : [];
      row(check)[name] = { ok: hues.length >= 3, detail: bmp ? `${hues.length} token hues` : 'no shot' };
    }
    const echoed = fs.existsSync(termFile) ? fs.readFileSync(termFile, 'utf8').trim() : '';
    row('terminal echo')[name] = { ok: echoed === 'parity-terminal-ok', detail: echoed ? 'echo came back' : 'no output' };
    const search = picture(shots.search);
    const blue = search ? colourShare(search, SIDEBAR, INSTALL_BLUE, 30) : 0;
    row('extensions search')[name] = { ok: blue >= 0.01, detail: search ? `Install buttons ${(blue * 100).toFixed(1)}% of the view` : 'no shot' };
    const activated = fs.existsSync(path.join(folder, 'parity-activated.txt'));
    row('install (VSIX)')[name] = { ok: activated, detail: activated ? 'installed, activated' : installFailure(a.output) };
    // (Saved as from the editor in front: hello.ts as asked, else hello.py restored from the first run.)
    const text = fs.existsSync(savedAs) ? fs.readFileSync(savedAs, 'utf8') : null;
    const source = text === HELLO_TS ? 'hello.ts' : text === HELLO_PY ? 'hello.py' : null;
    row('Save As')[name] = { ok: !!source, detail: source ? `${source}'s text` : text === null ? 'no file' : 'other text' };
    const pick = picture(shots.recent);
    const matched = pick ? colourShare(pick, QUICK_PICK, MATCH_BLUE, 30) : 0;
    const submenu = submenuItems(b.output, ['File', 'Open Recent']);
    const inMenu = submenu ? `; menu: ${(submenu || []).some((i) => i.includes(folderName)) ? 'folder listed' : 'folder not listed'}` : '';
    row('Open Recent')[name] = { ok: matched >= 0.0005, detail: pick ? `${matched >= 0.0005 ? 'match' : 'no match'} in the Quick Pick${inMenu}` : 'no shot' };

    for (const f of Object.values(shots).concat([shot('end-1'), shot('end-2')])) {
      if (fs.existsSync(f) && process.platform === 'darwin') {
        spawnSync('/usr/bin/sips', ['-s', 'format', 'png', '-Z', '1300', f, '--out', f.replace(/\.bmp$/, '.png')]);
        fs.rmSync(f);
      }
    }
    console.error(`${name}: runs ${a.why} in ${a.seconds.toFixed(0)} s and ${b.why} in ${b.seconds.toFixed(0)} s; data in ${dir}`);
    if (!opts.keep) fs.rmSync(dir, { recursive: true, force: true });
  }
  loads.push(`end: ${loadAverage()}`);
  console.log(table(rows, names));
  console.log(`\nload average (1, 5, 15 min) at each start: ${loads.join('; ')}`);
  console.log(`shots and logs: ${out}`);
  return rows;
}

module.exports = { readBmp, hueOf, tokenHues, colourShare, submenuItems, table, installFailure, packProbe, firstSteps, secondSteps, editions, run, SETTINGS, PROBE, HELLO_TS, HELLO_PY };

if (require.main === module) {
  const argv = process.argv.slice(2);
  const opt = (name) => {
    const i = argv.indexOf(name);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const cache = process.platform === 'darwin' ? path.join(os.homedir(), 'Library', 'Caches') : process.env.XDG_CACHE_HOME || path.join(os.homedir(), '.cache');
  const opts = {
    only: opt('--only'),
    out: path.resolve(opt('--out') || path.join(os.tmpdir(), 'vscode-parity')),
    keep: argv.includes('--keep'),
    vsc: process.env.VSCOMPILED || path.join(os.homedir(), 'RiderProjects', 'VsCompiled'),
    desktopRoot: process.env.UNBOUND_VSCODE_ROOT || path.join(cache, 'unbound-electron', 'vscode-desktop-min'),
  };
  if (opts.only && !['web', 'desktop'].includes(opts.only)) {
    console.error('usage: node tools/vscode-parity.cjs [--only web|desktop] [--out <folder>] [--keep]');
    process.exit(2);
  }
  parity(opts).then(
    (rows) => process.exit(rows.every((r) => Object.keys(r).filter((k) => k !== 'check').every((k) => r[k].ok)) ? 0 : 1),
    (e) => {
      console.error(e.stack || String(e));
      process.exit(1);
    },
  );
}
