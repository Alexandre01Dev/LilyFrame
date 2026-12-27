// The LilyFrame packages: their guides (packages/<name>/README.md), which run as they are written, and their tests.
// The files of a guide are taken out of the page, built and started. A native example prints what the guide says it
// prints; a page is opened in a browser of its own and its picture is read back.
//
//   BROWSER=<program> node scripts/check-packages.mjs <frog> <work folder> [<guide or test>...]
//
// A guide is named by its package, a test by its folder: lilyframe.willow, lilyframe.willow/tests/maths. All of them
// when none is named. The packages are read where they are and nothing is written there.
// BROWSER: a browser that takes Chromium's options; without it the pages are built and not opened. CARGO_TARGET_DIR: where
// the native libraries are built. One line per check; exit 0 when all are good.
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const [frog, workFolder, ...asked] = process.argv.slice(2);
if (!frog || !workFolder) {
  console.error('BROWSER=<program> node scripts/check-packages.mjs <frog> <work folder> [<guide or test>...]');
  process.exit(2);
}
const packages = path.resolve(import.meta.dirname, '../packages'), work = path.resolve(workFolder);
let failed = 0, skippedPages = 0;

function check(name, good, seen = '') {
  if (!good) failed++;
  console.log(good ? `ok   ${name}` : `FAIL ${name}: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`);
}

/** The files of a guide, by the name after the language of each block, and what its example prints. */
function filesOf(guide) {
  const files = {};
  for (const [, language, name, text] of guide.matchAll(/^```(\w+) ?(\S*)\n([^]*?)^```$/gm)) {
    if (name) files[name] = text;
    else if (language === 'text') files.said = text;
  }
  return files;
}

