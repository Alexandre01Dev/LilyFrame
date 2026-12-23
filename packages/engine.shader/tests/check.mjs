// The same DEW programs drawn by the engine and by a page's WebGL2, in three scenes (scene.flet), and the pictures
// compared pixel by pixel. Then the game of examples/shore, started with no window to see and stopped after 120 pictures.
// Then one sky written twice, in DEW and with the functions of a Slang file (slang/): the same picture, where the Slang
// compiler is installed (VULKAN_SDK or PATH).
//
//   node packages/engine.shader/tests/check.mjs <frog> <engine library> <work folder> [opengl,metal,vulkan]
//
// <engine library>: a FrogEngine built for this machine; it is copied, never changed. The packages are read where they
// are and nothing is written there. CARGO_TARGET_DIR: where the native libraries are built. Vulkan on a Mac needs
// MoltenVK, named by VK_ICD_FILENAMES. One line per check; exit 0 when all are good.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const [frog, library, workFolder, cards = 'opengl,metal'] = process.argv.slice(2);
if (!workFolder) {
  console.error('node check.mjs <frog> <engine library> <work folder> [opengl,metal,vulkan]');
  process.exit(2);
}
const here = import.meta.dirname, packages = path.resolve(here, '../..'), work = path.resolve(workFolder);
let failed = 0;

function check(name, good, seen) {
  if (!good) failed++;
  console.log(good ? `ok   ${name}${seen ? ` (${seen})` : ''}` : `FAIL ${name}: ${seen}`);
}

function run(program, args, env = {}, folder = work) {
  try {
    return execFileSync(program, args, { cwd: folder, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, ...env } });
  } catch (error) {
    throw Error(`${path.basename(program)} ${args.join(' ')}: ${(error.stdout ?? '') + (error.stderr ?? error.message)}`.slice(0, 2000));
  }
}

/** The colors of a picture file of the engine: red, green and blue of each pixel, the bottom row first. */
function colorsOf(file, side) {
  const data = fs.readFileSync(file), start = data.readUInt32LE(10), width = data.readInt32LE(18), height = data.readInt32LE(22);
  const bytes = data.readUInt16LE(28) / 8, row = Math.ceil(width * bytes / 4) * 4, out = Buffer.alloc(side * side * 3);
  if (width !== side || Math.abs(height) !== side) throw Error(`a picture of ${width} by ${height}`);
  for (let y = 0; y < side; y++) {
    const from = start + (height > 0 ? y : side - 1 - y) * row;
    for (let x = 0; x < side; x++) for (let part = 0; part < 3; part++) out[(y * side + x) * 3 + part] = data[from + x * bytes + 2 - part];
  }
  return out;
}

/** How many pixels are not the same, how many by more than one step of 255, and the largest step of any color. */
function difference(a, b) {
  let most = 0, pixels = 0, far = 0;
  for (let i = 0; i < a.length; i += 3) {
    const step = Math.max(Math.abs(a[i] - b[i]), Math.abs(a[i + 1] - b[i + 1]), Math.abs(a[i + 2] - b[i + 2]));
    if (step > 0) pixels++;
    if (step > 1) far++;
    if (step > most) most = step;
  }
  return { most, pixels, far };
}

/** Copies `files` of `from` and its manifest, whose packages are still found, and the engine's library. */
function copied(from, folder, files) {
  fs.mkdirSync(path.join(folder, 'native'), { recursive: true });
  for (const file of files) fs.copyFileSync(path.join(from, file), path.join(folder, file));
  const manifest = fs.readFileSync(path.join(from, 'project.pad'), 'utf8');
  fs.writeFileSync(path.join(folder, 'project.pad'), manifest.replace(/path = "([^"]+)"/g, (_, to) => `path = "${path.relative(folder, path.resolve(from, to))}"`));
  fs.copyFileSync(library, path.join(folder, 'native/libengine.dylib'), fs.constants.COPYFILE_FICLONE);
}

/** The game, its window hidden: 120 pictures of 256 points, then the last one is kept. */
function game(card) {
  const folder = path.join(work, 'shore'), kinds = { opengl: 0, vulkan: 1, metal: 2 };
  copied(path.join(packages, 'engine.shader/examples/shore'), folder, ['main.flet', 'shore.dew']);
  let text = fs.readFileSync(path.join(folder, 'main.flet'), 'utf8');
  const change = (from, to) => {
    if (text.split(from).length !== 2) throw Error(`the game has changed: '${from}'`);
    text = text.replace(from, () => to);
  };
  change('    fun engine_init(): Int32\n', `    fun engine_init(): Int32
    fun glfwInitHint(hint: Int32, value: Int32)
    fun engine_request_backend(kind: Int32)
    fun engine_debug_capture_framebuffer(path: String, width: Int32, height: Int32): Int32
    fun window_set_hidden_hint(hidden: Int32)\n`);
  change('    engine_set_threading_mode(1);\n', `    glfwInitHint(331778, 0);\n    engine_set_threading_mode(1);\n    engine_request_backend(${kinds[card]});\n`);
  change('    Int32 window = window_create(800, 800,', '    window_set_hidden_hint(1);\n    Int32 window = window_create(256, 256,');
  change('    while (window_should_close(window) == 0) {', '    for (picture in 0..120) {');
  change('        window_swap_buffers(window);', `        if (picture == 119 && engine_debug_capture_framebuffer("shore.bmp", 512, 512) == 0) {\n            print("drawn");\n        }\n        window_swap_buffers(window);`);
  fs.writeFileSync(path.join(folder, 'main.flet'), text);
  run(frog, ['install', '--allow-capability', 'ffi'], {}, folder);
  run(frog, ['build', '--native', 'main.flet', '-o', 'shore'], {}, folder);
  const said = run(path.join(folder, 'shore'), [], {}, folder);
  check(`the game of examples/shore runs with ${card}`, said.includes('drawn'), said.trim().split('\n').pop());
  // (Two pixels a point, as a Mac's own screen has.)
  const picture = path.join(folder, 'shore.bmp'), colors = colorsOf(picture, 512);
  const side = 512, at = (x, y) => [...colors.subarray((Math.floor((1 - y) * side) * side + Math.floor(x * side)) * 3).subarray(0, 3)];
  const [sky, sea, grass] = [at(0.5, 0.1), at(0.1, 0.9), at(0.52, 0.45)];
  check('its island stands in the sea', Math.max(...sky) < 60 && sea[2] > sea[0] * 1.5 && grass[1] > grass[0] && grass[1] > grass[2], JSON.stringify([sky, sea, grass]));
}

