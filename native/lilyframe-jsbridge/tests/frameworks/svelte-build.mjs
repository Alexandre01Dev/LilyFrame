// The Svelte 5 todo page: Todo.svelte compiled by Svelte's own compiler (client, runes, production), then the runtime
// modules the compiled component reaches (svelte, esm-env, clsx: walked with acorn, resolved as a browser would with the
// packages' exports for the browser and production conditions) copied into <site>/lib, and svelte.html written with the
// import map naming them. No bundler: the page loads plain ES modules.
// usage: node svelte-build.mjs <corpus npm folder> <site folder> <work folder>
import { cp, mkdir, readFile, writeFile, rm } from 'node:fs/promises';
import { dirname, join, relative } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';

const [npm, site, work] = process.argv.slice(2);
const here = dirname(fileURLToPath(import.meta.url));
const packages = {
  svelte: 'svelte@5.59.1', 'esm-env': 'esm-env@1.2.2', clsx: 'clsx@2.1.1', acorn: 'acorn@8.19.0',
  '@sveltejs/acorn-typescript': '@sveltejs+acorn-typescript@1.0.13', 'magic-string': 'magic-string@0.30.21',
  esrap: 'esrap@2.4.2', devalue: 'devalue@5.9.4', '@jridgewell/sourcemap-codec': '@jridgewell+sourcemap-codec@1.6.0',
  '@jridgewell/remapping': '@jridgewell+remapping@2.3.5', '@jridgewell/gen-mapping': '@jridgewell+gen-mapping@0.3.13',
  '@jridgewell/trace-mapping': '@jridgewell+trace-mapping@0.3.31', '@jridgewell/resolve-uri': '@jridgewell+resolve-uri@3.1.2',
  zimmerframe: 'zimmerframe@1.1.5', 'locate-character': 'locate-character@3.0.0', 'is-reference': 'is-reference@3.0.3',
  '@types/estree': '@types+estree@1.0.8', 'aria-query': 'aria-query@5.3.1', 'axobject-query': 'axobject-query@4.1.0',
};

// The compiler runs from a node_modules of copies (its packages find each other there).
const modules = join(work, 'node_modules');
await rm(modules, { recursive: true, force: true });
for (const [name, folder] of Object.entries(packages)) await cp(join(npm, folder), join(modules, name), { recursive: true });
const { compile, VERSION } = await import(pathToFileURL(join(modules, 'svelte/src/compiler/index.js')).href);
const acorn = await import(pathToFileURL(join(modules, 'acorn/dist/acorn.mjs')).href);

const source = await readFile(join(here, 'Todo.svelte'), 'utf8');
const { js, warnings } = compile(source, { filename: 'Todo.svelte', generate: 'client', runes: true, dev: false });
for (const w of warnings) console.log('warning', w.code, w.message);
await mkdir(join(site, 'lib'), { recursive: true });
const app = join(site, 'lib', 'svelte-todo.js');
await writeFile(app, `// Todo.svelte compiled by Svelte ${VERSION} (svelte-build.mjs).\n${js.code}`);

// A browser's resolution of the runtime's specifiers.
const conditions = new Set(['browser', 'production', 'import', 'default']);
function target(value) {
  if (typeof value === 'string') return value;
  if (value && typeof value === 'object') {
    for (const [key, inner] of Object.entries(value)) {
      if (!conditions.has(key)) continue;
      const found = target(inner);
      if (found) return found;
    }
  }
  return null;
}
const manifests = {};
async function manifest(name) {
  return (manifests[name] ??= JSON.parse(await readFile(join(modules, name, 'package.json'), 'utf8')));
}
async function resolveBare(specifier, from) {
  if (specifier.startsWith('#')) {
    const owner = relative(modules, from).split(/[\\/]/)[0];
    const found = target((await manifest(owner)).imports?.[specifier]);
    if (!found) throw new Error(`${specifier} from ${from}`);
    return { file: join(modules, owner, found), owner };
  }
  const parts = specifier.split('/');
  const name = specifier.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0];
  const sub = '.' + specifier.slice(name.length);
  const m = await manifest(name);
  let entry;
  if (typeof m.exports === 'string') entry = sub === '.' ? m.exports : null;
  else if (m.exports && Object.keys(m.exports).some((k) => k.startsWith('.'))) entry = m.exports[sub];
  else if (m.exports) entry = sub === '.' ? m.exports : null;
  else entry = sub === '.' ? (m.module ?? m.main ?? 'index.js') : sub;
  const found = target(entry);
  if (!found) throw new Error(`${specifier} from ${from}`);
  return { file: join(modules, name, found), owner: name };
}

const map = {};
const seen = new Set();
const queue = [app];
// The page's own module script imports mount from 'svelte'.
{
  const { file } = await resolveBare('svelte', app);
  map.svelte = './lib/' + relative(modules, file).split(/[\\/]/).join('/');
  queue.push(file);
}
while (queue.length) {
  const file = queue.shift();
  if (seen.has(file)) continue;
  seen.add(file);
  const code = await readFile(file, 'utf8');
  const tree = acorn.parse(code, { ecmaVersion: 'latest', sourceType: 'module' });
  const specifiers = [];
  (function walk(node) {
    if (!node || typeof node.type !== 'string') return;
    if ((node.type === 'ImportDeclaration' || node.type === 'ExportNamedDeclaration' || node.type === 'ExportAllDeclaration') && node.source) specifiers.push(node.source.value);
    if (node.type === 'ImportExpression' && node.source.type === 'Literal') specifiers.push(node.source.value);
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) value.forEach(walk);
      else if (value && typeof value === 'object') walk(value);
    }
  })(tree);
  for (const specifier of specifiers) {
    if (specifier.startsWith('./') || specifier.startsWith('../')) {
      queue.push(join(dirname(file), specifier));
      continue;
    }
    const { file: resolved } = await resolveBare(specifier, file);
    map[specifier] = './lib/' + relative(modules, resolved).split(/[\\/]/).join('/');
    queue.push(resolved);
  }
}
let copied = 0;
for (const file of seen) {
  if (file === app) continue;
  const path = relative(modules, file);
  await mkdir(dirname(join(site, 'lib', path)), { recursive: true });
  await cp(file, join(site, 'lib', path));
  copied++;
}
// Each runtime package's licence beside its files.
for (const name of ['svelte', 'esm-env', 'clsx']) {
  for (const candidate of ['LICENSE.md', 'LICENSE', 'license']) {
    try {
      await cp(join(modules, name, candidate), join(site, 'lib', name, candidate));
      break;
    } catch {}
  }
}
const sorted = Object.fromEntries(Object.entries(map).sort(([a], [b]) => (a < b ? -1 : 1)));
const page = `<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8"><title>Todos: Svelte 5</title>
<script type="importmap">
${JSON.stringify({ imports: sorted }, null, 2)}
</script>
</head>
<body>
<div id="app"></div>
<script src="driver.js"></script>
<script type="module">
  // Todo.svelte compiled ahead of time by Svelte's compiler (svelte-build.mjs), mounted with the runtime's mount.
  import { mount } from 'svelte';
  import Todo from './lib/svelte-todo.js';
  mount(Todo, { target: document.getElementById('app') });
  runScenario();
</script>
</body>
</html>
`;
await writeFile(join(site, 'svelte.html'), page);
console.log(`Svelte ${VERSION}: ${copied} runtime modules, ${Object.keys(map).length} mapped specifiers`);
