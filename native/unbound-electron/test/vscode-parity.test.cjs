'use strict';
// tools/vscode-parity.cjs: what it reads from each run (a shot's token colours and buttons, the menu bar's Open Recent),
// the probe extension it packs, the table it prints. The runs themselves need both editions built: run the script.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { readBmp, tokenHues, colourShare, submenuItems, table, installFailure, packProbe, firstSteps, secondSteps, run, SETTINGS } = require('../tools/vscode-parity.cjs');
const { findCommand } = require('../lib/system-command.cjs');

/** A BMP as FrogLight writes one (32 bits a pixel, bottom-up), each pixel `colour(x, y)`. */
function bmp(width, height, colour, { bits = 32, topDown = false } = {}) {
  const bytes = bits / 8;
  const stride = Math.ceil((width * bytes) / 4) * 4;
  const b = Buffer.alloc(54 + stride * height);
  b.write('BM', 0, 'latin1');
  b.writeUInt32LE(b.length, 2);
  b.writeUInt32LE(54, 10);
  b.writeUInt32LE(40, 14);
  b.writeInt32LE(width, 18);
  b.writeInt32LE(topDown ? -height : height, 22);
  b.writeUInt16LE(1, 26);
  b.writeUInt16LE(bits, 28);
  for (let y = 0; y < height; y++) {
    const row = topDown ? y : height - 1 - y;
    for (let x = 0; x < width; x++) {
      const [r, g, bl] = colour(x, y);
      const p = 54 + row * stride + x * bytes;
      b[p] = bl;
      b[p + 1] = g;
      b[p + 2] = r;
    }
  }
  return b;
}

const DARK = [31, 31, 31];
const TEXT = [204, 204, 204];

test('a shot read back: top and bottom where they are, 24 and 32 bits, bottom-up and top-down', () => {
  const colour = (x, y) => (y < 2 ? [255, 0, 0] : [0, 0, 255]);
  for (const options of [{}, { bits: 24 }, { topDown: true }]) {
    const p = readBmp(bmp(5, 4, colour, options));
    assert.deepEqual([p.width, p.height], [5, 4]);
    assert.deepEqual(p.at(4, 0), [255, 0, 0], JSON.stringify(options));
    assert.deepEqual(p.at(0, 3), [0, 0, 255], JSON.stringify(options));
  }
  assert.throws(() => readBmp(Buffer.from('PNG.....')), /not a BMP/);
});

test("token colours: text in one colour (all mtk1) has none, a highlighted file's several", () => {
  // Lines of text on the editor's background: grey only, then in VS Code's Dark Modern token colours.
  const lines = (palette) => (x, y) => (y % 10 < 6 && x % 4 < 3 ? palette[Math.floor(y / 10) % palette.length] : DARK);
  const plain = readBmp(bmp(200, 100, lines([TEXT])));
  assert.deepEqual(tokenHues(plain, [0, 0, 1, 1]), []);
  const tokens = [TEXT, [86, 156, 214], [206, 145, 120], [106, 153, 85], [220, 220, 170], [78, 201, 176]];
  const coloured = readBmp(bmp(200, 100, lines(tokens)));
  assert.ok(tokenHues(coloured, [0, 0, 1, 1]).length >= 3, JSON.stringify(tokenHues(coloured, [0, 0, 1, 1])));
  // (Only the region asked: the coloured lines are in the top half.)
  const top = readBmp(bmp(200, 100, (x, y) => (y < 50 ? lines(tokens)(x, y) : DARK)));
  assert.deepEqual(tokenHues(top, [0, 0.5, 1, 1]), []);
});

test("a colour's share of a region: the gallery's Install buttons in the Extensions view", () => {
  const blue = [0, 120, 212];
  const p = readBmp(bmp(100, 100, (x, y) => (x < 50 && y % 20 < 5 ? blue : DARK)));
  const share = colourShare(p, [0, 0, 0.5, 1], blue, 30);
  assert.ok(Math.abs(share - 0.25) <= 0.06, String(share)); // (a quarter of the left half, every second pixel read)
  assert.equal(colourShare(p, [0.5, 0, 1, 1], blue, 30), 0);
});

test("Open Recent from FrogLight's menu outline: its last print, each window's prefix dropped", () => {
  const outline = (recent) =>
    ['menu bar:', 'Code', '  About Code', 'File', '  New File\tcmd+n', '  Open Recent', ...recent.map((r) => `    ${r}`), '  Save\tcmd+s', 'Edit', '  Undo\tcmd+z'].join('\n');
  const older = outline(['More... (off)']);
  const newer = outline(['/tmp/x/folder', '~/hello.ts', '---', 'More...', 'Clear Recently Opened...']);
  assert.deepEqual(submenuItems(`${older}\nother output\n${newer}`, ['File', 'Open Recent']), ['/tmp/x/folder', '~/hello.ts', '---', 'More...', 'Clear Recently Opened...']);
  const prefixed = newer.split('\n').map((l) => `[window 1] ${l}`).join('\n');
  assert.deepEqual(submenuItems(prefixed, ['File', 'Open Recent'])[0], '/tmp/x/folder');
  assert.equal(submenuItems('no menu here', ['File', 'Open Recent']), null);
  assert.equal(submenuItems(newer, ['File', 'Open Something']), null);
});

test('the table: a row a check, a column an edition, what was seen beside ok or FAIL', () => {
  const text = table(
    [
      { check: 'terminal echo', web: { ok: true, detail: 'echo came back' }, desktop: { ok: false, detail: 'no output' } },
      { check: 'Save As', web: { ok: true } },
    ],
    ['web', 'desktop'],
  );
  assert.deepEqual(text.split('\n'), [
    'check          web                  desktop',
    '-------------  -------------------  ----------------',
    'terminal echo  ok (echo came back)  FAIL (no output)',
    'Save As        ok                   -',
  ]);
});