/** Builds the two programs that draw, in a folder that holds their scene. */
function built(folder) {
  run(frog, ['install', '--allow-capability', 'ffi'], {}, folder);
  for (const name of ['page', 'card']) run(frog, ['build', '--native', `${name}.flet`, '-o', name], {}, folder);
}

/** The colors a scene gives with WebGL2 (`card` is null) or with a card of the engine, drawn twice. */
function drawn(folder, scene, card) {
  const out = path.join(folder, card ? `${scene}-${card}.bmp` : `${scene}-page.rgba`);
  const once = () => {
    const said = run(path.join(folder, card ? 'card' : 'page'), [], { SCENE: scene, CARD: card ?? '', OUT: out }, folder).trim();
    if (said.split('\n').pop() !== 'drawn') throw Error(`${card ?? 'WebGL2'}: ${said.split('\n').pop()}`);
    if (card) return colorsOf(out, SIDE);
    const four = fs.readFileSync(out), three = Buffer.alloc(SIDE * SIDE * 3);
    for (let i = 0; i < SIDE * SIDE; i++) four.copy(three, i * 3, i * 4, i * 4 + 3);
    return three;
  };
  const colors = once();
  if (!once().equals(colors)) throw Error(`${card ?? 'WebGL2'}: the same scene gives another picture the second time`);
  return colors;
}

/** How many colors a picture has. */
function shades(colors) {
  const all = new Set();
  for (let i = 0; i < colors.length; i += 3) all.add(colors.readUIntBE(i, 3));
  return all.size;
}

/** One sky in both languages, with WebGL2 and with each card. */
function slang() {
  const places = [process.env.VULKAN_SDK && path.join(process.env.VULKAN_SDK, 'bin'), ...(process.env.PATH ?? '').split(':')].filter(Boolean);
  if (!['slangc', 'spirv-cross'].every(tool => places.some(each => fs.existsSync(path.join(each, tool))))) {
    console.log('left out: the sky with a Slang file, because slangc or spirv-cross is not installed');
    return;
  }
  const folder = path.join(work, 'slang');
  fs.cpSync(path.join(here, 'slang'), folder, { recursive: true });
  for (const name of ['card.flet', 'page.flet']) fs.copyFileSync(path.join(here, name), path.join(folder, name));
  fs.cpSync(path.join(work, 'native'), path.join(folder, 'native'), { recursive: true });
  const manifest = fs.readFileSync(path.join(work, 'project.pad'), 'utf8').replace(/path = "([^"]+)"/g, (_, to) => `path = "${path.relative(folder, path.resolve(work, to))}"`);
  fs.writeFileSync(path.join(folder, 'project.pad'), manifest.replace(/\}\s*$/, '    dew { slang = [engineshadertests] }\n}\n'));
  built(folder);
  for (const card of [null, ...cards.split(',')]) {
    const ours = drawn(folder, 'dew', card), { most, pixels } = difference(ours, drawn(folder, 'slang', card));
    check(`the sky of a Slang file is the one of DEW with ${card ?? 'WebGL2'}`, pixels === 0 && shades(ours) > 100, `${pixels} of ${SIDE * SIDE} pixels differ, by ${most} of 255 at most, ${shades(ours)} colors`);
  }
}

const SIDE = 256;
fs.rmSync(work, { recursive: true, force: true });
copied(here, work, ['card.flet', 'page.flet', 'scene.flet', 'stones.dew']);
fs.copyFileSync(path.join(packages, 'engine.shader/examples/shore/shore.dew'), path.join(work, 'shore.dew'));
try {
  const target = process.env.CARGO_TARGET_DIR ? [process.env.CARGO_TARGET_DIR] : [];
  for (const name of ['graphic.angle', 'lilyframe.webgl']) run('sh', [path.join(packages, name, 'build-native.sh'), work, ...target]);
  built(work);
  for (const scene of ['stones', 'near', 'shore']) {
    const page = drawn(work, scene, null);
    check(`${scene}: WebGL2 draws the same twice, and not one flat color`, shades(page) > 200, `${shades(page)} colors`);
    for (const card of cards.split(',')) {
      try {
        const { most, pixels, far } = difference(page, drawn(work, scene, card));
        // One step of 255 is how a card rounds the last bit. Past that, only on the edges of a triangle: 1 pixel in 500.
        check(`${scene}: the engine's ${card} gives the same picture`, far * 500 <= SIDE * SIDE, `${pixels} of ${SIDE * SIDE} pixels differ, by ${most} of 255 at most, ${far} by more than 1`);
      } catch (error) {
        check(`${scene}: ${card}`, false, error.message);
      }
    }
  }
  game(cards.split(',')[0]);
  slang();
} catch (error) {
  check('it runs', false, error.message);
}
console.log(failed === 0 ? 'the pictures are the same' : `${failed} checks failed`);
process.exit(failed === 0 ? 0 : 1);