function run(folder, program, ...args) {
  try {
    return execFileSync(program, args, { cwd: folder, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  } catch (error) {
    throw Error(`${path.basename(program)} ${args.join(' ')}: ${(error.stdout ?? '') + (error.stderr ?? error.message)}`.slice(0, 1500));
  }
}

/** Is `text` what the guide shows? `...` there stands for anything on the same line. */
function matches(shown, text) {
  const parts = shown.trim().split('...').map(part => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  return new RegExp(`^${parts.join('.*')}$`).test(text.trim());
}

/** Opens `folder/page` in a browser of its own and gives `use` a function that runs a script there. */
async function open(folder, page, use) {
  const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' };
  const server = http.createServer((request, answer) => {
    const file = path.join(folder, path.basename(decodeURIComponent(request.url)));
    answer.statusCode = fs.existsSync(file) && fs.statSync(file).isFile() ? 200 : 404;
    answer.setHeader('content-type', types[path.extname(file)] ?? 'application/octet-stream');
    answer.end(answer.statusCode === 200 ? fs.readFileSync(file) : '');
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'packages-'));
  const options = ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--enable-gpu',
    '--ignore-gpu-blocklist', '--window-size=1000,800', 'about:blank'];
  const browser = spawn(process.env.BROWSER, options, { stdio: 'ignore', env: { ...process.env, HOME: os.userInfo().homedir } });
  const wait = time => new Promise(done => setTimeout(done, time));
  try {
    let port;
    for (let i = 0; i < 150 && !port; i++) {
      await wait(100);
      const file = path.join(profile, 'DevToolsActivePort');
      if (fs.existsSync(file)) port = fs.readFileSync(file, 'utf8').split('\n')[0];
    }
    // (The port answers a little before the first tab is there.)
    let tab;
    for (let i = 0; i < 50 && !tab; i++) {
      tab = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(each => each.type === 'page');
      if (!tab) await wait(100);
    }
    const line = new WebSocket(tab.webSocketDebuggerUrl), waiting = new Map(), errors = [];
    await new Promise(done => line.addEventListener('open', done));
    line.addEventListener('message', event => {
      const said = JSON.parse(event.data);
      if (said.id) waiting.get(said.id)?.(said);
      if (said.method === 'Runtime.exceptionThrown') errors.push(said.params.exceptionDetails.exception?.description ?? said.params.exceptionDetails.text);
      if (said.method === 'Runtime.consoleAPICalled' && said.params.type === 'error') errors.push(said.params.args.map(each => each.value ?? each.description).join(' '));
    });
    let count = 0;
    const ask = (method, params = {}) => new Promise((done, fail) => {
      const id = ++count;
      waiting.set(id, done);
      setTimeout(() => fail(Error(`the page does not answer (${method})`)), 20000).unref();
      line.send(JSON.stringify({ id, method, params }));
    });
    await ask('Runtime.enable');
    await ask('Page.enable');
    await ask('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/${page}` });
    await wait(2500);
    await use(async script => {
      const said = await ask('Runtime.evaluate', { expression: `(async () => { ${reader} ${script} })()`, awaitPromise: true, returnByValue: true });
      if (said.result.exceptionDetails) throw Error(said.result.exceptionDetails.exception?.description ?? 'the script stopped');
      return said.result.result.value;
    }, async (kind, x, y, more = {}) => ask('Input.dispatchMouseEvent', { type: kind, x, y, button: 'left', clickCount: 1, ...more }), wait, ask);
    check('the page says no error', errors.length === 0, errors.join('\n').slice(0, 800));
    line.close();
  } finally {
    browser.kill();
    server.close();
    await wait(800);
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

/** For the scripts of a page: `at(x, y)` is a point of its canvas, 0 to 1 from the top left, as four numbers. */
const reader = `
  const at = (x, y) => {
    const canvas = document.querySelector('canvas'), copy = new OffscreenCanvas(canvas.width, canvas.height).getContext('2d');
    copy.drawImage(canvas, 0, 0);
    return [...copy.getImageData(Math.floor(x * (canvas.width - 1)), Math.floor(y * (canvas.height - 1)), 1, 1).data];
  };`;

const pages = {
  async 'lilyframe.graphic'(read, mouse, wait, ask) {
    const [middle, corner] = await read('return [at(0.5, 0.5), at(0.01, 0.01)];');
    check('a green light in the middle', middle[1] > 90 && middle[1] > middle[0] && middle[1] > middle[2], middle);
    check('and the dark around it', [16, 24, 32].every((each, i) => Math.abs(corner[i] - each) <= 2), corner);
    // Two points on the slope of the light, a quarter turn apart: it cannot give both the same color twice.
    const before = await read('return [...at(0.5, 0.2), ...at(0.2, 0.5)];');
    await wait(1200);
    const after = await read('return [...at(0.5, 0.2), ...at(0.2, 0.5)];');
    check('it moves', before.some((each, i) => each !== after[i]), before);
    await ask('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    await ask('Page.reload');
    await wait(2500);
    const still = await read('return [...at(0.5, 0.5), ...at(0.5, 0.2), ...at(0.2, 0.5)];');
    await wait(1200);
    const later = await read('return [...at(0.5, 0.5), ...at(0.5, 0.2), ...at(0.2, 0.5)];');
    check('for who asks for less motion, one picture that stays', still[1] > 90 && still.every((each, i) => each === later[i]), [still, later]);
  },
  async 'lilyframe.willow'(read, mouse, wait, ask) {
    const canvas = await read(`
      const canvas = document.querySelector('canvas');
      canvas.style.cssText = 'display: block; width: 800px; height: 500px';
      await new Promise(done => setTimeout(done, 600));
      const place = canvas.getBoundingClientRect();
      return [place.left, place.top];`);
    const middle = await read('return at(0.5, 0.47);');
    check('an orange box in the middle', middle[0] > middle[1] * 1.3 && middle[1] > middle[2], middle);
    // The sun stands on the right, in front: the shadow falls behind the box, on the left.
    const [lit, dark] = await read('return [at(0.72, 0.72), Array.from({ length: 40 }, (_, i) => at(0.2 + i * 0.005, 0.45)).sort((a, b) => a[1] - b[1])[0]];');
    check('its shadow on the floor', lit[1] > 120 && dark[1] < lit[1] * 0.75, [lit, dark]);
    const [x, y] = [canvas[0] + 400, canvas[1] + 235];
    await mouse('mousePressed', x, y);
    await mouse('mouseReleased', x, y);
    await wait(400);
    const green = await read('return at(0.5, 0.47);');
    check('a click makes it green', green[1] > green[0], green);
    const picture = `const all = []; for (let i = 1; i < 20; i++) for (let j = 1; j < 20; j++) all.push(...at(i / 20, j / 20)); return all;`;
    await mouse('mouseMoved', canvas[0] + 60, canvas[1] + 450);
    const before = await read(picture);
    await mouse('mousePressed', canvas[0] + 60, canvas[1] + 450);
    await mouse('mouseMoved', canvas[0] + 260, canvas[1] + 380, { buttons: 1 });
    await mouse('mouseReleased', canvas[0] + 260, canvas[1] + 380);
    await wait(300);
    const after = await read(picture);
    const changed = (one, two) => one.filter((each, i) => Math.abs(each - two[i]) > 8).length;
    check('a drag turns the camera', changed(before, after) > 60, changed(before, after));
    // For who asks for less motion the box does not turn by itself: what changes then is the camera alone.
    await ask('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    await ask('Page.reload');
    await wait(2500);
    await read(`document.querySelector('canvas').style.cssText = 'display: block; width: 800px; height: 500px'; await new Promise(done => setTimeout(done, 600));`);
    const still = await read(picture);
    await wait(1000);
    check('for who asks for less motion the box stays', still.some(each => each > 0) && changed(still, await read(picture)) === 0);
    const finger = (type, ...points) => ask('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y]) => ({ x: canvas[0] + x, y: canvas[1] + y })) });
    await finger('touchStart', [60, 450]);
    for (let i = 1; i <= 5; i++) await finger('touchMove', [60 + i * 40, 450]);
    await finger('touchEnd');
    await wait(300);
    const touched = await read(picture);
    // The mouse goes the same way back: the picture is the one before the finger, so the finger turned it as much.
    await mouse('mouseMoved', canvas[0] + 260, canvas[1] + 450);
    await mouse('mousePressed', canvas[0] + 260, canvas[1] + 450);
    await mouse('mouseMoved', canvas[0] + 60, canvas[1] + 450, { buttons: 1 });
    await mouse('mouseReleased', canvas[0] + 60, canvas[1] + 450);
    await wait(300);
    const back = await read(picture);
    check('a finger turns it as the mouse does', changed(still, touched) > 15 && changed(still, back) === 0, [changed(still, touched), changed(still, back)]);
    await read(`document.querySelector('canvas').focus();`);
    const press = async (key, code) => {
      for (let i = 0; i < 8; i++) for (const type of ['keyDown', 'keyUp']) await ask('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: code });
      await wait(300);
      return read(picture);
    };
    const [left, right] = [await press('ArrowLeft', 37), await press('ArrowRight', 39)];
    check('the arrows turn it, one way and back', changed(back, left) > 15 && changed(back, right) === 0, [changed(back, left), changed(back, right)]);
    const orange = all => all.filter((each, i) => i % 4 === 0 && each > all[i + 1] * 1.3).length;
    await mouse('mouseWheel', x, y, { deltaX: 0, deltaY: 400 });
    await wait(300);
    const far = await read(picture);
    check('the wheel moves away from the box', orange(far) > 0 && orange(far) < orange(right) * 0.8, [orange(right), orange(far)]);
  },
};

/** The tests that are a page: what each is started with, and what is asked of it. */
const tests = {
  // The context the canvases share is kept where read.js finds it: it takes it away and gives it back.
  'lilyframe.graphic/tests': {
    head: `<script>const get = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (kind, ...more) {
        const made = get.call(this, kind, ...more);
        if (kind === 'webgl2' && !this.isConnected) globalThis.sharedContext ??= made;
        return made;
      };</script>`,
    async use(read) {
      const said = await read(`return ${fs.readFileSync(path.join(packages, 'lilyframe.graphic/tests/read.js'), 'utf8').replace(/^\/\/.*$/gm, '').trim()};`);
      check(`canvases: ${said.split('\n').pop()}`, !said.includes('FAIL') && said.includes('31 of 31'), said);
    },
  },
  'lilyframe.willow/tests/maths': {
    async use(read) {
      const said = await read(`return document.getElementById('said').textContent;`);
      check('both ways to compute a matrix agree', said === '500 runs. place true product true inverse true answers true flat false reach true', said);
    },
  },
  'lilyframe.willow/tests/turning': {
    head: '<style>.scene { display: block; width: 800px; height: 500px }</style>',
    async use(read, mouse, wait) {
      const said = () => read(`return document.getElementById('said').textContent;`);
      const [x, y] = await read(`const place = document.querySelector('canvas').getBoundingClientRect(); return [place.left, place.top];`);
      check('nothing is under the pointer', await said() === 'not over, 0 clicks', await said());
      await mouse('mouseMoved', x + 400, y + 220);
      await wait(200);
      check('the pointer is over the box', await said() === 'over, 0 clicks', await said());
      await mouse('mousePressed', x + 400, y + 220);
      await mouse('mouseReleased', x + 400, y + 220);
      await wait(200);
      check('a click reaches it', await said() === 'over, 1 clicks', await said());
      await mouse('mouseMoved', x + 12, y + 12);
      await wait(200);
      check('the pointer has left it', await said() === 'not over, 1 clicks', await said());
      await mouse('mousePressed', x + 400, y + 470);
      await mouse('mouseMoved', x + 450, y + 470, { buttons: 1 });
      await mouse('mouseMoved', x + 520, y + 470, { buttons: 1 });
      await mouse('mouseReleased', x + 520, y + 470);
      await mouse('mouseMoved', x + 700, y + 470);
      await wait(200);
      const pulled = await read(`return document.getElementById('pulled').textContent;`);
      check('a drag of the floor tells how far, and ends with the button', pulled === '120', pulled);
    },
  },
};

/** The example of Willow, whose frog has its skin in a picture inside the model's file. */
tests['lilyframe.willow/examples/frog'] = {
  async use(read, mouse, wait) {
    await wait(1500);
    const [white, skin, gold] = await read(`
      const all = [];
      for (let i = 0; i < 100; i++) for (let j = 0; j < 60; j++) all.push(at(i / 100, (j + 10) / 100));
      const count = like => all.filter(like).length;
      return [count(([r, g, b]) => r > 225 && g > 225 && b > 225), count(([r, g, b]) => g > r * 1.15 && g > b * 1.6 && r < 150), count(([r, g, b]) => r > 150 && g > 100 && b < 90)];`);
    check('the frog has its green skin', white < 60 && skin > 300, [white, skin]);
    check('and its golden eyes', gold > 3, gold);
  },
};

/** Copies a test out of its package, its dependencies still found, and gives the folder. */
function copied(name) {
  const from = path.join(packages, name), folder = path.join(work, name);
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(folder, { recursive: true });
  for (const file of fs.readdirSync(from)) if (fs.statSync(path.join(from, file)).isFile()) fs.copyFileSync(path.join(from, file), path.join(folder, file));
  const manifest = fs.readFileSync(path.join(from, 'project.pad'), 'utf8');
  fs.writeFileSync(path.join(folder, 'project.pad'), manifest.replace(/path = "([^"]+)"/g, (_, to) => `path = "${path.relative(folder, path.resolve(from, to))}"`));
  return folder;
}

async function test(name) {
  const folder = copied(name);
  if (name === 'graphic.willow/tests') {
    for (const file of ['main.flet', 'glb.flet']) {
      const said = run(folder, frog, 'run', file).trim(), [, good, all] = /(\d+) of (\d+) checks passed$/.exec(said) ?? [];
      check(`${file}: ${said.split('\n').pop()}`, good !== undefined && good === all, said);
    }
    return;
  }
  const { head = '', use } = tests[name], startup = fs.existsSync(path.join(folder, 'main.fletx')) ? 'main.fletx' : 'main.flet';
  run(folder, frog, 'build', '--target', 'web', startup, '-o', 'site');
  const site = path.join(folder, 'site'), page = fs.readdirSync(site).find(file => file.endsWith('.html'));
  check('it builds', page !== undefined);
  const text = fs.readFileSync(path.join(site, page), 'utf8');
  if (!text.includes('</head>')) throw Error('the page has no head');
  fs.writeFileSync(path.join(site, page), text.replace('</head>', () => `${head}</head>`));
  for (const file of fs.readdirSync(folder)) if (file.endsWith('.glb')) fs.copyFileSync(path.join(folder, file), path.join(site, file));
  if (process.env.BROWSER) await open(site, page, use);
  else { skippedPages++; console.log('skip the page: BROWSER is not set'); }
  if (name === 'lilyframe.willow/examples/frog') {
    // As the guide says it, and compiled as a browser that reads .flet compiles it: no package, only the folder.
    const flet = path.join(folder, 'flet');
    for (const [from, to] of [['graphic.willow', 'graphic'], ['lilyframe.willow', 'lilyframe'], ['lilyframe.graphic', 'lilyframe']]) {
      fs.mkdirSync(path.join(flet, to), { recursive: true });
      for (const each of fs.readdirSync(path.join(packages, from))) if (/^(willow|graphic)(\.flet)?$/.test(each)) fs.cpSync(path.join(packages, from, each), path.join(flet, to, each), { recursive: true });
    }
    for (const file of ['page.flet', 'main.fletx', 'scene.moss', 'water.dew']) fs.copyFileSync(path.join(folder, file), path.join(flet, file));
    fs.writeFileSync(path.join(flet, 'project.pad'), 'include std;\n');
    run(flet, frog, 'build', '--bytecode', 'page.flet', '-o', 'page.fletbc');
    check('it compiles as a .flet page, with a copy of its packages', fs.existsSync(path.join(flet, 'page.fletbc')));
  }
}

const suites = ['lily.app', 'lily.router', 'lily.workspace'];
const all = [...suites, 'graphic.angle', 'lilyframe.webgl', 'lilyframe.graphic', 'lilyframe.willow', 'graphic.willow/tests', ...Object.keys(tests)];
for (const name of asked.length ? asked : all) {
  console.log(`== ${name}`);
  if (suites.includes(name)) {
    try {
      fs.mkdirSync(work, { recursive: true });
      const folder = fs.mkdtempSync(path.join(work, name + '-'));
      const source = path.join(packages, name);
      const files = fs.readdirSync(source).filter(file => file.endsWith('_test.flet')).sort();
      check('test files found', files.length > 0);
      // The tests import lily.<package> from the project root.
      const namespace = path.join(folder, 'lily');
      fs.mkdirSync(namespace);
      for (const entry of fs.readdirSync(source, { withFileTypes: true })) {
        if (entry.isDirectory() && entry.name === name.slice('lily.'.length)) {
          fs.cpSync(path.join(source, entry.name), path.join(namespace, entry.name), {
            recursive: true,
            filter: file => fs.lstatSync(file).isDirectory() || (fs.lstatSync(file).isFile() && /\.fletx?$/.test(file)),
          });
        } else if (entry.isFile() && (entry.name === 'project.pad' || /\.fletx?$/.test(entry.name))) {
          const root = entry.name === 'project.pad' || files.includes(entry.name) ? folder : namespace;
          fs.copyFileSync(path.join(source, entry.name), path.join(root, entry.name));
        }
      }
      for (const file of files) {
        try {
          const said = run(folder, frog, 'test', file);
          check(file, /\b[1-9]\d* (?:tests? )?passed\b/.test(said), said);
        } catch (error) {
          check(file, false, error.message);
        }
      }
    } catch (error) {
      check('package tests', false, error.message);
    }
    continue;
  }
  if (name.includes('/')) {
    try {
      await test(name);
    } catch (error) {
      check('it runs', false, error.message);
    }
    continue;
  }
  const files = filesOf(fs.readFileSync(path.join(packages, name, 'README.md'), 'utf8')), folder = path.join(work, name);
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(folder, { recursive: true });
  for (const [file, text] of Object.entries(files)) {
    if (file !== 'said') fs.writeFileSync(path.join(folder, file), text.replaceAll('../LilyFrame/packages', path.relative(folder, packages)));
  }
  const manifest = files['project.pad'] ?? '', startup = /startup\s*=\s*"([^"]+)"/.exec(manifest)?.[1] ?? 'main.flet';
  try {
    if (manifest.includes('native ')) {
      for (const [, library] of manifest.matchAll(/packages\/([\w.]+)"/g)) {
        const target = process.env.CARGO_TARGET_DIR ? [process.env.CARGO_TARGET_DIR] : [];
        run(folder, 'sh', path.join(packages, library, 'build-native.sh'), folder, ...target);
      }
      run(folder, frog, 'install', '--allow-capability', 'ffi');
      run(folder, frog, 'build', '--native', startup, '-o', 'example');
      const said = run(folder, path.join(folder, 'example'));
      check('it prints what the guide shows', matches(files.said, said), said);
      if (name === 'lilyframe.webgl') check('and a triangle', /^(\.*#+\.*\n){7,8}/m.test(said), said);
    } else {
      run(folder, frog, 'install');
      run(folder, frog, 'build', '--target', 'web', startup, '-o', 'site');
      const site = path.join(folder, 'site'), page = fs.readdirSync(site).find(file => file.endsWith('.html'));
      check('it builds', page !== undefined);
      if (process.env.BROWSER) await open(site, page, pages[name]);
      else { skippedPages++; console.log('skip the page: BROWSER is not set'); }
    }
  } catch (error) {
    check('it runs', false, error.message);
  }
}
const selected = asked.length ? asked : all;
const outside = suites.filter(pkg => !selected.includes(pkg));
console.log(`${selected.length} selected, ${failed} failed checks, ${skippedPages} skipped pages`);
if (outside.length) console.log('Outside selection: ' + outside.join(', '));
const missingPages = process.env.REQUIRE_PAGES === '1' && skippedPages > 0;
const incomplete = process.env.REQUIRE_PACKAGES === '1' && outside.length > 0;
process.exit(failed || missingPages || incomplete ? 1 : 0);