test("an install that did not activate: what the run's output says", () => {
  const eacces = 'NoPermissions (FileSystemError): Error: EACCES: fs.stat /tmp/x/\n    at async SimpleFileDialog.createItems (workbench.js:1:1)';
  assert.equal(installFailure(eacces), 'in-page dialog: EACCES on the folder above the VSIX');
  assert.equal(installFailure('at SimpleFileDialog.accept'), 'in-page dialog, not accepted');
  assert.equal(installFailure('dialog: open answered with /tmp/p.vsix'), 'dialog answered, not activated');
  assert.equal(installFailure(''), 'not activated');
});

test('the probe: a VSIX VS Code installs (manifest, package.json, its activation writing into the folder)', { skip: spawnSync('zip', ['-v']).status !== 0 && 'no zip' }, () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-test-'));
  try {
    const file = packProbe(path.join(dir, 'probe.vsix'));
    const listed = spawnSync('unzip', ['-Z1', file], { encoding: 'utf8' }).stdout.split('\n').filter(Boolean).sort();
    assert.deepEqual(listed, ['[Content_Types].xml', 'extension.vsixmanifest', 'extension/', 'extension/extension.js', 'extension/package.json']);
    const pkg = JSON.parse(spawnSync('unzip', ['-p', file, 'extension/package.json'], { encoding: 'utf8' }).stdout);
    assert.deepEqual([pkg.publisher, pkg.name, pkg.activationEvents, pkg.main], ['unbound-parity', 'parity-probe', ['*'], './extension.js']);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

/** A folder of fake commands put first in PATH for this test, each leaving `<name>-ran` in `dir` when it runs. */
function fakesFirstInPath(t, dir, names) {
  const fake = path.join(dir, 'fake-bin');
  fs.mkdirSync(fake, { recursive: true });
  for (const name of names) fs.writeFileSync(path.join(fake, name), `#!/bin/sh\n: > "${dir}/${name}-ran"\nexit 0\n`, { mode: 0o755 });
  const before = process.env.PATH;
  process.env.PATH = `${fake}${path.delimiter}${before}`;
  t.after(() => (process.env.PATH = before));
}

test("the probe packed by the system's zip, never by one earlier in PATH; with none, an error that says so", { skip: process.platform === 'win32' && 'POSIX fakes' }, (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-test-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fakesFirstInPath(t, dir, ['zip']);
  const file = path.join(dir, 'probe.vsix');
  if (findCommand('zip') === null) assert.throws(() => packProbe(file), /^Error: zip: not found in \/usr\/bin, /);
  else assert.equal(packProbe(file), file);
  assert.ok(!fs.existsSync(path.join(dir, 'zip-ran')), 'the zip of PATH ran');
});

test("a run stopped once its capture is written, what it left killed by the system's pkill, never by one in PATH", { skip: process.platform !== 'linux' && 'Linux pkill' }, async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-test-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const env = { ...process.env };
  fakesFirstInPath(t, dir, ['pkill']);
  const capture = path.join(dir, 'capture.bmp');
  const log = path.join(dir, 'run.log');
  const result = await run({ command: '/bin/sh', args: ['-c', `echo started; : > "${capture}"; sleep 30`], env, capture, limitSeconds: 30, log, unique: `parity-test-${process.pid}-matches-nothing` });
  assert.equal(result.why, 'captured');
  assert.match(fs.readFileSync(log, 'utf8'), /^started$/m);
  assert.ok(!fs.existsSync(path.join(dir, 'pkill-ran')), 'the pkill of PATH ran');
});

test("the steps: each check's shot, the terminal's output to the file named, the scratch history", () => {
  const shots = { ts: 'a', py: 'b', terminal: 'c', search: 'd', install: 'e', saveAs: 'f', recent: 'g' };
  const first = firstSteps(shots, '/scratch/terminal.txt');
  for (const s of ['a', 'b', 'c', 'd', 'e']) assert.equal(first[first.indexOf(s) - 1], '--shot', s);
  assert.ok(first.includes(' echo parity-terminal-ok | tee /scratch/terminal.txt'), 'a leading space: kept out of a history');
  assert.ok(first.includes('Extensions: Install from VSIX'));
  assert.ok(!first.includes('/scratch/probe.vsix'), 'a system dialog is answered: nothing typed');
  const web = firstSteps(shots, '/scratch/terminal.txt', '/scratch/probe.vsix');
  const typed = web.indexOf('/scratch/probe.vsix');
  assert.ok(typed > web.indexOf('Extensions: Install from VSIX'), 'typed into the dialog the command opened');
  assert.deepEqual(web.slice(typed - 3, typed + 1), ['--chord', 'cmd+a', '--type-text', '/scratch/probe.vsix'], 'the field emptied first');
  const accepted = web.indexOf('enter', typed);
  assert.equal(web[accepted - 1], '--key');
  assert.ok(accepted < web.indexOf('e'), 'accepted before the shot');
  const second = secondSteps(shots, 'parityweb');
  for (const s of ['f', 'g']) assert.equal(second[second.indexOf(s) - 1], '--shot', s);
  assert.ok(second.includes('cmd+shift+s') && second.includes('ctrl+r') && second.includes('parityweb'));
  assert.equal(SETTINGS('/scratch/h')['terminal.integrated.env.osx'].HISTFILE, '/scratch/h');
});
